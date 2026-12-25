// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

pub(super) fn server_running() -> &'static Mutex<Option<&'static str>> {
    static SLOT: OnceLock<Mutex<Option<&'static str>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

pub(super) fn running_id() -> Option<&'static str> {
    server_running().lock().ok().and_then(|slot| *slot)
}

pub(super) fn running_context() -> &'static Mutex<Option<usize>> {
    static SLOT: OnceLock<Mutex<Option<usize>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

pub(super) fn last_use() -> &'static Mutex<Option<Instant>> {
    static SLOT: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

pub(super) fn touched() {
    if let Ok(mut slot) = last_use().lock() {
        *slot = Some(Instant::now());
    }
}

pub(super) fn installing() -> &'static AtomicBool {
    static FLAG: OnceLock<AtomicBool> = OnceLock::new();
    FLAG.get_or_init(|| AtomicBool::new(false))
}

pub(super) fn start_error() -> &'static Mutex<Option<String>> {
    static SLOT: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

pub(super) fn starting() -> &'static AtomicBool {
    static FLAG: OnceLock<AtomicBool> = OnceLock::new();
    FLAG.get_or_init(|| AtomicBool::new(false))
}

pub(super) fn server_slot() -> &'static Mutex<Option<Child>> {
    static SLOT: OnceLock<Mutex<Option<Child>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

pub(super) fn healthy_head(head: &str) -> bool {
    head.contains("200") || head.contains("no slot available")
}

pub(super) fn healthy() -> bool {
    probe(
        &format!("GET /health HTTP/1.1\r\nHost: {HOST}\r\nConnection: close\r\n\r\n"),
        Duration::from_millis(600),
    )
    .map(|head| healthy_head(&head))
    .unwrap_or(false)
}

pub(super) fn wait_port_free() {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if TcpStream::connect((HOST, PORT)).is_err() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub(super) fn probe(request: &str, timeout: Duration) -> Result<String, String> {
    let mut stream = TcpStream::connect((HOST, PORT))
        .map_err(|error| format!("the writer is not answering: {error}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    stream
        .write_all(request.as_bytes())
        .map_err(|error| error.to_string())?;
    let mut answer = String::new();
    use std::io::Read;
    stream
        .read_to_string(&mut answer)
        .map_err(|error| error.to_string())?;
    Ok(answer)
}

/// How many layers go to the graphics card. `auto` is the default: the card
/// takes what fits and the processor takes the rest. `0` forces the
/// processor, a number forces that many layers.
pub(super) fn layers() -> String {
    match std::env::var("DICTATE_WRITER_GPU") {
        Ok(value) if value.trim().eq_ignore_ascii_case("auto") => "auto".to_string(),
        Ok(value) => value
            .trim()
            .parse::<u32>()
            .map(|n| n.min(999))
            .map_or_else(|_| "auto".to_string(), |n| n.to_string()),
        Err(_) => "auto".to_string(),
    }
}

pub(super) fn start(entry: &WriterModel) -> Result<(), String> {
    let binary = server_binary()
        .ok_or("the writer runtime is not installed; install a writer model again")?;
    let model = model_file(entry.id);
    if !model.is_file() {
        return Err("the writer model is missing; install a writer model again".to_string());
    }
    if TcpStream::connect((HOST, PORT)).is_ok() {
        return Err(format!(
            "port {PORT} is already in use by another program; close that program and press Prepare again"
        ));
    }
    let device = crate::config::load().writer_device.trim().to_string();
    let mut command = crate::quiet::command(&binary);
    if !device.is_empty() {
        command.args(["--device", &device]);
    }
    let window = crate::writer::provider::local_context_window().to_string();
    command.args(["-m"]).arg(&model);
    if draft_choice(entry.id, installed("qwen3-0.6b").0, total_ram()) {
        if let Some(draft) = crate::generate::model("qwen3-0.6b") {
            let path = writer_dir().join(draft.file);
            if path.is_file() {
                command.arg("--model-draft").arg(path);
            }
        }
    }
    if let Some(projector) = entry.projector.as_ref() {
        let path = writer_dir().join(projector.file);
        if path.is_file() {
            command.arg("--mmproj").arg(path);
        }
    }
    command
        .args([
            "-c",
            &window,
            "-ngl",
            &layers(),
            "--host",
            HOST,
            "--port",
            &PORT.to_string(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(parent) = binary.parent() {
        command.current_dir(parent);
    }
    let child = command
        .spawn()
        .map_err(|error| format!("the writer could not start: {error}"))?;
    let mut slot = server_slot()
        .lock()
        .map_err(|_| "the writer state is locked".to_string())?;
    *slot = Some(child);
    drop(slot);
    let deadline = Instant::now() + Duration::from_secs(90);
    while Instant::now() < deadline {
        if healthy() {
            if let Ok(mut slot) = server_running().lock() {
                *slot = Some(entry.id);
            }
            if let Ok(mut context) = running_context().lock() {
                *context = Some(crate::writer::provider::local_context_window());
            }
            return Ok(());
        }
        let mut slot = server_slot()
            .lock()
            .map_err(|_| "the writer state is locked".to_string())?;
        match slot.as_mut() {
            Some(child) => match child.try_wait() {
                Ok(Some(_)) => {
                    *slot = None;
                    return Err("the writer stopped while loading; this machine may not have a usable graphics card for it".to_string());
                }
                Ok(None) => {}
                Err(error) => return Err(format!("the writer could not be watched: {error}")),
            },
            None => return Err("the writer state was lost".to_string()),
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    stop();
    Err("the writer took too long to start".to_string())
}

pub fn ensure() -> Result<(), String> {
    ensure_for(active().id)
}

/// Why the writer cannot start yet, or `None` when its model and runtime are
/// both on disk. Nothing downloads behind the user's back: models come only
/// from the model list that asks first.
pub fn missing() -> Option<String> {
    let entry = active();
    if !installed(entry.id).0 {
        return Some("No writer model is installed. Install one on the Murmur page.".to_string());
    }
    if server_binary().is_none() {
        return Some("The Murmur runtime is not installed. Install a model again.".to_string());
    }
    None
}

pub fn mark_starting() {
    if let Ok(mut slot) = start_error().lock() {
        *slot = None;
    }
    starting().store(true, Ordering::Relaxed);
}

pub(super) fn ensure_lock() -> &'static Mutex<()> {
    static SLOT: OnceLock<Mutex<()>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(()))
}

pub fn ensure_for(id: &str) -> Result<(), String> {
    let _guard = ensure_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    mark_starting();
    let result = ensure_inner(id);
    starting().store(false, Ordering::Relaxed);
    if let Some(reason) = result.as_ref().err() {
        if let Ok(mut slot) = start_error().lock() {
            *slot = Some(reason.clone());
        }
    }
    result
}

pub(super) fn ensure_inner(id: &str) -> Result<(), String> {
    let target = model(id).ok_or_else(|| format!("there is no writer model called {id}"))?;
    let window = crate::writer::provider::local_context_window();
    if healthy()
        && running_id() == Some(target.id)
        && running_context().lock().ok().and_then(|slot| *slot) == Some(window)
    {
        return Ok(());
    }
    if let Some(reason) = missing() {
        return Err(reason);
    }
    unload_idle();
    stop();
    wait_port_free();
    start(target)
}

/// Runs the writer model download after `reserve_download` claimed the slot.
pub fn download_reserved(id: &'static str) -> Result<(), String> {
    let Some(target) = model(id) else {
        release_download(id);
        return Err(format!("there is no writer model called {id}"));
    };
    let result: Result<(), String> = (|| {
        if installed(target.id).0 {
            return Ok(());
        }
        if server_binary().is_none() {
            download_runtime()?;
        }
        download_pinned(
            &writer_dir().join(target.file),
            target.url,
            target.bytes,
            target.sha256,
        )?;
        if let Some(projector) = target.projector.as_ref() {
            download_pinned(
                &writer_dir().join(projector.file),
                projector.url,
                projector.bytes,
                projector.sha256,
            )?;
        }
        Ok(())
    })();
    release_download(id);
    result
}

pub(super) fn download_pinned(
    target: &Path,
    url: &str,
    bytes: u64,
    sha256: &str,
) -> Result<(), String> {
    if file_done(target, bytes) {
        return Ok(());
    }
    let part = part_path(target);
    if fs::metadata(&part).is_ok_and(|meta| meta.len() >= bytes) {
        let _ = fs::remove_file(&part);
    }
    download_file(url, target)?;
    if sha256_file(target)? != sha256 {
        let _ = fs::remove_file(target);
        return Err(
            "the model download did not match its pinned SHA-256 and was removed; try again"
                .to_string(),
        );
    }
    Ok(())
}

pub(super) fn draft_choice(active: &str, draft_installed: bool, ram_bytes: u64) -> bool {
    active != "qwen3-0.6b" && draft_installed && ram_bytes >= 16 * 1024 * 1024 * 1024
}

/// Picks the strongest local writer model this computer can hold while Windows,
/// dictation and other apps still have room. Ordered by quality.
pub(super) fn recommendation_for(ram_bytes: u64) -> &'static str {
    let gb = ram_bytes / 1_000_000_000;
    if gb >= 16 {
        "gemma-writer"
    } else if gb >= 12 {
        "qwen3-8b"
    } else if gb >= 8 {
        "writer"
    } else if gb >= 6 {
        "llama-3.2-3b"
    } else {
        "qwen3-0.6b"
    }
}

pub fn recommended() -> &'static str {
    recommendation_for(total_ram())
}

pub(super) fn total_ram() -> u64 {
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut status = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if unsafe { GlobalMemoryStatusEx(&mut status) }.is_ok() {
            return status.ullTotalPhys;
        }
    }
    0
}
