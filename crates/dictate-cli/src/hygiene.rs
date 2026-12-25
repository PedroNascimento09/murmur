// SPDX-License-Identifier: AGPL-3.0-only
use std::path::Path;
use std::time::{Duration, SystemTime};

const STALE_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const START_DELAY: Duration = Duration::from_secs(2);

const OWNED_PREFIXES: &[&str] = &[
    "dictate-activity-",
    "dictate-cleanup-",
    "dictate-pc-",
    "dictate-reminders-",
    "dictate-images-",
    "dictate-audio-",
    "dictate-capture-",
    "dictate-absolute.",
    "murmur-agent-",
    "murmur-skills-",
    "murmur-task-",
    "murmur-screen-",
    "murmur-audio-",
    "murmur-capture-",
];

const PROTECTED: &[&str] = &[
    "config.json",
    "history.jsonl",
    "notes.json",
    "skills.json",
    "task.json",
    "task_undo.json",
];

fn protected(name: &str) -> bool {
    PROTECTED.contains(&name.to_ascii_lowercase().as_str())
}

fn owned_name(name: &str) -> bool {
    if protected(name) {
        return false;
    }
    if name.to_ascii_lowercase().ends_with(".part") {
        return true;
    }
    OWNED_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

fn owned_stale(name: &str, age: Duration, active_download: bool) -> bool {
    if !owned_name(name) || age <= STALE_AGE {
        return false;
    }
    !(name.to_ascii_lowercase().ends_with(".part") && active_download)
}

fn sweep(directory: &Path, active_download: bool, now: SystemTime) -> usize {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let age = metadata
            .modified()
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .unwrap_or_default();
        if owned_stale(&name, age, active_download) && std::fs::remove_file(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(windows)]
fn lower_priority() {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn SetThreadPriority(thread: *mut c_void, priority: i32) -> i32;
    }
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), -2);
    }
}

#[cfg(not(windows))]
fn lower_priority() {}

pub(crate) fn sweep_now() -> usize {
    let active_download = crate::generate::download_active();
    let now = SystemTime::now();
    let mut removed = sweep(&std::env::temp_dir(), active_download, now);
    removed += sweep(&crate::config::data_root(), active_download, now);
    removed
}

pub(crate) fn start() {
    let _ = std::thread::Builder::new()
        .name("murmur-hygiene".to_string())
        .spawn(|| {
            lower_priority();
            std::thread::sleep(START_DELAY);
            let _ = sweep_now();
        });
}

#[cfg(test)]
mod tests {
    use super::{owned_stale, sweep};
    use std::time::{Duration, SystemTime};

    #[test]
    fn cleanup_keeps_user_files_and_recent_or_active_downloads() {
        let old = Duration::from_secs(25 * 60 * 60);
        let young = Duration::from_secs(60 * 60);
        assert!(owned_stale("murmur-screen-12-1.jpg", old, false));
        assert!(owned_stale("dictate-activity-save-99", old, false));
        assert!(owned_stale("dictate-pc-55", old, false));
        assert!(owned_stale("murmur-audio-clip.wav", old, false));
        assert!(owned_stale("model.gguf.part", old, false));
        assert!(!owned_stale("model.gguf.part", old, true));
        assert!(!owned_stale("murmur-screen-12-1.jpg", young, false));
        assert!(!owned_stale("holiday photo.jpg", old, false));
        assert!(!owned_stale("notes.txt", old, false));
        assert!(!owned_stale("config.json", old, false));
        assert!(!owned_stale("history.jsonl", old, false));
        assert!(!owned_stale("notes.json", old, false));
        assert!(!owned_stale("skills.json", old, false));
        assert!(!owned_stale("model.gguf", old, false));

        let dir = std::env::temp_dir().join(format!("murmur-hygiene-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("test dir");
        let old_file = dir.join("murmur-screen-old.jpg");
        let user_file = dir.join("report.docx");
        let protected_file = dir.join("config.json");
        let active_part = dir.join("weights.bin.part");
        let folder = dir.join("murmur-agent-folder");
        for path in [&old_file, &user_file, &protected_file, &active_part] {
            std::fs::write(path, b"x").expect("fixture");
        }
        std::fs::create_dir_all(&folder).expect("folder");
        let now = SystemTime::now() + Duration::from_secs(48 * 60 * 60);
        assert_eq!(sweep(&dir, true, now), 1);
        assert!(!old_file.exists());
        assert!(user_file.exists());
        assert!(protected_file.exists());
        assert!(active_part.exists());
        assert!(folder.exists());
        assert_eq!(sweep(&dir, false, now), 1);
        assert!(!active_part.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
