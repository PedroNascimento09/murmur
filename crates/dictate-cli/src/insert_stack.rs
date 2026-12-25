// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

#[derive(Clone, PartialEq)]
pub struct Record {
    pub(super) target: usize,
    pub(super) text: String,
    pub(super) previous: Option<String>,
}

pub(super) static LAST_INSERT: std::sync::Mutex<Option<Record>> = std::sync::Mutex::new(None);

pub(super) static STACK: std::sync::Mutex<Vec<Record>> = std::sync::Mutex::new(Vec::new());
pub(super) const KEPT: usize = 8;

pub(super) fn remember_last(target: usize, text: &str) {
    if let Ok(mut slot) = LAST_INSERT.lock() {
        *slot = Some(Record {
            target,
            text: text.to_string(),
            previous: None,
        });
    }
    if let Ok(mut stack) = STACK.lock() {
        stack.push(Record {
            target,
            text: text.to_string(),
            previous: None,
        });
        if stack.len() > KEPT {
            stack.remove(0);
        }
    }
}

pub(super) fn undo_step(record: &Record) -> (String, Option<String>, Option<Record>) {
    match &record.previous {
        Some(raw) => (
            record.text.clone(),
            Some(raw.clone()),
            Some(Record {
                target: record.target,
                text: raw.clone(),
                previous: Some(record.text.clone()),
            }),
        ),
        None => (record.text.clone(), None, None),
    }
}

pub fn replace_recorded(window: usize, raw: &str, cleaned: &str) -> Result<(), String> {
    replace_with(window, raw, cleaned, "type")
}

pub(super) fn added_text<'a>(previous: &str, text: &'a str) -> Option<&'a str> {
    text.strip_prefix(previous)
}

/// Types only what was added to the already typed text, so a growing live
/// transcript does not rewrite the whole sentence on every update.
pub fn extend_recorded(window: usize, previous: &str, text: &str) -> Result<(), String> {
    let recorded = LAST_INSERT.lock().ok().and_then(|slot| slot.clone());
    let matches = recorded
        .as_ref()
        .is_some_and(|record| record.target == window && record.text == previous);
    if !matches {
        return Err(
            "Murmur cannot verify the previous text or cursor position, so it did not change the field."
                .to_string(),
        );
    }
    let Some(suffix) = added_text(previous, text) else {
        return Err("the new text does not extend the text already typed".to_string());
    };
    #[cfg(windows)]
    {
        if suffix.is_empty() {
            return Ok(());
        }
        if type_raw(window, suffix).is_err() {
            paste_quick(window, suffix)?;
        }
        remember_last(window, text);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = suffix;
        replace_with(window, previous, text, "type")
    }
}

pub fn last_matches(window: usize, text: &str) -> bool {
    LAST_INSERT.lock().is_ok_and(|slot| {
        slot.as_ref()
            .is_some_and(|record| record.target == window && record.text == text)
    })
}

pub fn replace_with(window: usize, raw: &str, cleaned: &str, mode: &str) -> Result<(), String> {
    let recorded = LAST_INSERT.lock().ok().and_then(|slot| slot.clone());
    let matches = recorded
        .as_ref()
        .is_some_and(|record| record.target == window && record.text == raw);
    if !matches {
        return Err("Murmur cannot verify the previous text or cursor position, so it did not change the field.".to_string());
    }
    delete_back(window, raw)?;
    if cleaned.is_empty() {
        if let Ok(mut slot) = LAST_INSERT.lock() {
            *slot = None;
        }
        return Ok(());
    }
    match mode {
        "paste" => paste(window, cleaned)?,
        "clipboard" => {
            crate::clipboard::keep(cleaned)?;
            if let Ok(mut slot) = LAST_INSERT.lock() {
                if slot.as_ref().is_some_and(|record| record.target == window) {
                    *slot = None;
                }
            }
        }
        _ => {
            type_text(window, cleaned)?;
            if let Ok(mut slot) = LAST_INSERT.lock() {
                *slot = Some(Record {
                    target: window,
                    text: cleaned.to_string(),
                    previous: Some(raw.to_string()),
                });
            }
        }
    }
    Ok(())
}

pub(super) fn pop_stack() -> Option<Record> {
    STACK.lock().ok().and_then(|mut stack| stack.pop())
}

pub(super) fn drop_from_stack(text: &str) {
    if let Ok(mut stack) = STACK.lock() {
        if stack.last().is_some_and(|record| record.text == text) {
            stack.pop();
        }
    }
}

pub fn undo_last() -> Result<bool, String> {
    let record = match LAST_INSERT.lock().ok().and_then(|slot| slot.clone()) {
        Some(record) => record,
        None => {
            let older = pop_stack().ok_or_else(|| {
                "there is no dictation to undo; the last text Murmur typed is already gone"
                    .to_string()
            })?;
            delete_back(older.target, &older.text)?;
            return Ok(false);
        }
    };
    let (gone, back, next) = undo_step(&record);
    drop_from_stack(&gone);
    delete_back(record.target, &gone)?;
    if let Some(raw) = back {
        type_text(record.target, &raw)?;
        if let Ok(mut slot) = LAST_INSERT.lock() {
            *slot = next;
        }
        return Ok(true);
    }
    if let Ok(mut slot) = LAST_INSERT.lock() {
        if slot.as_ref() == Some(&record) {
            *slot = None;
        }
    }
    Ok(false)
}
