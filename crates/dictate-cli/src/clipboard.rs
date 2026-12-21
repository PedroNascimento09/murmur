// SPDX-License-Identifier: AGPL-3.0-only
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use arboard::{Clipboard, ImageData};

#[cfg(windows)]
mod receipts;
#[cfg(windows)]
pub use receipts::start_paste;

pub const LEASE_SECONDS: u64 = 10;
const LEASE: Duration = Duration::from_secs(LEASE_SECONDS);

#[derive(Clone)]
struct Snapshot {
    text: Option<String>,
    image: Option<Picture>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Picture {
    width: usize,
    height: usize,
    bytes: Vec<u8>,
}

struct Lease {
    generation: u64,
    snapshot: Snapshot,
    sequence: Option<u32>,
}

static NEXT: AtomicU64 = AtomicU64::new(0);

fn state() -> &'static Mutex<Option<Lease>> {
    static STATE: OnceLock<Mutex<Option<Lease>>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(None))
}

trait Backend {
    fn text(&mut self) -> Option<String>;
    fn image(&mut self) -> Option<Picture>;
    fn set_text(&mut self, text: &str) -> Result<(), String>;
    fn set_image(&mut self, image: &Picture) -> Result<(), String>;
}

impl Backend for Clipboard {
    fn text(&mut self) -> Option<String> {
        Clipboard::get_text(self).ok()
    }

    fn image(&mut self) -> Option<Picture> {
        Clipboard::get_image(self).ok().map(|image| Picture {
            width: image.width,
            height: image.height,
            bytes: image.bytes.into_owned(),
        })
    }

    fn set_text(&mut self, text: &str) -> Result<(), String> {
        Clipboard::set_text(self, text).map_err(|error| error.to_string())
    }

    fn set_image(&mut self, image: &Picture) -> Result<(), String> {
        Clipboard::set_image(
            self,
            ImageData {
                width: image.width,
                height: image.height,
                bytes: image.bytes.clone().into(),
            },
        )
        .map_err(|error| error.to_string())
    }
}

pub fn copy(text: &str) -> Result<u64, String> {
    copy_for(text, LEASE)
}

fn set_for_paste(backend: &mut dyn Backend, text: &str) -> Result<(), String> {
    if text.is_empty() {
        return Err("the clipboard cannot take an empty sentence".to_string());
    }
    backend
        .set_text(text)
        .map_err(|error| format!("the system clipboard refused the text: {error}"))
}

pub fn copy_for(text: &str, after: Duration) -> Result<u64, String> {
    let mut stored = state()
        .lock()
        .map_err(|_| "the clipboard lease is unavailable".to_string())?;
    let mut clipboard =
        Clipboard::new().map_err(|error| format!("the system clipboard did not open: {error}"))?;
    let snapshot = match stored.as_ref() {
        Some(active) => active.snapshot.clone(),
        None => capture(&mut clipboard),
    };
    set_for_paste(&mut clipboard, text)?;
    let generation = NEXT.fetch_add(1, Ordering::Relaxed) + 1;
    let sequence = clipboard_sequence();
    *stored = Some(Lease {
        generation,
        snapshot: snapshot.clone(),
        sequence,
    });
    drop(stored);

    let expected = text.to_string();
    let _ = thread::Builder::new()
        .name("dictate-clipboard".to_string())
        .spawn(move || restore_after(snapshot, generation, expected, after));
    Ok(generation)
}

pub fn current() -> Result<Option<String>, String> {
    let mut clipboard =
        Clipboard::new().map_err(|error| format!("the system clipboard did not open: {error}"))?;
    Ok(clipboard.text())
}

#[derive(Clone)]
pub struct Saved {
    snapshot: Snapshot,
}

impl Saved {
    pub fn text(&self) -> Option<&str> {
        self.snapshot.text.as_deref()
    }
}

pub fn save() -> Result<Saved, String> {
    let mut clipboard =
        Clipboard::new().map_err(|error| format!("the system clipboard did not open: {error}"))?;
    Ok(Saved {
        snapshot: capture(&mut clipboard),
    })
}

pub fn restore(saved: &Saved) -> Result<(), String> {
    let mut clipboard =
        Clipboard::new().map_err(|error| format!("the system clipboard did not open: {error}"))?;
    restore_snapshot(&mut clipboard, &saved.snapshot)
}

pub fn keep(text: &str) -> Result<(), String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("the clipboard cannot take an empty sentence".to_string());
    }
    let mut stored = state()
        .lock()
        .map_err(|_| "the clipboard lease is unavailable".to_string())?;
    let mut clipboard =
        Clipboard::new().map_err(|error| format!("the system clipboard did not open: {error}"))?;
    keep_with(&mut clipboard, &mut stored, text)
}

pub fn keep_image(width: usize, height: usize, bytes: Vec<u8>) -> Result<(), String> {
    let expected = width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(4))
        .unwrap_or(0);
    if width == 0 || height == 0 || bytes.len() != expected {
        return Err("the image data is not valid.".to_string());
    }
    let mut stored = state()
        .lock()
        .map_err(|_| "the clipboard lease is unavailable".to_string())?;
    let mut clipboard =
        Clipboard::new().map_err(|error| format!("the system clipboard did not open: {error}"))?;
    let picture = Picture {
        width,
        height,
        bytes,
    };
    backend_keep_image(&mut clipboard, &mut stored, &picture)
}

fn backend_keep_image(
    backend: &mut dyn Backend,
    stored: &mut Option<Lease>,
    picture: &Picture,
) -> Result<(), String> {
    backend
        .set_image(picture)
        .map_err(|error| format!("the system clipboard refused the image: {error}"))?;
    *stored = None;
    Ok(())
}

fn keep_with(
    backend: &mut dyn Backend,
    stored: &mut Option<Lease>,
    text: &str,
) -> Result<(), String> {
    set_for_paste(backend, text)?;
    *stored = None;
    Ok(())
}

fn capture(backend: &mut dyn Backend) -> Snapshot {
    Snapshot {
        text: backend.text(),
        image: backend.image(),
    }
}

fn restore_snapshot(backend: &mut dyn Backend, snapshot: &Snapshot) -> Result<(), String> {
    if let Some(image) = &snapshot.image {
        return backend.set_image(image);
    }
    match &snapshot.text {
        Some(text) => backend.set_text(text),
        None => Ok(()),
    }
}

fn restore_after(snapshot: Snapshot, generation: u64, expected: String, after: Duration) {
    let deadline = std::time::Instant::now() + after;
    loop {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        // The paste chord is already sent. If the clipboard sequence changes,
        // someone else took it, so keep their content and stop waiting.
        if clipboard_sequence().is_some_and(|now| {
            state()
                .lock()
                .ok()
                .and_then(|lease| {
                    lease
                        .as_ref()
                        .and_then(|active| active.sequence)
                        .map(|published| now != published)
                })
                .unwrap_or(false)
        }) {
            if let Ok(mut lease) = state().lock() {
                if lease.as_ref().map(|active| active.generation) == Some(generation) {
                    *lease = None;
                }
            }
            return;
        }
        thread::sleep(remaining.min(Duration::from_millis(100)));
    }
    let mut lease = match state().lock() {
        Ok(lease) => lease,
        Err(error) => error.into_inner(),
    };
    if lease.as_ref().map(|active| active.generation) != Some(generation) {
        return;
    }
    let mut clipboard = match Clipboard::new() {
        Ok(clipboard) => clipboard,
        Err(_) => return,
    };
    let _ = restore_if_current(&mut clipboard, &mut lease, &snapshot, generation, &expected);
}

#[cfg(windows)]
fn clipboard_sequence() -> Option<u32> {
    use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
    unsafe { Some(GetClipboardSequenceNumber()) }
}

#[cfg(not(windows))]
fn clipboard_sequence() -> Option<u32> {
    None
}

fn restore_if_current(
    backend: &mut dyn Backend,
    lease: &mut Option<Lease>,
    snapshot: &Snapshot,
    generation: u64,
    expected: &str,
) -> Result<(), String> {
    if lease.as_ref().map(|active| active.generation) != Some(generation) {
        return Ok(());
    }
    if backend.text().as_deref() != Some(expected) {
        *lease = None;
        return Ok(());
    }
    *lease = None;
    restore_snapshot(backend, snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Memory {
        text: Option<String>,
        image: Option<Picture>,
        writes: usize,
    }

    impl Backend for Memory {
        fn text(&mut self) -> Option<String> {
            self.text.clone()
        }

        fn image(&mut self) -> Option<Picture> {
            self.image.clone()
        }

        fn set_text(&mut self, text: &str) -> Result<(), String> {
            self.writes += 1;
            self.text = Some(text.to_string());
            self.image = None;
            Ok(())
        }

        fn set_image(&mut self, image: &Picture) -> Result<(), String> {
            self.writes += 1;
            self.image = Some(image.clone());
            self.text = None;
            Ok(())
        }
    }

    fn picture() -> Picture {
        Picture {
            width: 2,
            height: 2,
            bytes: vec![1, 2, 3, 4],
        }
    }

    #[test]
    fn an_image_copy_replaces_a_text_lease_and_keeps_the_picture() {
        let mut board = Memory {
            text: Some("temporary".into()),
            ..Memory::default()
        };
        let mut lease = Some(Lease {
            generation: 3,
            snapshot: capture(&mut board),
            sequence: None,
        });
        let picture = picture();
        backend_keep_image(&mut board, &mut lease, &picture).unwrap();
        assert_eq!(board.image, Some(picture));
        assert_eq!(board.text, None);
        assert!(lease.is_none());
        assert!(keep_image(0, 1, Vec::new()).is_err());
        assert!(keep_image(1, 1, vec![0; 3]).is_err());
    }

    #[test]
    fn a_paste_keeps_spacing_and_line_breaks_in_a_replacement_tail() {
        let mut board = Memory::default();
        for text in [" next word", " ", "\nsecond line", "• "] {
            set_for_paste(&mut board, text).unwrap();
            assert_eq!(board.text.as_deref(), Some(text));
        }
        assert!(set_for_paste(&mut board, "").is_err());
    }

    #[test]
    fn permanent_copy_cannot_be_replaced_by_an_older_lease() {
        let mut board = Memory {
            text: Some("temporary".into()),
            ..Memory::default()
        };
        let snapshot = Snapshot {
            text: Some("older".into()),
            image: None,
        };
        let mut lease = Some(Lease {
            generation: 7,
            snapshot: snapshot.clone(),
            sequence: None,
        });
        keep_with(&mut board, &mut lease, "recognized text").unwrap();
        restore_if_current(&mut board, &mut lease, &snapshot, 7, "temporary").unwrap();
        assert_eq!(board.text.as_deref(), Some("recognized text"));
        assert_eq!(board.writes, 1);
    }

    #[test]
    fn an_image_comes_back_after_a_copy() {
        let mut board = Memory {
            text: None,
            image: Some(picture()),
            writes: 0,
        };
        let snapshot = capture(&mut board);
        board.text = Some("translated".to_string());
        board.image = None;

        restore_snapshot(&mut board, &snapshot).unwrap();

        assert_eq!(board.image, Some(picture()));
        assert_eq!(board.text, None);
    }

    #[test]
    fn a_format_we_cannot_read_is_left_alone() {
        let mut files = Memory::default();
        let snapshot = capture(&mut files);
        files.text = Some("translated".to_string());

        restore_snapshot(&mut files, &snapshot).unwrap();

        assert_eq!(files.writes, 0);
        assert_eq!(files.text.as_deref(), Some("translated"));
    }

    #[test]
    fn a_saved_clipboard_restores_text_and_images_without_trimming() {
        let mut board = Memory {
            text: Some("  keep spacing  ".to_string()),
            ..Memory::default()
        };
        let saved = Saved {
            snapshot: capture(&mut board),
        };
        board.set_text("copied").unwrap();
        restore_snapshot(&mut board, &saved.snapshot).unwrap();
        assert_eq!(board.text.as_deref(), Some("  keep spacing  "));
        assert_eq!(saved.text(), Some("  keep spacing  "));

        let mut pixels = Memory {
            image: Some(picture()),
            ..Memory::default()
        };
        let saved = Saved {
            snapshot: capture(&mut pixels),
        };
        pixels.set_text("copied").unwrap();
        restore_snapshot(&mut pixels, &saved.snapshot).unwrap();
        assert_eq!(pixels.image, Some(picture()));
        assert_eq!(pixels.text, None);
    }
}
