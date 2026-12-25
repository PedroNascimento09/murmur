// SPDX-License-Identifier: AGPL-3.0-only
//! Clears the local memory Murmur keeps between requests.

use std::path::Path;

fn keep(errors: &mut Vec<String>, result: Result<(), String>) {
    if let Err(error) = result {
        errors.push(error);
    }
}

fn clear_files(root: &Path) -> Result<(), String> {
    let mut errors = Vec::new();
    keep(&mut errors, crate::notes::clear_in(root));
    crate::task::forget_in(&root.join("task.json"));
    keep(
        &mut errors,
        crate::skills::clear_at(&root.join("skills.json")),
    );
    keep(&mut errors, crate::reminders::clear_in(root));
    keep(&mut errors, crate::history::clear_in(root));
    keep(&mut errors, crate::activity::clear_in(root));
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join(" "))
    }
}

/// Clears dictation history, notes, task memory and task history, learned
/// recipes, reminders, screen memory and recent actions.
pub fn forget_all() -> Result<(), String> {
    let result = clear_files(&crate::config::data_root());
    crate::task::forget();
    crate::eyes::forget();
    crate::screen::forget();
    crate::desktop::forget();
    crate::pc::forget();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forget_in_clears_every_local_memory_file() {
        let root = std::env::temp_dir().join(format!("murmur-memory-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        for name in [
            "task.json",
            "task_history.json",
            "skills.json",
            "reminders.json",
            "activity.json",
            "history.jsonl",
            "notes.json",
        ] {
            std::fs::write(root.join(name), "[]").unwrap();
        }
        clear_files(&root).unwrap();
        for name in [
            "task.json",
            "task_history.json",
            "skills.json",
            "reminders.json",
            "activity.json",
            "history.jsonl",
        ] {
            assert!(!root.join(name).exists(), "{name} should be removed");
        }
        assert_eq!(
            std::fs::read_to_string(root.join("notes.json"))
                .unwrap()
                .trim(),
            "[]"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
