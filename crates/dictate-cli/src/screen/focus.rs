// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

pub(super) fn editable_control(control: &Control) -> bool {
    matches!(control.kind.as_str(), "document" | "field" | "combo box")
}

pub(super) static LAST_EDITABLE: std::sync::Mutex<Vec<(usize, Control)>> =
    std::sync::Mutex::new(Vec::new());

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum FocusChoice {
    Keep,
    Restore(Control),
    None,
}

pub(super) fn focus_choice(editable: bool, remembered: Option<&Control>) -> FocusChoice {
    if editable {
        FocusChoice::Keep
    } else if let Some(control) = remembered {
        FocusChoice::Restore(control.clone())
    } else {
        FocusChoice::None
    }
}

pub(super) fn remember_editable(window: usize, control: &Control) {
    if window == 0 || !editable_control(control) {
        return;
    }
    if let Ok(mut list) = LAST_EDITABLE.lock() {
        list.retain(|(kept, saved)| {
            !(*kept == window && saved.name == control.name && saved.kind == control.kind)
        });
        if list.len() >= 32 {
            list.remove(0);
        }
        list.push((window, control.clone()));
    }
}

pub(super) fn last_editable(window: usize) -> Option<Control> {
    let list = LAST_EDITABLE.lock().ok()?;
    list.iter()
        .rev()
        .find(|(kept, _)| *kept == window)
        .map(|(_, control)| control.clone())
}

pub(super) const ELEVATION_MESSAGE: &str =
    "Target window is running as Administrator; run Murmur as Administrator or click it manually.";

pub(super) fn elevation_message(
    target_elevated: bool,
    self_elevated: bool,
) -> Option<&'static str> {
    (target_elevated && !self_elevated).then_some(ELEVATION_MESSAGE)
}

#[cfg(windows)]
mod elevation {
    use std::ffi::c_void;
    use std::sync::Mutex;

    static CACHE: Mutex<Vec<(u32, bool)>> = Mutex::new(Vec::new());
    static SELF: Mutex<Option<bool>> = Mutex::new(None);

    #[repr(C)]
    struct TokenElevation {
        elevated: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, process: u32) -> *mut c_void;
        fn GetCurrentProcess() -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(process: *mut c_void, access: u32, token: *mut *mut c_void) -> i32;
        fn GetTokenInformation(
            token: *mut c_void,
            class: i32,
            info: *mut c_void,
            length: u32,
            returned: *mut u32,
        ) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetWindowThreadProcessId(window: *mut c_void, process: *mut u32) -> u32;
    }

    fn token_elevated(process: *mut c_void) -> bool {
        const TOKEN_QUERY: u32 = 8;
        const TOKEN_ELEVATION_CLASS: i32 = 20;
        let mut token: *mut c_void = std::ptr::null_mut();
        let opened = unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) };
        if opened == 0 || token.is_null() {
            return false;
        }
        let mut info = TokenElevation { elevated: 0 };
        let mut returned = 0u32;
        let read = unsafe {
            GetTokenInformation(
                token,
                TOKEN_ELEVATION_CLASS,
                std::ptr::from_mut::<TokenElevation>(&mut info).cast::<c_void>(),
                std::mem::size_of::<TokenElevation>() as u32,
                &mut returned,
            )
        };
        unsafe {
            CloseHandle(token);
        }
        read != 0 && info.elevated != 0
    }

    fn self_elevated() -> bool {
        if let Ok(slot) = SELF.lock() {
            if let Some(value) = *slot {
                return value;
            }
        }
        let elevated = token_elevated(unsafe { GetCurrentProcess() });
        if let Ok(mut slot) = SELF.lock() {
            *slot = Some(elevated);
        }
        elevated
    }

    fn process_elevated(pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        if let Ok(cache) = CACHE.lock() {
            if let Some((_, value)) = cache.iter().find(|(kept, _)| *kept == pid) {
                return *value;
            }
        }
        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        let elevated = if process.is_null() {
            false
        } else {
            let value = token_elevated(process);
            unsafe {
                CloseHandle(process);
            }
            value
        };
        if let Ok(mut cache) = CACHE.lock() {
            if cache.len() >= 64 {
                cache.remove(0);
            }
            cache.push((pid, elevated));
        }
        elevated
    }

    pub(super) fn blocked(window: usize) -> bool {
        if window == 0 || self_elevated() {
            return false;
        }
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(window as *mut c_void, &mut pid);
        }
        process_elevated(pid)
    }
}

#[cfg(not(windows))]
mod elevation {
    pub(super) fn blocked(_window: usize) -> bool {
        false
    }
}

pub(super) fn hung_message(title: &str) -> String {
    format!("Window '{title}' is not responding right now; waiting or try another window.")
}

#[cfg(windows)]
mod hung {
    use std::ffi::c_void;

    #[link(name = "user32")]
    extern "system" {
        fn IsHungAppWindow(window: *mut c_void) -> i32;
        fn GetWindowTextLengthW(window: *mut c_void) -> i32;
        fn GetWindowTextW(window: *mut c_void, buffer: *mut u16, capacity: i32) -> i32;
    }

    pub(super) fn is_hung(window: usize) -> bool {
        window != 0 && unsafe { IsHungAppWindow(window as *mut c_void) } != 0
    }

    pub(super) fn title(window: usize) -> String {
        let raw = window as *mut c_void;
        let length = unsafe { GetWindowTextLengthW(raw) };
        if length <= 0 {
            return "window".to_string();
        }
        let mut buffer = vec![0u16; (length as usize + 1).min(512)];
        let written = unsafe { GetWindowTextW(raw, buffer.as_mut_ptr(), buffer.len() as i32) };
        if written <= 0 {
            return "window".to_string();
        }
        let title = String::from_utf16_lossy(&buffer[..written as usize]);
        let title = title.trim();
        if title.is_empty() {
            "window".to_string()
        } else {
            title.to_string()
        }
    }
}

#[cfg(not(windows))]
mod hung {
    pub(super) fn is_hung(_window: usize) -> bool {
        false
    }

    pub(super) fn title(_window: usize) -> String {
        String::new()
    }
}

/// Rejects a frozen window before UIA or SendInput can hang on it.
pub(crate) fn hung_block(window: usize) -> Option<String> {
    if !hung::is_hung(window) {
        return None;
    }
    Some(hung_message(&hung::title(window)))
}

pub(super) fn highlight_elevated(window: usize) {
    let Some(bounds) = window_bounds(window) else {
        return;
    };
    let scene = serde_json::json!({
        "window": window,
        "seconds": 8,
        "items": [{
            "x": bounds.x,
            "y": bounds.y,
            "width": bounds.width,
            "height": bounds.height,
            "label": "Administrator",
            "shape": "circle",
        }],
    });
    crate::coordinator::annotate(scene);
}

/// Returns a clear message when the target window is elevated and Murmur is
/// not, so clicks are not sent blindly through UIPI.
pub(crate) fn elevation_block(window: usize) -> Option<String> {
    if !elevation::blocked(window) {
        return None;
    }
    highlight_elevated(window);
    elevation_message(true, false).map(str::to_string)
}

/// Returns true when the focused control accepts typing, restoring a fallen
/// web input focus with UIA SetFocus when the window itself is still in front.
pub(crate) fn refocus_editable(window: usize) -> bool {
    if window == 0 {
        return false;
    }
    let editable = platform::front(window) && platform::editable(window).unwrap_or(false);
    match focus_choice(editable, last_editable(window).as_ref()) {
        FocusChoice::Keep => true,
        FocusChoice::Restore(control) => platform::focus_control(window, &control).is_ok(),
        FocusChoice::None => false,
    }
}

/// Focuses the document or the first non-navigation text field in the window,
/// so a select-all shortcut edits text instead of selecting files or buttons.
pub fn focus_text_target(window: usize) -> Result<bool, String> {
    if window == 0 || !platform::front(window) {
        return Ok(false);
    }
    if platform::editable(window).unwrap_or(false) {
        return Ok(true);
    }
    let screen = read(window)?;
    let entries = describe::indexed(&screen.controls);
    let browser =
        crate::insert::app_of_window(window).is_some_and(|app| crate::desktop::browser_app(&app));
    let target = entries.iter().find(|(_, control)| {
        control.enabled
            && !control.offscreen
            && ((control.kind == "document" && !page_document(control, &screen.title, browser))
                || (editable_control(control) && !is_navigation_field(control)))
    });
    let Some((id, _)) = target else {
        return Ok(false);
    };
    click(window, &format!("#{id}"))?;
    std::thread::sleep(std::time::Duration::from_millis(40));
    Ok(platform::editable(window).unwrap_or(false))
}

pub fn clear_text(window: usize) -> Result<String, String> {
    if window == 0 {
        return Err(NO_WINDOW.to_string());
    }
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let screen = read(window)?;
    let entries = describe::indexed(&screen.controls);
    let browser =
        crate::insert::app_of_window(window).is_some_and(|app| crate::desktop::browser_app(&app));
    let focused = entries
        .iter()
        .find(|(_, control)| {
            control.focused
                && control.enabled
                && !control.offscreen
                && editable_control(control)
                && !page_document(control, &screen.title, browser)
        })
        .map(|(id, control)| {
            (
                *id,
                control.focused,
                control.kind.clone(),
                control.name.clone(),
            )
        });
    let target = focused.or_else(|| {
        if browser {
            return None;
        }
        entries
            .iter()
            .find(|(_, control)| {
                control.enabled
                    && !control.offscreen
                    && editable_control(control)
                    && !page_document(control, &screen.title, browser)
            })
            .map(|(id, control)| {
                (
                    *id,
                    control.focused,
                    control.kind.clone(),
                    control.name.clone(),
                )
            })
    });
    let label = match target {
        Some((id, focused, kind, name)) => {
            if !focused {
                click(window, &format!("#{id}"))?;
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            format!(" in {kind} \"{}\"", clip(&name, 32))
        }
        None if browser => return Err("Click the text field you want to clear first.".to_string()),
        None => String::new(),
    };
    press_key(window, "ctrl+a")?;
    press_key(window, "backspace")?;
    Ok(format!("Cleared the text{label}."))
}

pub(super) fn page_document(control: &Control, title: &str, browser: bool) -> bool {
    if control.kind != "document" {
        return false;
    }
    let value = control.value.trim();
    if looks_like_url(value) || value.contains("://") {
        return true;
    }
    browser && control.name.chars().count() >= 3 && fold(title).contains(&fold(&control.name))
}

pub fn focus_editable(window: usize) -> Result<Option<String>, String> {
    if window == 0 {
        return Err(NO_WINDOW.to_string());
    }
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let screen = read(window)?;
    let entries = describe::indexed(&screen.controls);
    let browser =
        crate::insert::app_of_window(window).is_some_and(|app| crate::desktop::browser_app(&app));
    if entries.iter().any(|(_, control)| {
        control.focused
            && control.enabled
            && !control.offscreen
            && editable_control(control)
            && !page_document(control, &screen.title, browser)
    }) {
        return Ok(None);
    }
    let mut best: Option<(u8, usize, String, String)> = None;
    for (id, control) in &entries {
        if !control.enabled || control.offscreen || !editable_control(control) {
            continue;
        }
        if page_document(control, &screen.title, browser) {
            continue;
        }
        let priority = u8::from(is_navigation_field(control));
        let better = match &best {
            None => true,
            Some((rank, known, ..)) => priority < *rank || (priority == *rank && *id < *known),
        };
        if better {
            best = Some((priority, *id, control.kind.clone(), control.name.clone()));
        }
    }
    let Some((_, id, kind, name)) = best else {
        return Ok(None);
    };
    click(window, &format!("#{id}"))?;
    std::thread::sleep(std::time::Duration::from_millis(40));
    Ok(Some(format!("Focused {kind} \"{}\".", clip(&name, 32))))
}

pub fn editable_focused(window: usize) -> bool {
    if window == 0 || !platform::front(window) {
        return false;
    }
    platform::editable(window).unwrap_or(false)
}

pub fn focused_control(window: usize) -> Option<Control> {
    if window == 0 || !allowed() {
        return None;
    }
    let control = read(window)
        .ok()?
        .controls
        .into_iter()
        .find(|control| control.focused && control.enabled && !control.offscreen)?;
    remember_editable(window, &control);
    Some(control)
}

pub fn focused_password(window: usize) -> bool {
    if window == 0 || !allowed() {
        return false;
    }
    focused_control(window).is_some_and(|control| control.password)
}

pub(super) fn looks_like_url(value: &str) -> bool {
    let value = value.trim();
    value.contains("://")
        || (!value.contains(char::is_whitespace)
            && value.contains('.')
            && value
                .split('.')
                .next()
                .is_some_and(|label| label.len() >= 2))
}

pub fn is_navigation_field(control: &Control) -> bool {
    if !matches!(control.kind.as_str(), "field" | "combo box") {
        return false;
    }
    let name = crate::desktop::normalize(&control.name);
    [
        "endereco", "address", "pesquisa", "search", "barra de", "url",
    ]
    .iter()
    .any(|cue| name.contains(cue))
        || looks_like_url(&control.value)
}
