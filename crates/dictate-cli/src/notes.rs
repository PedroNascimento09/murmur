// SPDX-License-Identifier: AGPL-3.0-only
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Note {
    pub id: String,
    pub text: String,
    pub at: u64,
}

fn path_in(root: &Path) -> PathBuf {
    root.join("notes.json")
}

fn path() -> PathBuf {
    path_in(&crate::config::data_root())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

pub fn list() -> Vec<Note> {
    let Ok(text) = fs::read_to_string(path()) else {
        return Vec::new();
    };
    let mut notes: Vec<Note> = serde_json::from_str(&text).unwrap_or_default();
    notes.sort_by_key(|note| std::cmp::Reverse(note.at));
    notes
}

fn write_in(root: &Path, notes: &[Note]) -> Result<(), String> {
    let file = path_in(root);
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(notes).map_err(|error| error.to_string())?;
    fs::write(&file, text).map_err(|error| format!("{}: {error}", file.display()))
}

fn write(notes: &[Note]) -> Result<(), String> {
    write_in(&crate::config::data_root(), notes)
}

pub fn add(text: &str) -> Result<Note, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("a note needs some words".to_string());
    }
    let at = now();
    let mut notes = list();
    let note = Note {
        id: format!("{at}-{:03}", notes.len() % 1000),
        text: text.to_string(),
        at,
    };
    notes.push(note.clone());
    write(&notes)?;
    Ok(note)
}

pub fn update(id: &str, text: &str) -> Result<Note, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("a note needs some words".to_string());
    }
    let mut notes = list();
    let note = notes
        .iter_mut()
        .find(|note| note.id == id)
        .ok_or_else(|| "there is no note with that id".to_string())?;
    note.text = text.to_string();
    let updated = note.clone();
    write(&notes)?;
    Ok(updated)
}

pub fn remove(id: &str) -> Result<(), String> {
    let mut notes = list();
    let before = notes.len();
    notes.retain(|note| note.id != id);
    if notes.len() == before {
        return Err("there is no note with that id".to_string());
    }
    write(&notes)
}

pub(crate) fn clear_in(root: &Path) -> Result<(), String> {
    write_in(root, &[])
}

pub fn clear() -> Result<(), String> {
    clear_in(&crate::config::data_root())
}

pub fn as_json() -> String {
    let notes = list();
    let items: Vec<serde_json::Value> = notes
        .iter()
        .map(|note| serde_json::json!({ "id": note.id, "text": note.text, "at": note.at }))
        .collect();
    serde_json::json!({ "notes": items, "count": items.len() }).to_string()
}
