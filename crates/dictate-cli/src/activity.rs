// SPDX-License-Identifier: AGPL-3.0-only
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const LIMIT: usize = 60;
const FIELD_CHARS: usize = 200;
const VIEW: usize = 30;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    pub at: u64,
    pub action: String,
    pub target: String,
    pub result: String,
    pub ok: bool,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

fn clean(text: &str) -> String {
    let single = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if single.chars().count() <= FIELD_CHARS {
        return single;
    }
    let mut out: String = single.chars().take(FIELD_CHARS - 1).collect();
    out.push('…');
    out
}

fn path_in(root: &Path) -> PathBuf {
    root.join("activity.json")
}

fn list_in(root: &Path, limit: usize) -> Vec<Entry> {
    let Ok(text) = fs::read_to_string(path_in(root)) else {
        return Vec::new();
    };
    let mut entries: Vec<Entry> = serde_json::from_str(&text).unwrap_or_default();
    entries.truncate(limit);
    entries
}

fn record_in(root: &Path, action: &str, target: &str, result: &str, ok: bool) {
    if action.trim().is_empty() {
        return;
    }
    let mut entries = list_in(root, LIMIT);
    entries.insert(
        0,
        Entry {
            at: now(),
            action: clean(&crate::secure::redact_log(action)),
            target: clean(&crate::secure::redact_log(target)),
            result: clean(&crate::secure::redact_log(result)),
            ok,
        },
    );
    entries.truncate(LIMIT);
    let _ = fs::create_dir_all(root);
    if let Ok(text) = serde_json::to_string_pretty(&entries) {
        let _ = fs::write(path_in(root), text);
    }
}

pub fn record(action: &str, target: &str, result: &str, ok: bool) {
    record_in(&crate::config::data_root(), action, target, result, ok);
}

pub fn list(limit: usize) -> Vec<Entry> {
    list_in(&crate::config::data_root(), limit.clamp(1, LIMIT))
}

pub(crate) fn clear_in(root: &Path) -> Result<(), String> {
    let file = path_in(root);
    match fs::remove_file(&file) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("{}: {error}", file.display())),
    }
}

pub fn as_json() -> String {
    serde_json::json!({
        "entries": list(VIEW),
        "can_undo": crate::pc::can_undo(),
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("dictate-activity-{name}-{}", std::process::id()))
    }

    #[test]
    fn entries_are_newest_first_capped_and_cleaned() {
        let root = root("order");
        let _ = fs::remove_dir_all(&root);
        for index in 0..(LIMIT + 3) {
            record_in(
                &root,
                "run_command",
                "Get-Date",
                &format!("line {index}\nnext"),
                index % 2 == 0,
            );
        }
        let entries = list_in(&root, LIMIT);
        assert_eq!(entries.len(), LIMIT);
        let newest = &entries[0];
        assert_eq!(newest.action, "run_command");
        assert_eq!(newest.result, format!("line {} next", LIMIT + 2));
        assert!(newest.ok);
        assert!(!list_in(&root, 1)[0].result.contains('\n'));
        assert!(list_in(&root.join("missing"), 5).is_empty());
        record_in(&root, "  ", "x", "y", true);
        assert!(list_in(&root, LIMIT)
            .iter()
            .all(|entry| !entry.action.is_empty()));
        let _ = fs::remove_dir_all(&root);
    }
}
