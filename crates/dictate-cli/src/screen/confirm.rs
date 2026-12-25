// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

pub(super) enum PendingAction {
    Control(Control),
    Point {
        x: i32,
        y: i32,
        right: bool,
        count: u8,
    },
    Drag {
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
    },
    Type {
        control: Option<Control>,
        text: String,
    },
    Key {
        control: Option<Control>,
        keys: String,
    },
}

pub(super) fn pending_info(action: &PendingAction) -> (&'static str, String) {
    match action {
        PendingAction::Control(control) => ("click_control", control.name.clone()),
        PendingAction::Point { x, y, .. } => ("click_at", format!("{x}, {y}")),
        PendingAction::Drag { x1, y1, x2, y2 } => ("drag", format!("{x1}, {y1} to {x2}, {y2}")),
        PendingAction::Type { control, .. } => (
            "type_text",
            control
                .as_ref()
                .map(|control| control.name.clone())
                .unwrap_or_else(|| "the field in front".to_string()),
        ),
        PendingAction::Key { control, keys } => (
            "press_key",
            control
                .as_ref()
                .map(|control| control.name.clone())
                .unwrap_or_else(|| keys.clone()),
        ),
    }
}

/// Asks the person before typing into a sign-in, verification or payment
/// field, and before typing anything that looks like a password, key or
/// token. Returns `None` when neither applies.
pub fn ask_sensitive_type(window: usize, text: &str) -> Result<Option<String>, String> {
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let control = focused_control(window);
    if let Some(control) = &control {
        if control.password {
            return Err(
                "The field in front is a password field. Murmur will not type in it.".to_string(),
            );
        }
    }
    let sensitive = control
        .as_ref()
        .is_some_and(|control| describe::is_sensitive_field(&control.name));
    let secret = crate::secure::secret_like(text);
    if !sensitive && !secret {
        return Ok(None);
    }
    forget();
    crate::desktop::forget();
    crate::pc::forget();
    if let Ok(mut slot) = PENDING.lock() {
        *slot = Some(Pending {
            window,
            action: PendingAction::Type {
                control: control.clone(),
                text: text.to_string(),
            },
            at: std::time::Instant::now(),
        });
    }
    if sensitive {
        let name = control
            .as_ref()
            .map(|control| control.name.clone())
            .unwrap_or_default();
        return Ok(Some(format!(
            "Type into \"{name}\"? Nothing is typed until you confirm, within 60 seconds."
        )));
    }
    let place = control
        .as_ref()
        .map(|control| format!(" into \"{}\"", control.name))
        .unwrap_or_default();
    Ok(Some(format!(
        "This text looks like a password, key or token. Type it{place} anyway?"
    )))
}

pub(super) fn risky_combo(key: &Key) -> Option<&'static str> {
    if key.mods.win && !key.mods.ctrl && !key.mods.alt && !key.mods.shift {
        match key.vk {
            0x4C => return Some("It locks this computer."),
            0x52 => return Some("It opens the Run dialog."),
            _ => {}
        }
    }
    if key.mods.alt && !key.mods.ctrl && !key.mods.shift && !key.mods.win && key.vk == 0x73 {
        return Some("It closes the window in front.");
    }
    if key.mods.ctrl && key.mods.shift && !key.mods.alt && !key.mods.win && key.vk == 0x1B {
        return Some("It opens Task Manager.");
    }
    None
}

/// Asks the person before risky key combinations and before Enter in a message
/// box, where it can send what was typed. Returns `None` for every other key.
pub fn ask_send_key(window: usize, keys: &str) -> Result<Option<String>, String> {
    let key = key_of(keys)?;
    if let Some(reason) = risky_combo(&key) {
        if !platform::front(window) {
            return Err(NOT_FRONT.to_string());
        }
        forget();
        crate::desktop::forget();
        crate::pc::forget();
        if let Ok(mut slot) = PENDING.lock() {
            *slot = Some(Pending {
                window,
                action: PendingAction::Key {
                    control: None,
                    keys: keys.to_string(),
                },
                at: std::time::Instant::now(),
            });
        }
        return Ok(Some(format!(
            "Press {}? {reason} Nothing is done until you confirm, within 60 seconds.",
            key.label
        )));
    }
    if key.vk != 0x0D || key.mods.ctrl || key.mods.alt || key.mods.shift || key.mods.win {
        return Ok(None);
    }
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let Some(control) = focused_control(window) else {
        return Ok(None);
    };
    if control.password || !editable_control(&control) {
        return Ok(None);
    }
    let screen = read(window)?;
    let sends = describe::is_send_field(&control.name)
        || (describe::is_chat_window(&screen.title) && !describe::blocks_enter_send(&control.name));
    if !sends {
        return Ok(None);
    }
    forget();
    crate::desktop::forget();
    crate::pc::forget();
    if let Ok(mut slot) = PENDING.lock() {
        *slot = Some(Pending {
            window,
            action: PendingAction::Key {
                control: Some(control.clone()),
                keys: "enter".to_string(),
            },
            at: std::time::Instant::now(),
        });
    }
    Ok(Some(format!(
        "Press Enter in \"{}\"? It may send the message.",
        control.name
    )))
}

pub(super) fn point_in(bounds: Rect, x: i32, y: i32) -> bool {
    x >= bounds.x
        && y >= bounds.y
        && x < bounds.x.saturating_add(bounds.width)
        && y < bounds.y.saturating_add(bounds.height)
}

pub fn on_active_monitor(x: i32, y: i32) -> bool {
    platform::on_monitor(x, y)
}

pub(super) struct Pending {
    window: usize,
    pub(super) action: PendingAction,
    at: std::time::Instant,
}

pub(super) static PENDING: std::sync::Mutex<Option<Pending>> = std::sync::Mutex::new(None);
pub(super) const CONFIRM_FOR: std::time::Duration = std::time::Duration::from_secs(60);

pub fn forget() {
    if let Ok(mut slot) = PENDING.lock() {
        *slot = None;
    }
}

pub fn ask(window: usize, reference: &str) -> Result<String, String> {
    let wanted = checked_name(reference)?;
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let screen = answer(move || platform::read(window))?;
    let control = pick(&screen.controls, &wanted)?.clone();
    forget();
    crate::desktop::forget();
    crate::pc::forget();
    if let Ok(mut slot) = PENDING.lock() {
        *slot = Some(Pending {
            window,
            action: PendingAction::Control(control.clone()),
            at: std::time::Instant::now(),
        });
    }
    Ok(format!("Press \"{}\"?", control.name))
}

pub fn ask_point(window: usize, x: i32, y: i32, right: bool, count: u8) -> Result<String, String> {
    if !(1..=2).contains(&count) {
        return Err("The click count must be 1 or 2.".to_string());
    }
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let bounds = answer(move || platform::bounds(window))?;
    if !point_in(bounds, x, y) || !platform::on_monitor(x, y) {
        return Err("The click point is outside the window or the active monitors.".to_string());
    }
    forget();
    crate::desktop::forget();
    crate::pc::forget();
    if let Ok(mut slot) = PENDING.lock() {
        *slot = Some(Pending {
            window,
            action: PendingAction::Point { x, y, right, count },
            at: std::time::Instant::now(),
        });
    }
    let verb = match (right, count) {
        (true, 2) => "Right-click twice",
        (true, _) => "Right-click",
        (false, 2) => "Double-click",
        (false, _) => "Click",
    };
    Ok(format!("{verb} at ({x}, {y})?"))
}

pub fn ask_drag(window: usize, x1: i32, y1: i32, x2: i32, y2: i32) -> Result<String, String> {
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let bounds = answer(move || platform::bounds(window))?;
    if !point_in(bounds, x1, y1)
        || !point_in(bounds, x2, y2)
        || !platform::on_monitor(x1, y1)
        || !platform::on_monitor(x2, y2)
    {
        return Err("The drag points are outside the window or the active monitors.".to_string());
    }
    forget();
    crate::desktop::forget();
    crate::pc::forget();
    if let Ok(mut slot) = PENDING.lock() {
        *slot = Some(Pending {
            window,
            action: PendingAction::Drag { x1, y1, x2, y2 },
            at: std::time::Instant::now(),
        });
    }
    Ok(format!("Drag from ({x1}, {y1}) to ({x2}, {y2})?"))
}
pub(super) fn expired_confirmation() -> String {
    format!(
        "The confirmation expired after {} s, so nothing was done. Ask again to try it.",
        CONFIRM_FOR.as_secs()
    )
}

pub fn confirm_remaining() -> Option<u64> {
    let slot = PENDING.lock().ok()?;
    let pending = slot.as_ref()?;
    let left = CONFIRM_FOR.checked_sub(pending.at.elapsed())?;
    Some(left.as_secs_f64().ceil() as u64)
}

pub fn confirm() -> Result<String, String> {
    let pending = PENDING
        .lock()
        .ok()
        .and_then(|mut slot| slot.take())
        .ok_or_else(|| "There is nothing waiting for a confirmation.".to_string())?;
    if pending.at.elapsed() > CONFIRM_FOR {
        return Err(expired_confirmation());
    }
    if !allowed() {
        return Err(OFF.to_string());
    }
    if !platform::front(pending.window) {
        return Err(NOT_FRONT.to_string());
    }
    let window = pending.window;
    let (action, target) = pending_info(&pending.action);
    let result = match pending.action {
        PendingAction::Control(control) => answer(move || platform::click(window, &control)),
        PendingAction::Point { x, y, right, count } => {
            answer(move || platform::click_at(window, x, y, right, count))
        }
        PendingAction::Drag { x1, y1, x2, y2 } => {
            answer(move || platform::drag(window, x1, y1, x2, y2))
        }
        PendingAction::Type { text, .. } => type_text_with(window, &text, false),
        PendingAction::Key { keys, .. } => press_key(window, &keys),
    };
    invalidate();
    match &result {
        Ok(done) => crate::activity::record(action, &target, done, true),
        Err(error) => crate::activity::record(action, &target, error, false),
    }
    result
}

pub fn pending_rect() -> Result<Rect, String> {
    let slot = PENDING
        .lock()
        .map_err(|_| "The confirmation could not be read.".to_string())?;
    let pending = slot
        .as_ref()
        .ok_or_else(|| "There is nothing waiting for a confirmation.".to_string())?;
    if pending.at.elapsed() > CONFIRM_FOR {
        return Err(expired_confirmation());
    }
    let window = pending.window;
    match &pending.action {
        PendingAction::Control(control) => {
            let control = control.clone();
            answer(move || platform::rect(window, &control))
        }
        PendingAction::Point { x, y, .. } => Ok(Rect {
            x: x - 12,
            y: y - 12,
            width: 24,
            height: 24,
        }),
        PendingAction::Drag { x1, y1, x2, y2 } => Ok(Rect {
            x: (*x1).min(*x2) - 12,
            y: (*y1).min(*y2) - 12,
            width: (x1 - x2).abs() + 24,
            height: (y1 - y2).abs() + 24,
        }),
        PendingAction::Type {
            control: Some(control),
            ..
        } => {
            let control = control.clone();
            answer(move || platform::rect(window, &control))
        }
        PendingAction::Type { control: None, .. } => window_bounds(window)
            .ok_or_else(|| "The target field could not be located.".to_string()),
        PendingAction::Key {
            control: Some(control),
            ..
        } => {
            let control = control.clone();
            answer(move || platform::rect(window, &control))
        }
        PendingAction::Key { control: None, .. } => {
            Err("That key has no control to point at.".to_string())
        }
    }
}
