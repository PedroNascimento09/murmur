// SPDX-License-Identifier: AGPL-3.0-only
mod mode;
#[cfg(windows)]
mod win;
pub use mode::check_mode;

#[cfg(windows)]
static LAST_TARGET: std::sync::Mutex<Option<usize>> = std::sync::Mutex::new(None);

#[derive(Clone, PartialEq)]
struct Record {
    target: usize,
    text: String,
    previous: Option<String>,
}

static LAST_INSERT: std::sync::Mutex<Option<Record>> = std::sync::Mutex::new(None);

static STACK: std::sync::Mutex<Vec<Record>> = std::sync::Mutex::new(Vec::new());
const KEPT: usize = 8;

fn remember_last(target: usize, text: &str) {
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

fn undo_step(record: &Record) -> (String, Option<String>, Option<Record>) {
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

fn added_text<'a>(previous: &str, text: &'a str) -> Option<&'a str> {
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

fn pop_stack() -> Option<Record> {
    STACK.lock().ok().and_then(|mut stack| stack.pop())
}

fn drop_from_stack(text: &str) {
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

#[cfg(windows)]
fn wait_modifiers_released() -> Result<(), String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(800);
    while !win::modifiers_released() {
        if std::time::Instant::now() >= deadline {
            return Err("let go of the shortcut keys first, so Murmur can finish".to_string());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    Ok(())
}

#[cfg(windows)]
fn ensure_front(window: win::Window) -> Result<(), String> {
    if is_front(window) {
        return Ok(());
    }
    let lost = || "the window you were writing in is not in front any more".to_string();
    for _ in 0..2 {
        focus(window).map_err(|()| lost())?;
        std::thread::sleep(std::time::Duration::from_millis(90));
        if is_front(window) {
            return Ok(());
        }
    }
    Err(lost())
}

#[cfg(windows)]
fn delete_back(target: usize, text: &str) -> Result<(), String> {
    use win::*;
    wait_modifiers_released()?;
    ensure_front(target as Window)?;
    let mut batch: Vec<Input> = Vec::new();
    for _ in 0..text.chars().count() {
        batch.push(Input::backspace(false));
        batch.push(Input::backspace(true));
        if batch.len() >= 256 {
            send(&batch)?;
            batch.clear();
        }
    }
    if !batch.is_empty() {
        send(&batch)?;
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn delete_back(target: usize, text: &str) -> Result<(), String> {
    if x11::active_window()? != target {
        return Err("the window you were writing in is not in front any more".to_string());
    }
    for _ in 0..text.chars().count() {
        x11::key("BackSpace")?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn delete_back(_target: usize, text: &str) -> Result<(), String> {
    let app = mac::frontmost()?;
    let held = CAPTURED_APP
        .lock()
        .map_err(|_| "the program in front could not be read".to_string())?
        .clone();
    if held.as_deref() != Some(app.as_str()) {
        return Err("the program you were writing in is not in front any more".to_string());
    }
    for _ in 0..text.chars().count() {
        mac::run("tell application \"System Events\" to key code 51")?;
    }
    Ok(())
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn delete_back(_target: usize, _text: &str) -> Result<(), String> {
    Err(NO_FIELD.to_string())
}

#[cfg(windows)]
fn live_foreground() -> Result<usize, String> {
    use win::*;
    let window = unsafe { GetForegroundWindow() };
    if window.is_null() {
        return Err("no window has the focus right now".to_string());
    }
    let mut process = 0u32;
    unsafe {
        GetWindowThreadProcessId(window, &mut process);
    }
    if own_process(process) {
        return Err("Murmur itself has the focus, so the text would land in Murmur".to_string());
    }
    Ok(window as usize)
}

#[cfg(windows)]
fn window_class(window: win::Window) -> String {
    use win::*;
    let mut buffer = [0u16; 128];
    let copied = unsafe { GetClassNameW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
    if copied <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..copied as usize])
}

#[cfg(windows)]
fn window_behind_own() -> Option<usize> {
    use win::*;
    let mut window = unsafe { GetForegroundWindow() };
    if window.is_null() {
        return None;
    }
    loop {
        window = unsafe { GetWindow(window, GW_HWNDNEXT) };
        if window.is_null() {
            return None;
        }
        let mut process = 0u32;
        unsafe {
            GetWindowThreadProcessId(window, &mut process);
        }
        if process == 0 || own_process(process) {
            continue;
        }
        if unsafe { IsWindowVisible(window) } == 0 || unsafe { IsIconic(window) } != 0 {
            continue;
        }
        let style = unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32;
        if style & WS_EX_TOOLWINDOW != 0 {
            continue;
        }
        let mut cloaked = 0u32;
        let cloaked_result = unsafe {
            DwmGetWindowAttribute(
                window,
                14,
                (&raw mut cloaked).cast::<std::ffi::c_void>(),
                std::mem::size_of::<u32>() as u32,
            )
        };
        if cloaked_result == 0 && cloaked != 0 {
            continue;
        }
        if unsafe { GetWindowTextLengthW(window) } <= 0 {
            continue;
        }
        let class = window_class(window);
        if matches!(
            class.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            continue;
        }
        return Some(window as usize);
    }
}

#[cfg(windows)]
pub fn capture_target() -> Result<usize, String> {
    use win::*;
    match live_foreground() {
        Ok(window) => {
            if let Ok(mut slot) = LAST_TARGET.lock() {
                *slot = Some(window);
            }
            Ok(window)
        }
        Err(error) => {
            if let Some(window) = window_behind_own() {
                if let Ok(mut slot) = LAST_TARGET.lock() {
                    *slot = Some(window);
                }
                return Ok(window);
            }
            let remembered = LAST_TARGET.lock().ok().and_then(|slot| *slot);
            match remembered {
                Some(window) if unsafe { IsWindow(window as Window) } != 0 => Ok(window),
                _ => Err(error),
            }
        }
    }
}

#[cfg(windows)]
pub fn foreground() -> Result<(usize, String), String> {
    use win::*;
    let window = capture_target()?;
    let mut process = 0u32;
    unsafe {
        GetWindowThreadProcessId(window as Window, &mut process);
    }
    let app = process_name(process).unwrap_or_else(|| "another program".to_string());
    Ok((window, app))
}

#[cfg(target_os = "linux")]
pub fn foreground() -> Result<(usize, String), String> {
    let window = x11::active_window()?;
    Ok((window, x11::window_name(window)))
}

#[cfg(target_os = "macos")]
pub fn foreground() -> Result<(usize, String), String> {
    let app = mac::frontmost()?;
    if let Ok(mut slot) = CAPTURED_APP.lock() {
        *slot = Some(app.clone());
    }
    Ok((0, app))
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn foreground() -> Result<(usize, String), String> {
    Err(NO_FIELD.to_string())
}

#[cfg(windows)]
fn is_front(window: win::Window) -> bool {
    use win::*;
    unsafe { GetForegroundWindow() == window }
}

pub fn focus_window(window: usize) -> Result<(), String> {
    if window == 0 {
        return Err("There is no window to switch to.".to_string());
    }
    #[cfg(windows)]
    {
        focus(window as win::Window).map_err(|()| {
            "Windows did not let Murmur switch to that window. Click it yourself, then try again."
                .to_string()
        })
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        Err("Switching windows is Windows only for now.".to_string())
    }
}

const CURSOR_DELIBERATE_MS: u32 = 350;
const CURSOR_NORMAL_MS: u32 = 190;
const CURSOR_FAST_MS: u32 = 80;
const DRAG_DELIBERATE_MS: u32 = 220;
const DRAG_NORMAL_MS: u32 = 140;
const DRAG_FAST_MS: u32 = 60;

fn cursor_ms() -> (u32, u32, bool) {
    let speed = crate::config::load().cursor_speed;
    if speed.eq_ignore_ascii_case("fast") {
        (CURSOR_FAST_MS, 30, true)
    } else if speed.eq_ignore_ascii_case("deliberate") {
        (CURSOR_DELIBERATE_MS, 110, false)
    } else {
        (CURSOR_NORMAL_MS, 70, false)
    }
}

fn drag_ms() -> (u32, bool) {
    let speed = crate::config::load().cursor_speed;
    if speed.eq_ignore_ascii_case("fast") {
        (DRAG_FAST_MS, true)
    } else if speed.eq_ignore_ascii_case("deliberate") {
        (DRAG_DELIBERATE_MS, false)
    } else {
        (DRAG_NORMAL_MS, false)
    }
}

fn cursor_eased(step: u32, steps: u32) -> f64 {
    let t = f64::from(step) / f64::from(steps);
    1.0 - (1.0 - t).powi(3)
}

#[cfg(windows)]
fn send_mouse(input: win::Input) -> Result<(), String> {
    let sent = unsafe { win::SendInput(1, &input, std::mem::size_of::<win::Input>() as i32) };
    if sent == 1 {
        Ok(())
    } else {
        Err("the pointer could not be moved there".to_string())
    }
}

#[cfg(windows)]
fn check_glide(window: win::Window, last: (i32, i32)) -> Result<(), String> {
    use win::*;
    if unsafe { GetForegroundWindow() } != window {
        return Err("the window you were writing in is not in front any more".to_string());
    }
    let mut here = Point {
        x: last.0,
        y: last.1,
    };
    if unsafe { GetCursorPos(&mut here) } != 0
        && ((here.x - last.0).abs() > 2 || (here.y - last.1).abs() > 2)
    {
        return Err("You moved the pointer, so Murmur stopped before clicking.".to_string());
    }
    Ok(())
}

#[cfg(windows)]
fn glide_cursor(window: win::Window, x: i32, y: i32) -> Result<(), String> {
    use win::*;
    let mut start = Point { x, y };
    if unsafe { GetCursorPos(&mut start) } == 0 {
        start.x = x;
        start.y = y;
    }
    let (total, settle, _) = cursor_ms();
    let settle = settle as u64;
    let (left, top, width, height) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    let dx = f64::from(x - start.x);
    let dy = f64::from(y - start.y);
    let mut last = (start.x, start.y);
    if dx * dx + dy * dy >= 4.0 {
        let steps = (total / 16).max(2);
        let began = std::time::Instant::now();
        for step in 1..=steps {
            let due = std::time::Duration::from_millis(
                u64::from(total) * u64::from(step) / u64::from(steps),
            );
            if let Some(wait) = due.checked_sub(began.elapsed()) {
                std::thread::sleep(wait);
            }
            check_glide(window, last)?;
            let eased = cursor_eased(step, steps);
            let nx = start.x + (dx * eased).round() as i32;
            let ny = start.y + (dy * eased).round() as i32;
            send_mouse(Input::mouse_move(nx, ny, left, top, width, height))?;
            crate::pointer::move_to(nx, ny);
            last = (nx, ny);
        }
    } else {
        check_glide(window, last)?;
        send_mouse(Input::mouse_move(x, y, left, top, width, height))?;
        crate::pointer::move_to(x, y);
    }
    std::thread::sleep(std::time::Duration::from_millis(settle));
    Ok(())
}

#[cfg(windows)]
fn guard_click_point(window: win::Window, x: i32, y: i32) -> Result<(), String> {
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONULL};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let mut rect = RECT::default();
    unsafe { GetWindowRect(HWND(window), &mut rect) }.map_err(|_| {
        "The window position could not be read, so Murmur did not click.".to_string()
    })?;
    if x < rect.left || y < rect.top || x >= rect.right || y >= rect.bottom {
        return Err(
            "The click point is outside the visible window, so Murmur did not click.".to_string(),
        );
    }
    let monitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) };
    if monitor.0.is_null() {
        return Err(
            "The click point is outside the active monitors, so Murmur did not click.".to_string(),
        );
    }
    check_covered(window, x, y)
}

fn occlusion_verdict(
    target: usize,
    target_process: u32,
    hit_root: usize,
    hit_process: u32,
    hit_title: &str,
    hit_is_own: bool,
) -> Result<(), String> {
    if hit_root == 0
        || hit_root == target
        || (target_process != 0 && hit_process == target_process)
        || hit_is_own
    {
        return Ok(());
    }
    let label = if hit_title.trim().is_empty() {
        "another window".to_string()
    } else {
        format!("\"{}\"", hit_title.trim())
    };
    Err(format!(
        "The click point is covered by {label}, so Murmur did not click."
    ))
}

#[cfg(windows)]
fn check_covered(window: win::Window, x: i32, y: i32) -> Result<(), String> {
    use win::*;
    let hit = unsafe { WindowFromPoint(Point { x, y }) };
    if hit.is_null() {
        return Ok(());
    }
    let root = {
        let ancestor = unsafe { GetAncestor(hit, 2) };
        if ancestor.is_null() {
            hit
        } else {
            ancestor
        }
    };
    let mut target_process = 0u32;
    unsafe {
        GetWindowThreadProcessId(window, &mut target_process);
    }
    let mut hit_process = 0u32;
    unsafe {
        GetWindowThreadProcessId(root, &mut hit_process);
    }
    let mut buffer = [0u16; 160];
    let copied = unsafe { GetWindowTextW(root, buffer.as_mut_ptr(), buffer.len() as i32) };
    let title = if copied > 0 {
        String::from_utf16_lossy(&buffer[..copied as usize])
    } else {
        String::new()
    };
    occlusion_verdict(
        window as usize,
        target_process,
        root as usize,
        hit_process,
        &title,
        own_process(hit_process),
    )
}

#[cfg(not(windows))]
fn check_covered(_window: usize, _x: i32, _y: i32) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
pub fn click_point(target: usize, x: i32, y: i32, right: bool, count: u8) -> Result<(), String> {
    use win::*;
    let window = target as Window;
    if unsafe { GetForegroundWindow() } != window {
        return Err("the window you were writing in is not in front any more".to_string());
    }
    if let Some(message) =
        crate::screen::hung_block(target).or_else(|| crate::screen::elevation_block(target))
    {
        return Err(message);
    }
    guard_click_point(window, x, y)?;
    glide_cursor(window, x, y)?;
    for index in 0..count.clamp(1, 2) {
        if unsafe { GetForegroundWindow() } != window {
            return Err("the window you were writing in is not in front any more".to_string());
        }
        if index > 0 {
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        crate::pointer::down(true);
        let clicked = send(&[Input::mouse_down(right), Input::mouse_up(right)]);
        crate::pointer::down(false);
        clicked?;
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn click_point(
    _target: usize,
    _x: i32,
    _y: i32,
    _right: bool,
    _count: u8,
) -> Result<(), String> {
    Err("Clicking a screen point is Windows only for now.".to_string())
}

#[cfg(windows)]
pub fn drag_pointer(target: usize, x1: i32, y1: i32, x2: i32, y2: i32) -> Result<(), String> {
    use win::*;
    let window = target as Window;
    let gone = || unsafe { GetForegroundWindow() != window };
    if gone() {
        return Err("the window you were writing in is not in front any more".to_string());
    }
    guard_click_point(window, x1, y1)?;
    guard_click_point(window, x2, y2)?;
    glide_cursor(window, x1, y1)?;
    if gone() {
        return Err("the window you were writing in is not in front any more".to_string());
    }
    crate::pointer::down(true);
    let pressed = send(&[Input::mouse_down(false)]);
    if let Err(error) = pressed {
        crate::pointer::down(false);
        return Err(error);
    }
    let (total, fast) = drag_ms();
    let steps = (total / 14).max(2);
    let (left, top, width, height) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    let began = std::time::Instant::now();
    let mut last = (x1, y1);
    let mut failure = None;
    for step in 1..=steps {
        let due =
            std::time::Duration::from_millis(u64::from(total) * u64::from(step) / u64::from(steps));
        if let Some(wait) = due.checked_sub(began.elapsed()) {
            std::thread::sleep(wait);
        }
        if let Err(error) = check_glide(window, last) {
            failure = Some(error);
            break;
        }
        let x = x1 + (x2 - x1) * step as i32 / steps as i32;
        let y = y1 + (y2 - y1) * step as i32 / steps as i32;
        if let Err(error) = send_mouse(Input::mouse_move(x, y, left, top, width, height)) {
            failure = Some(error);
            break;
        }
        crate::pointer::move_to(x, y);
        last = (x, y);
    }
    if failure.is_none() && gone() {
        failure = Some("the window you were writing in is not in front any more".to_string());
    }
    if failure.is_none() {
        std::thread::sleep(std::time::Duration::from_millis(if fast { 40 } else { 80 }));
    }
    let released = send(&[Input::mouse_up(false)]);
    crate::pointer::down(false);
    if let Some(error) = failure {
        return Err(error);
    }
    released
}

#[cfg(not(windows))]
pub fn drag_pointer(_target: usize, _x1: i32, _y1: i32, _x2: i32, _y2: i32) -> Result<(), String> {
    Err("Dragging on screen is Windows only for now.".to_string())
}

pub fn app_name_of(process: u32) -> Option<String> {
    #[cfg(windows)]
    {
        win::process_name(process)
    }
    #[cfg(not(windows))]
    {
        let _ = process;
        None
    }
}

pub(crate) fn own_process(process: u32) -> bool {
    if process == 0 {
        return false;
    }
    #[cfg(windows)]
    {
        if process == unsafe { win::GetCurrentProcessId() } {
            return true;
        }
        win::process_name(process).is_some_and(|name| own_name(&name))
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn own_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "dictate" | "dictate-app" | "dictate-engine" | "murmur"
    )
}

#[cfg(windows)]
pub(crate) fn same_process(first: usize, second: usize) -> bool {
    use win::*;
    if first == 0 || second == 0 {
        return false;
    }
    let mut a = 0u32;
    let mut b = 0u32;
    unsafe {
        GetWindowThreadProcessId(first as Window, &mut a);
        GetWindowThreadProcessId(second as Window, &mut b);
    }
    a != 0 && a == b
}

#[cfg(not(windows))]
pub(crate) fn same_process(_first: usize, _second: usize) -> bool {
    false
}

pub fn app_of_window(window: usize) -> Option<String> {
    #[cfg(windows)]
    {
        use win::*;
        let mut process = 0u32;
        unsafe {
            GetWindowThreadProcessId(window as Window, &mut process);
        }
        app_name_of(process)
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        None
    }
}

#[cfg(windows)]
fn focus(window: win::Window) -> Result<(), ()> {
    use win::*;
    if unsafe { IsIconic(window) } != 0 {
        unsafe {
            ShowWindow(window, SW_RESTORE);
        }
    }
    for _ in 0..3 {
        if unsafe { GetForegroundWindow() } == window {
            return Ok(());
        }
        unsafe {
            let in_front = GetForegroundWindow();
            let mine = GetCurrentThreadId();
            let theirs = GetWindowThreadProcessId(in_front, std::ptr::null_mut());
            let attached = theirs != 0 && mine != theirs && AttachThreadInput(mine, theirs, 1) != 0;
            BringWindowToTop(window);
            SetForegroundWindow(window);
            if attached {
                AttachThreadInput(mine, theirs, 0);
            }
        }
        if unsafe { GetForegroundWindow() } == window {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    if unsafe { GetForegroundWindow() } == window {
        return Ok(());
    }
    Err(())
}

#[cfg(windows)]
fn type_raw(target: usize, text: &str) -> Result<(), String> {
    use win::*;
    let window = target as Window;
    wait_modifiers_released()?;
    ensure_front(window)?;
    if let Some(message) =
        crate::screen::hung_block(target).or_else(|| crate::screen::elevation_block(target))
    {
        return Err(message);
    }
    let _ = crate::screen::refocus_editable(target);
    let mut batch: Vec<Input> = Vec::new();
    for character in text.chars() {
        if character == '\n' {
            batch.push(Input::enter(false));
            batch.push(Input::enter(true));
        } else {
            let mut units = [0u16; 2];
            for unit in character.encode_utf16(&mut units) {
                batch.push(Input::unicode(*unit, false));
                batch.push(Input::unicode(*unit, true));
            }
        }
        if batch.len() >= 256 {
            send(&batch)?;
            batch.clear();
        }
    }
    if !batch.is_empty() {
        send(&batch)?;
    }
    Ok(())
}

fn prefers_clipboard(text: &str) -> bool {
    text.contains("\n\n")
        || text.contains('\u{FE0F}')
        || text.chars().any(|character| (character as u32) > 0xFFFF)
}

#[cfg(windows)]
fn paste_quick(target: usize, text: &str) -> Result<(), String> {
    use win::*;
    let window = target as Window;
    wait_modifiers_released()?;
    ensure_front(window)?;
    if let Some(message) =
        crate::screen::hung_block(target).or_else(|| crate::screen::elevation_block(target))
    {
        return Err(message);
    }
    let _ = crate::screen::refocus_editable(target);
    crate::clipboard::copy_for(text, std::time::Duration::from_millis(80))?;
    send(&[Input::control(false), Input::key(VK_V, false)])?;
    std::thread::sleep(std::time::Duration::from_millis(100));
    send(&[Input::key(VK_V, true), Input::control(true)])
}

#[cfg(windows)]
pub fn type_text(target: usize, text: &str) -> Result<(), String> {
    if prefers_clipboard(text) {
        paste_quick(target, text)?;
        remember_last(target, text);
        return Ok(());
    }
    if type_raw(target, text).is_ok() {
        remember_last(target, text);
        return Ok(());
    }
    paste_quick(target, text)?;
    remember_last(target, text);
    Ok(())
}

#[cfg(windows)]
pub fn type_chunk(target: usize, text: &str) -> Result<(), String> {
    type_raw(target, text).or_else(|_| paste_quick(target, text))
}

#[cfg(not(windows))]
pub fn type_chunk(_target: usize, _text: &str) -> Result<(), String> {
    Err("streaming into a field is Windows only for now".to_string())
}

#[cfg(windows)]
pub fn scroll_wheel(
    target: usize,
    x: i32,
    y: i32,
    horizontal: bool,
    delta: i32,
) -> Result<(), String> {
    use win::*;
    let window = target as Window;
    if unsafe { GetForegroundWindow() } != window {
        return Err("the window you were scrolling is not in front any more".to_string());
    }
    if unsafe { SetCursorPos(x, y) } == 0 {
        return Err("the pointer could not be moved to scroll the window".to_string());
    }
    let input = Input::wheel(delta, horizontal);
    let sent = unsafe { SendInput(1, &input, std::mem::size_of::<Input>() as i32) };
    if sent == 1 {
        Ok(())
    } else {
        Err("the window did not scroll".to_string())
    }
}

#[cfg(not(windows))]
pub fn scroll_wheel(
    _target: usize,
    _x: i32,
    _y: i32,
    _horizontal: bool,
    _delta: i32,
) -> Result<(), String> {
    Err("Scrolling with the wheel is Windows only for now.".to_string())
}

/// Records a reply that was typed in chunks as one undo step.
pub fn record_stream(target: usize, text: &str) {
    if !text.is_empty() {
        remember_last(target, text);
    }
}

#[cfg(windows)]
pub fn press_enter(target: usize) -> Result<(), String> {
    use win::*;
    let window = target as Window;
    wait_modifiers_released()?;
    ensure_front(window)?;
    send(&[Input::enter(false), Input::enter(true)])
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyModifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

#[cfg(windows)]
pub fn press_key(target: usize, vk: u16, mods: KeyModifiers) -> Result<(), String> {
    use win::*;
    let window = target as Window;
    wait_modifiers_released()?;
    ensure_front(window)?;
    let mut batch: Vec<Input> = Vec::new();
    if mods.ctrl {
        batch.push(Input::control(false));
    }
    if mods.alt {
        batch.push(Input::alt(false));
    }
    if mods.shift {
        batch.push(Input::shift(false));
    }
    if mods.win {
        batch.push(Input::win(false));
    }
    batch.push(Input::key(vk, false));
    batch.push(Input::key(vk, true));
    if mods.win {
        batch.push(Input::win(true));
    }
    if mods.shift {
        batch.push(Input::shift(true));
    }
    if mods.alt {
        batch.push(Input::alt(true));
    }
    if mods.ctrl {
        batch.push(Input::control(true));
    }
    send(&batch)
}

#[cfg(windows)]
pub fn undo_text(target: usize) -> Result<(), String> {
    use win::*;
    let window = target as Window;
    wait_modifiers_released()?;
    ensure_front(window)?;
    const VK_Z: u16 = 0x5A;
    send(&[Input::control(false), Input::key(VK_Z, false)])?;
    // Some apps read the modifier state when they handle Z, so Control stays down briefly.
    std::thread::sleep(std::time::Duration::from_millis(100));
    send(&[Input::key(VK_Z, true), Input::control(true)])
}

#[cfg(not(windows))]
pub fn undo_text(_target: usize) -> Result<(), String> {
    Err("Undoing text is Windows only for now".to_string())
}

#[cfg(not(windows))]
pub fn press_key(_target: usize, _vk: u16, _mods: KeyModifiers) -> Result<(), String> {
    Err("Pressing a key is Windows only for now.".to_string())
}

#[cfg(not(windows))]
pub(crate) fn pointer_on_front() {}

#[cfg(windows)]
pub(crate) fn pointer_on_front() {
    #[repr(C)]
    struct NativeRect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    extern "system" {
        fn GetWindowRect(window: *mut core::ffi::c_void, rect: *mut NativeRect) -> i32;
    }
    let window = unsafe { win::GetForegroundWindow() };
    if window.is_null() {
        return;
    }
    let mut rect = NativeRect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetWindowRect(window, &mut rect) } == 0 {
        return;
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width > 40 && height > 40 {
        crate::pointer::show_at(rect.left + width / 2, rect.top + height * 2 / 3);
    }
}

/// Opens Windows Search, types the app name and presses Enter. Used for apps
/// that have no Start menu shortcut Murmur can resolve directly.
#[cfg(windows)]
pub fn search_launch(query: &str) -> Result<(), String> {
    use win::*;
    wait_modifiers_released()?;
    const VK_LWIN: u16 = 0x5B;
    let before = unsafe { GetForegroundWindow() };
    send(&[Input::key(VK_LWIN, false), Input::key(VK_LWIN, true)])?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(900);
    let mut opened = false;
    while std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(30));
        let front = unsafe { GetForegroundWindow() };
        if !front.is_null() && front != before {
            opened = true;
            break;
        }
    }
    if !opened {
        return Err("Windows Search did not open, so nothing was typed.".to_string());
    }
    std::thread::sleep(std::time::Duration::from_millis(100));
    pointer_on_front();
    let mut batch: Vec<Input> = Vec::new();
    for character in query.chars() {
        let mut units = [0u16; 2];
        for unit in character.encode_utf16(&mut units) {
            batch.push(Input::unicode(*unit, false));
            batch.push(Input::unicode(*unit, true));
        }
    }
    if !batch.is_empty() {
        send(&batch)?;
    }
    std::thread::sleep(std::time::Duration::from_millis(240));
    send(&[Input::enter(false), Input::enter(true)])?;
    std::thread::sleep(std::time::Duration::from_millis(120));
    let shown = crate::pointer::snapshot();
    if shown["visible"].as_bool() == Some(true) {
        let x = shown["x"].as_i64().unwrap_or(0) as i32;
        let y = shown["y"].as_i64().unwrap_or(0) as i32;
        crate::pointer::show_at(x, y);
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn search_launch(_query: &str) -> Result<(), String> {
    Err("Opening from Windows Search is Windows only for now.".to_string())
}

#[cfg(windows)]
pub fn paste(target: usize, text: &str) -> Result<(), String> {
    use win::*;
    let window = target as Window;
    wait_modifiers_released()?;
    ensure_front(window)?;
    let paste = crate::clipboard::start_paste(text)?;
    paste.sent();
    if let Err(error) = send(&[Input::control(false), Input::key(VK_V, false)]) {
        paste.failed();
        return Err(error);
    }
    // Some apps read the modifier state when they handle V, so Control stays down briefly.
    std::thread::sleep(std::time::Duration::from_millis(100));
    send(&[Input::key(VK_V, true), Input::control(true)])?;
    remember_last(target, text);
    Ok(())
}

#[cfg(windows)]
fn send(batch: &[win::Input]) -> Result<(), String> {
    let sent = unsafe {
        win::SendInput(
            batch.len() as u32,
            batch.as_ptr(),
            std::mem::size_of::<win::Input>() as i32,
        )
    };
    if sent as usize == batch.len() {
        Ok(())
    } else {
        Err("the system refused part of the text".to_string())
    }
}

#[cfg(target_os = "linux")]
mod x11;

#[cfg(target_os = "macos")]
mod mac;

#[cfg(any(target_os = "macos", test))]
fn applescript_for(text: &str) -> String {
    let mut body = String::new();
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            body.push_str("key code 36\n");
        }
        body.push_str("keystroke \"");
        for character in line.chars() {
            if character == '\\' || character == '"' {
                body.push('\\');
            }
            body.push(character);
        }
        body.push_str("\"\n");
    }
    format!(
        "tell application \"System Events\"\n{}\nend tell",
        body.trim_end()
    )
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
const NO_FIELD: &str =
    "this platform has no way to type into another window yet; the text goes to the clipboard";

#[cfg(target_os = "macos")]
static CAPTURED_APP: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

#[cfg(target_os = "linux")]
pub fn type_text(target: usize, text: &str) -> Result<(), String> {
    if x11::active_window()? != target {
        return Err("the window you were writing in is not in front any more".to_string());
    }
    x11::write(text)?;
    remember_last(target, text);
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn paste(target: usize, text: &str) -> Result<(), String> {
    if x11::active_window()? != target {
        return Err("the window you were writing in is not in front any more".to_string());
    }
    crate::clipboard::copy_for(text, std::time::Duration::from_secs(8))?;
    x11::key("ctrl+v")?;
    remember_last(target, text);
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn press_enter(target: usize) -> Result<(), String> {
    if x11::active_window()? != target {
        return Err("the window you were writing in is not in front any more".to_string());
    }
    x11::key("Return")
}

#[cfg(target_os = "macos")]
pub fn type_text(target: usize, text: &str) -> Result<(), String> {
    let app = mac::frontmost()?;
    let held = CAPTURED_APP
        .lock()
        .map_err(|_| "the program in front could not be read".to_string())?
        .clone();
    if held.as_deref() != Some(app.as_str()) {
        return Err("the program you were writing in is not in front any more".to_string());
    }
    mac::run(&applescript_for(text))?;
    remember_last(target, text);
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn paste(target: usize, text: &str) -> Result<(), String> {
    let app = mac::frontmost()?;
    let held = CAPTURED_APP
        .lock()
        .map_err(|_| "the program in front could not be read".to_string())?
        .clone();
    if held.as_deref() != Some(app.as_str()) {
        return Err("the program you were writing in is not in front any more".to_string());
    }
    crate::clipboard::copy_for(text, std::time::Duration::from_secs(8))?;
    mac::run("tell application \"System Events\" to keystroke \"v\" using command down")?;
    remember_last(target, text);
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn press_enter(_target: usize) -> Result<(), String> {
    mac::run("tell application \"System Events\" to key code 36").map(|_| ())
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn type_text(_target: usize, _text: &str) -> Result<(), String> {
    Err(NO_FIELD.to_string())
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn press_enter(_target: usize) -> Result<(), String> {
    Err(NO_FIELD.to_string())
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn paste(_target: usize, _text: &str) -> Result<(), String> {
    Err(NO_FIELD.to_string())
}

#[cfg(windows)]
fn press_copy() -> Result<(), String> {
    use win::*;
    send(&[
        Input::control(false),
        Input::copy(),
        Input::copy_release(),
        Input::control(true),
    ])
}

#[cfg(target_os = "linux")]
fn press_copy() -> Result<(), String> {
    x11::key("ctrl+c")
}

#[cfg(target_os = "macos")]
fn press_copy() -> Result<(), String> {
    mac::run("tell application \"System Events\" to keystroke \"c\" using command down").map(|_| ())
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn press_copy() -> Result<(), String> {
    Err(NO_FIELD.to_string())
}

#[cfg(windows)]
fn terminal_window(window: usize) -> bool {
    use win::*;
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(window as Window, &mut pid);
    }
    app_name_of(pid).is_some_and(|name| {
        [
            "windowsterminal",
            "cmd",
            "powershell",
            "pwsh",
            "conhost",
            "mintty",
            "wt",
            "alacritty",
            "wezterm",
            "putty",
            "kitty",
        ]
        .contains(&name.to_ascii_lowercase().as_str())
    })
}

pub fn copy_selection(window: usize) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    let _ = window;
    #[cfg(windows)]
    {
        use win::*;
        if unsafe { GetForegroundWindow() } as usize != window {
            return Err("the window you selected in is not in front any more".to_string());
        }
        if terminal_window(window) {
            return Err(
                "Murmur cannot copy a selection from a terminal. Copy the words yourself."
                    .to_string(),
            );
        }
    }
    #[cfg(target_os = "linux")]
    if x11::active_window()? != window {
        return Err("the window you selected in is not in front any more".to_string());
    }
    #[cfg(target_os = "macos")]
    {
        let app = mac::frontmost()?;
        let held = CAPTURED_APP
            .lock()
            .map_err(|_| "the program in front could not be read".to_string())?
            .clone();
        if held.as_deref() != Some(app.as_str()) {
            return Err("the program you selected in is not in front any more".to_string());
        }
    }
    let saved = crate::clipboard::save()?;
    let previous = saved.text().map(str::to_string);
    press_copy()?;
    let mut selected = String::new();
    for _ in 0..10 {
        std::thread::sleep(std::time::Duration::from_millis(40));
        let current = crate::clipboard::current()?.unwrap_or_default();
        if !current.trim().is_empty() && Some(current.as_str()) != previous.as_deref() {
            selected = current;
            break;
        }
    }
    let restored = crate::clipboard::restore(&saved);
    if selected.trim().is_empty() {
        return Err(
            "no text is selected; select the words first, then ask to change them".to_string(),
        );
    }
    if let Err(error) = restored {
        return Err(format!(
            "The text was copied but the clipboard could not be restored: {error}"
        ));
    }
    Ok(selected)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
pub trait Field: Send + Sync {
    fn write(&self, window: usize, text: &str) -> Result<(), String>;
}

#[cfg(test)]
struct Native;

#[cfg(test)]
impl Field for Native {
    fn write(&self, window: usize, text: &str) -> Result<(), String> {
        type_text(window, text)
            .map_err(|error| format!("{error}. Copy the text and paste it yourself."))
    }
}

#[cfg(test)]
pub fn replace_span(
    field: &dyn Field,
    window: usize,
    raw: &str,
    cleaned: &str,
) -> Result<(), String> {
    if !raw.is_empty() {
        return Err("Murmur cannot verify the previous text or cursor position, so it did not change the field.".to_string());
    }
    if !cleaned.is_empty() {
        field.write(window, cleaned)?;
    }
    Ok(())
}

#[cfg(test)]
mod clipboard_tests {
    use super::prefers_clipboard;

    #[test]
    fn complex_text_uses_the_clipboard_and_short_text_stays_direct() {
        assert!(prefers_clipboard("first\n\nsecond"));
        assert!(prefers_clipboard("hello \u{1F600}"));
        assert!(!prefers_clipboard(
            "short single line with accents: \u{e3}\u{e7}\u{e9}"
        ));
        assert!(!prefers_clipboard("one\ntwo"));
    }
}

#[cfg(test)]
mod sink_tests;
