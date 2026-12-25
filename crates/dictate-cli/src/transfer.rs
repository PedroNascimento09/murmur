// SPDX-License-Identifier: AGPL-3.0-only
//! Reads another window without losing the field the user is typing in.
use crate::desktop::WindowInfo;

pub(crate) struct Transfer {
    pub(crate) title: String,
    pub(crate) source: &'static str,
    pub(crate) text: String,
}

impl Transfer {
    pub(crate) fn summary(&self) -> String {
        format!(
            "From \"{}\" via {}:\n{}",
            self.title,
            self.source,
            self.text.chars().take(3_000).collect::<String>()
        )
    }
}

/// Runs a switch away from the current window and always puts the original
/// window and focused control back, also when the action fails.
pub(crate) fn with_focus_restored<T>(
    original: usize,
    original_control: Option<String>,
    action: &mut dyn FnMut() -> Result<T, String>,
    restore: &mut dyn FnMut(usize, Option<String>),
) -> Result<T, String> {
    let outcome = action();
    restore(original, original_control);
    outcome
}

fn restore_focus(original: usize, control: Option<String>) {
    if original == 0 {
        return;
    }
    if crate::insert::focus_window(original).is_err() {
        return;
    }
    let Some(name) = control else {
        return;
    };
    let already =
        crate::screen::focused_control(original).is_some_and(|focused| focused.name == name);
    if !already {
        let _ = crate::screen::click_with(original, &name, false);
    }
}

fn with_window<T>(
    secondary: usize,
    action: &mut dyn FnMut() -> Result<T, String>,
) -> Result<T, String> {
    let original = crate::insert::foreground()
        .ok()
        .map(|(handle, _)| handle)
        .unwrap_or(0);
    let original_control = if original == 0 {
        None
    } else {
        crate::screen::focused_control(original).map(|control| control.name)
    };
    let switched = std::cell::Cell::new(false);
    let mut wrapped = || {
        if secondary != 0 && secondary != original {
            crate::desktop::focus(secondary)?;
            switched.set(true);
        }
        action()
    };
    with_focus_restored(
        original,
        original_control,
        &mut wrapped,
        &mut |orig, ctl| {
            if switched.get() {
                restore_focus(orig, ctl);
            }
        },
    )
}

fn uia_text(window: usize) -> Option<String> {
    let screen = crate::screen::read(window).ok()?;
    let mut lines = Vec::new();
    if !screen.title.trim().is_empty() {
        lines.push(screen.title.clone());
    }
    for control in &screen.controls {
        let name = control.name.trim();
        let value = control.value.trim();
        if !name.is_empty() && !value.is_empty() {
            lines.push(format!("{name}: {value}"));
        } else if !name.is_empty() {
            lines.push(name.to_string());
        } else if !value.is_empty() {
            lines.push(value.to_string());
        }
    }
    if !screen.text.trim().is_empty() {
        lines.push(screen.text.trim().to_string());
    }
    let text = lines.join("\n");
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

fn read_window(window: &WindowInfo) -> Result<Transfer, String> {
    if let Some(text) = uia_text(window.handle) {
        return Ok(Transfer {
            title: window.title.clone(),
            source: "uia",
            text,
        });
    }
    if let Some(text) = crate::eyes::frame_text(window.handle) {
        return Ok(Transfer {
            title: window.title.clone(),
            source: "ocr",
            text,
        });
    }
    Err(format!(
        "\"{}\" has no readable text right now.",
        window.title
    ))
}

fn resolve(window: Option<usize>, target: &str) -> Result<WindowInfo, String> {
    let list = crate::desktop::list()?;
    if let Some(handle) = window.filter(|handle| *handle != 0) {
        if let Some(found) = list.iter().find(|item| item.handle == handle) {
            return Ok(found.clone());
        }
        return Err("That window is not open any more.".to_string());
    }
    crate::desktop::pick_window(&list, target)
}

pub(crate) fn read_from(window: Option<usize>, target: &str) -> Result<Transfer, String> {
    let secondary = resolve(window, target)?;
    if let Ok(direct) = read_window(&secondary) {
        return Ok(direct);
    }
    with_window(secondary.handle, &mut || read_window(&secondary))
}

#[cfg(test)]
mod tests {
    use super::with_focus_restored;

    #[test]
    fn focus_is_restored_after_success_and_error() {
        let mut calls = Vec::new();
        let mut ok_action = || Ok::<&'static str, String>("done");
        let outcome = with_focus_restored(
            10,
            Some("Subject".to_string()),
            &mut ok_action,
            &mut |window, control| calls.push((window, control)),
        );
        assert_eq!(outcome, Ok("done"));
        assert_eq!(calls, vec![(10, Some("Subject".to_string()))]);

        calls.clear();
        let mut bad_action = || Err::<(), String>("read failed".to_string());
        let outcome = with_focus_restored(
            10,
            Some("Subject".to_string()),
            &mut bad_action,
            &mut |window, control| calls.push((window, control)),
        );
        assert_eq!(outcome, Err("read failed".to_string()));
        assert_eq!(calls, vec![(10, Some("Subject".to_string()))]);
        assert_eq!(format!("{}", calls.len()), "1");
    }
}
