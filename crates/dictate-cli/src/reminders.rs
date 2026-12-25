// SPDX-License-Identifier: AGPL-3.0-only
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const LIMIT: usize = 50;
const TEXT_CHARS: usize = 200;
const MIN_SECONDS: u64 = 5;
const MAX_SECONDS: u64 = 86_400;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Reminder {
    pub id: String,
    pub due: u64,
    pub text: String,
    #[serde(default)]
    pub fired: bool,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

fn path_in(root: &Path) -> PathBuf {
    root.join("reminders.json")
}

fn read_in(root: &Path) -> Vec<Reminder> {
    let Ok(text) = fs::read_to_string(path_in(root)) else {
        return Vec::new();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

fn write_in(root: &Path, list: &[Reminder]) -> Result<(), String> {
    fs::create_dir_all(root).map_err(|error| format!("{}: {error}", root.display()))?;
    let text = serde_json::to_string_pretty(list).map_err(|error| error.to_string())?;
    let file = path_in(root);
    fs::write(&file, text).map_err(|error| format!("{}: {error}", file.display()))
}

fn clean(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn duration_label(seconds: u64) -> String {
    let plural = |count: u64, unit: &str| {
        if count == 1 {
            format!("1 {unit}")
        } else {
            format!("{count} {unit}s")
        }
    };
    if seconds >= 3600 && seconds % 3600 == 0 {
        plural(seconds / 3600, "hour")
    } else if seconds >= 60 && seconds % 60 == 0 {
        plural(seconds / 60, "minute")
    } else {
        plural(seconds, "second")
    }
}

static FILE_LOCK: Mutex<()> = Mutex::new(());

fn lock_file() -> std::sync::MutexGuard<'static, ()> {
    FILE_LOCK.lock().unwrap_or_else(|error| error.into_inner())
}

fn add_in(root: &Path, seconds: u64, text: &str, at: u64) -> Result<Reminder, String> {
    let _guard = lock_file();
    let text = clean(text);
    if text.is_empty() {
        return Err("remind needs the text of the reminder.".to_string());
    }
    if text.chars().count() > TEXT_CHARS {
        return Err(format!(
            "The reminder text is longer than {TEXT_CHARS} characters; shorten it."
        ));
    }
    if !(MIN_SECONDS..=MAX_SECONDS).contains(&seconds) {
        return Err("A reminder needs 5 seconds to 24 hours.".to_string());
    }
    let mut list = read_in(root);
    list.retain(|reminder| !reminder.fired);
    if list.len() >= LIMIT {
        return Err(format!(
            "There are already {LIMIT} reminders waiting; cancel one first."
        ));
    }
    let reminder = Reminder {
        id: format!("{at}-{}", list.len()),
        due: at + seconds,
        text,
        fired: false,
    };
    list.push(reminder.clone());
    write_in(root, &list)?;
    Ok(reminder)
}

pub fn add(seconds: u64, text: &str) -> Result<Reminder, String> {
    add_in(&crate::config::data_root(), seconds, text, now())
}

fn pending_in(root: &Path) -> Vec<Reminder> {
    let mut list: Vec<Reminder> = read_in(root)
        .into_iter()
        .filter(|reminder| !reminder.fired)
        .collect();
    list.sort_by_key(|reminder| reminder.due);
    list
}

pub fn pending() -> Vec<Reminder> {
    pending_in(&crate::config::data_root())
}

fn cancel_in(root: &Path, id: &str) -> Result<(), String> {
    let _guard = lock_file();
    let mut list = read_in(root);
    let before = list.len();
    list.retain(|reminder| reminder.id != id);
    if list.len() == before {
        return Err("There is no reminder with that id.".to_string());
    }
    write_in(root, &list)
}

pub fn cancel(id: &str) -> Result<(), String> {
    cancel_in(&crate::config::data_root(), id)
}

pub(crate) fn clear_in(root: &Path) -> Result<(), String> {
    let _guard = lock_file();
    let file = path_in(root);
    match fs::remove_file(&file) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("{}: {error}", file.display())),
    }
}

fn take_due_in(root: &Path, at: u64) -> Vec<Reminder> {
    let _guard = lock_file();
    let mut list = read_in(root);
    let mut due = Vec::new();
    for reminder in &mut list {
        if !reminder.fired && reminder.due <= at {
            reminder.fired = true;
            due.push(reminder.clone());
        }
    }
    if due.is_empty() {
        return Vec::new();
    }
    if write_in(root, &list).is_err() {
        return Vec::new();
    }
    due
}

pub fn as_json() -> String {
    serde_json::json!({ "reminders": pending() }).to_string()
}

pub fn start() {
    static STARTED: OnceLock<()> = OnceLock::new();
    if STARTED.set(()).is_err() {
        return;
    }
    std::thread::spawn(|| loop {
        let root = crate::config::data_root();
        for reminder in take_due_in(&root, now()) {
            show(&reminder);
        }
        std::thread::sleep(Duration::from_millis(500));
    });
}

#[cfg(windows)]
fn show(reminder: &Reminder) {
    const MB_OK: u32 = 0x0000_0000;
    const MB_ICONINFORMATION: u32 = 0x0000_0040;
    const MB_SETFOREGROUND: u32 = 0x0001_0000;
    const MB_TOPMOST: u32 = 0x0004_0000;
    let caption: Vec<u16> = "Murmur reminder"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let body: Vec<u16> = reminder
        .text
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let _ = std::thread::Builder::new()
        .name("murmur-reminder".to_string())
        .spawn(move || unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                body.as_ptr(),
                caption.as_ptr(),
                MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST,
            );
        });
}

#[cfg(not(windows))]
fn show(_reminder: &Reminder) {}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(
        window: *mut core::ffi::c_void,
        text: *const u16,
        caption: *const u16,
        kind: u32,
    ) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("dictate-reminders-{name}-{}", std::process::id()))
    }

    #[test]
    fn reminders_are_added_listed_cancelled_and_fired_once() {
        let root = root("main");
        let _ = fs::remove_dir_all(&root);
        let first = add_in(&root, 600, "  call   Ana ", 1_000).unwrap();
        assert_eq!(first.due, 1_600);
        assert_eq!(first.text, "call Ana");
        let second = add_in(&root, 3_600, "stretch", 1_000).unwrap();
        assert_eq!(pending_in(&root).len(), 2);
        assert_eq!(pending_in(&root)[0].id, first.id);
        assert_eq!(pending_in(&root)[1].id, second.id);
        assert!(take_due_in(&root, 1_599).is_empty());
        let due = take_due_in(&root, 1_600);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].text, "call Ana");
        assert!(take_due_in(&root, 1_700).is_empty());
        let pending = pending_in(&root);
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].text, "stretch");
        cancel_in(&root, &second.id).unwrap();
        assert!(pending_in(&root).is_empty());
        assert!(cancel_in(&root, &second.id).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn concurrent_adds_do_not_lose_reminders() {
        let root = root("concurrent");
        let _ = fs::remove_dir_all(&root);
        let handles: Vec<_> = (0..8)
            .map(|index| {
                let root = root.clone();
                std::thread::spawn(move || {
                    add_in(&root, 60, &format!("reminder {index}"), 1_000).unwrap();
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(pending_in(&root).len(), 8);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    #[allow(clippy::permissions_set_readonly_false)]
    fn a_failed_mark_keeps_the_reminder_for_the_next_tick() {
        let root = root("writefail");
        let _ = fs::remove_dir_all(&root);
        add_in(&root, 60, "call Ana", 1_000).unwrap();
        let file = path_in(&root);
        let mut permissions = fs::metadata(&file).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&file, permissions.clone()).unwrap();
        assert!(take_due_in(&root, 2_000).is_empty());
        permissions.set_readonly(false);
        fs::set_permissions(&file, permissions).unwrap();
        let due = take_due_in(&root, 2_000);
        assert_eq!(due.len(), 1);
        assert!(take_due_in(&root, 2_000).is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn reminder_limits_and_labels_are_plain() {
        let root = root("limits");
        let _ = fs::remove_dir_all(&root);
        assert!(add_in(&root, 4, "too soon", 100).is_err());
        assert!(add_in(&root, 86_401, "too late", 100).is_err());
        assert!(add_in(&root, 60, "   ", 100).is_err());
        assert!(add_in(&root, 60, &"x".repeat(TEXT_CHARS + 1), 100).is_err());
        for index in 0..LIMIT {
            add_in(&root, 60, &format!("reminder {index}"), 100).unwrap();
        }
        assert!(add_in(&root, 60, "one too many", 100).is_err());
        let _ = fs::remove_dir_all(&root);
        assert_eq!(duration_label(30), "30 seconds");
        assert_eq!(duration_label(60), "1 minute");
        assert_eq!(duration_label(1200), "20 minutes");
        assert_eq!(duration_label(7200), "2 hours");
        assert_eq!(duration_label(3601), "3601 seconds");
    }
}
