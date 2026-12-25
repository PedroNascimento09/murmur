// SPDX-License-Identifier: AGPL-3.0-only

const MAX_CONTROLS: usize = 60;
const MAX_NAME: usize = 80;
const MAX_VALUE: usize = 160;
const MAX_TEXT: usize = 4000;
const MAX_LINES: usize = 20;
const MAX_DEPTH: usize = 8;
const MAX_NODES: usize = 600;
const MAX_SCROLL: u32 = 10;
pub(crate) const SCROLL_DEFAULT: u32 = 3;
const ANSWER_FOR: std::time::Duration = std::time::Duration::from_millis(1500);
const CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(4);

struct CacheEntry {
    window: usize,
    front: Option<usize>,
    input: u64,
    version: u64,
    at: std::time::Instant,
    screen: Screen,
}

static CACHE: std::sync::Mutex<Option<CacheEntry>> = std::sync::Mutex::new(None);
static PREFETCHED: std::sync::Mutex<Option<(std::time::Instant, usize, u64)>> =
    std::sync::Mutex::new(None);
static PREFETCHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const PREFETCH_TTL: std::time::Duration = std::time::Duration::from_secs(2);
static CACHE_VERSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static ACTIONS: std::sync::Mutex<Option<(Option<std::time::SystemTime>, bool)>> =
    std::sync::Mutex::new(None);

/// Drops the cached UIA snapshot. Called after Murmur actions; human input and
/// foreground switches are detected on every read through their OS counters.
pub fn invalidate() {
    CACHE_VERSION.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    if let Ok(mut slot) = CACHE.lock() {
        *slot = None;
    }
}

#[cfg(windows)]
fn foreground_handle() -> Option<usize> {
    extern "system" {
        fn GetForegroundWindow() -> *mut core::ffi::c_void;
    }
    let handle = unsafe { GetForegroundWindow() };
    (!handle.is_null()).then_some(handle as usize)
}

#[cfg(not(windows))]
fn foreground_handle() -> Option<usize> {
    None
}

#[cfg(windows)]
fn input_tick() -> u64 {
    #[repr(C)]
    struct LastInputInfo {
        size: u32,
        time: u32,
    }
    extern "system" {
        fn GetLastInputInfo(info: *mut LastInputInfo) -> i32;
    }
    let mut info = LastInputInfo {
        size: std::mem::size_of::<LastInputInfo>() as u32,
        time: 0,
    };
    if unsafe { GetLastInputInfo(&mut info) } != 0 {
        u64::from(info.time)
    } else {
        0
    }
}

#[cfg(not(windows))]
fn input_tick() -> u64 {
    0
}

pub(crate) fn last_input_tick() -> u64 {
    input_tick()
}

/// Screen position of the pointer, in the same pixels as click_at.
#[cfg(windows)]
pub fn cursor_position() -> Option<(i32, i32)> {
    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetCursorPos(point: *mut Point) -> i32;
    }
    let mut point = Point { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut point) } != 0).then_some((point.x, point.y))
}

#[cfg(not(windows))]
pub fn cursor_position() -> Option<(i32, i32)> {
    None
}

#[cfg(windows)]
pub(crate) fn input_idle_ms() -> u64 {
    #[repr(C)]
    struct LastInputInfo {
        size: u32,
        time: u32,
    }
    extern "system" {
        fn GetLastInputInfo(info: *mut LastInputInfo) -> i32;
        fn GetTickCount() -> u32;
    }
    let mut info = LastInputInfo {
        size: std::mem::size_of::<LastInputInfo>() as u32,
        time: 0,
    };
    if unsafe { GetLastInputInfo(&mut info) } != 0 {
        u64::from(unsafe { GetTickCount() }.wrapping_sub(info.time))
    } else {
        0
    }
}

#[cfg(not(windows))]
pub(crate) fn input_idle_ms() -> u64 {
    u64::MAX
}

pub(crate) fn foreground() -> Option<usize> {
    foreground_handle()
}

/// True when the window belongs to Murmur itself, so watching or targeting it
/// never pauses a task or types into the companion card.
#[cfg(windows)]
pub(crate) fn own_window(window: usize) -> bool {
    extern "system" {
        fn GetWindowThreadProcessId(window: *mut core::ffi::c_void, process: *mut u32) -> u32;
    }
    if window == 0 {
        return false;
    }
    let mut process = 0u32;
    unsafe {
        GetWindowThreadProcessId(window as *mut core::ffi::c_void, &raw mut process);
    }
    crate::insert::own_process(process)
}

#[cfg(not(windows))]
pub(crate) fn own_window(_window: usize) -> bool {
    false
}

#[cfg(windows)]
pub(crate) fn window_open(window: usize) -> bool {
    extern "system" {
        fn IsWindow(window: *mut core::ffi::c_void) -> i32;
    }
    window != 0 && unsafe { IsWindow(window as *mut core::ffi::c_void) } != 0
}

#[cfg(not(windows))]
pub(crate) fn window_open(_window: usize) -> bool {
    false
}

pub(crate) const NO_WINDOW: &str =
    "Murmur has no window to act in. Start the dictation in the app you want it to use.";
const NOT_FRONT: &str = "The window you were writing in is not in front any more.";
pub(crate) const OFF: &str =
    "Screen actions are off. Turn on \"Let Murmur act in the app window\" on the Murmur page.";
pub(crate) const PRIVATE_APP: &str =
    "Murmur does not look at password manager or excluded app windows. Continue in the app window you want it to use.";
const PRIVATE_APPS: &[&str] = &[
    "keepass",
    "keepass64",
    "keepassxc",
    "keeweb",
    "1password",
    "1password7",
    "bitwarden",
    "dashlane",
    "enpass",
    "lastpass",
    "nordpass",
    "protonpass",
    "keeper",
    "roboform",
    "stickypassword",
    "consent",
    "logonui",
    "credentialuibroker",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Control {
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    pub offscreen: bool,
    pub focused: bool,
    pub password: bool,
    pub value: String,
}

pub(crate) const PASSWORD_MASK: &str = "[password]";

fn mask_value(is_password: bool, raw: &str) -> String {
    if is_password {
        PASSWORD_MASK.to_string()
    } else {
        raw.to_string()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scroll {
    pub horizontal: f64,
    pub vertical: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub title: String,
    pub controls: Vec<Control>,
    pub scroll: Option<Scroll>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiState {
    pub title: String,
    pub controls: usize,
    pub focused: String,
    pub value: String,
}

pub fn ui_state(window: usize) -> Option<UiState> {
    let screen = read(window).ok()?;
    let focused = screen
        .controls
        .iter()
        .find(|control| control.focused)
        .map(|control| format!("{}:{}", control.name, control.kind))
        .unwrap_or_default();
    let value = screen
        .controls
        .iter()
        .find(|control| control.focused)
        .map(|control| control.value.clone())
        .unwrap_or_default();
    Some(UiState {
        title: screen.title,
        controls: screen.controls.len(),
        focused,
        value,
    })
}

pub fn allowed() -> bool {
    actions_enabled()
}

fn actions_enabled() -> bool {
    if let Ok(value) = std::env::var("DICTATE_WRITER_ACTIONS") {
        return parse_allowed(&value);
    }
    let modified = std::fs::metadata(crate::config::path())
        .and_then(|meta| meta.modified())
        .ok();
    if let Ok(slot) = ACTIONS.lock() {
        if let Some((stamp, value)) = slot.as_ref() {
            if *stamp == modified {
                return *value;
            }
        }
    }
    let value = crate::config::load().writer_actions;
    if let Ok(mut slot) = ACTIONS.lock() {
        *slot = Some((modified, value));
    }
    value
}

fn parse_allowed(value: &str) -> bool {
    !matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "off" | "0" | "false" | "no"
    )
}

pub fn read(window: usize) -> Result<Screen, String> {
    if window == 0 {
        return Err(NO_WINDOW.to_string());
    }
    if private_window(window) {
        return Err(PRIVATE_APP.to_string());
    }
    if let Some(message) = hung_block(window) {
        return Err(message);
    }
    let version = CACHE_VERSION.load(std::sync::atomic::Ordering::SeqCst);
    let front = foreground_handle();
    let input = input_tick();
    let enabled = actions_enabled();
    if let Ok(slot) = CACHE.lock() {
        if let Some(entry) = slot.as_ref() {
            if entry.window == window
                && entry.front == front
                && entry.input == input
                && entry.version == version
                && entry.at.elapsed() < CACHE_TTL
                && enabled
            {
                return Ok(entry.screen.clone());
            }
        }
    }
    if !enabled {
        let started = std::time::Instant::now();
        let result = answer(move || platform::read(window));
        crate::perf::record("uia_ms", started.elapsed().as_millis() as u64);
        return result;
    }
    let started = std::time::Instant::now();
    let screen = answer(move || platform::read(window))?;
    crate::perf::record("uia_ms", started.elapsed().as_millis() as u64);
    if let Ok(mut slot) = CACHE.lock() {
        if CACHE_VERSION.load(std::sync::atomic::Ordering::SeqCst) == version {
            *slot = Some(CacheEntry {
                window,
                front,
                input,
                version,
                at: std::time::Instant::now(),
                screen: screen.clone(),
            });
        }
    }
    if let Some(control) = screen.controls.iter().find(|control| {
        control.focused && control.enabled && !control.offscreen && editable_control(control)
    }) {
        remember_editable(window, control);
    }
    Ok(screen)
}

fn prefetch_due(
    last: Option<&(std::time::Instant, usize, u64)>,
    window: usize,
    tick: u64,
    now: std::time::Instant,
) -> bool {
    match last {
        Some((at, kept, kept_tick)) => {
            *kept != window
                || *kept_tick != tick
                || now.saturating_duration_since(*at) >= PREFETCH_TTL
        }
        None => true,
    }
}

/// Reads the window controls ahead of the request, while the person is still
/// speaking or typing the order, so the snapshot is warm when it arrives.
pub fn prefetch(window: usize) {
    use std::sync::atomic::Ordering;
    if window == 0 || !allowed() || own_window(window) {
        return;
    }
    let tick = input_tick();
    let now = std::time::Instant::now();
    if let Ok(mut slot) = PREFETCHED.lock() {
        if !prefetch_due(slot.as_ref(), window, tick, now) {
            return;
        }
        *slot = Some((now, window, tick));
    }
    if PREFETCHING.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("murmur-screen-warm".to_string())
        .spawn(move || {
            let _ = read(window);
            PREFETCHING.store(false, Ordering::Release);
        });
    if spawned.is_err() {
        PREFETCHING.store(false, Ordering::Release);
    }
}

/// Resolves a control reference (`#2` or a name) to the real control name.
pub fn resolved_name(window: usize, reference: &str) -> Result<String, String> {
    let wanted = checked_name(reference)?;
    if parse_id(&wanted).is_none() {
        return Ok(wanted);
    }
    Ok(control_of(window, &wanted)?.name.clone())
}

/// Returns the control behind a `#2` reference or a name.
pub fn control_of(window: usize, reference: &str) -> Result<Control, String> {
    let wanted = checked_name(reference)?;
    let screen = read(window)?;
    match pick(&screen.controls, &wanted) {
        Ok(control) => Ok(control.clone()),
        Err(error) if parse_id(&wanted).is_some() => Err(error),
        Err(error) if error.starts_with("More than one") => Err(error),
        Err(_) => Ok(Control {
            name: wanted,
            kind: String::new(),
            enabled: true,
            offscreen: false,
            focused: false,
            password: false,
            value: String::new(),
        }),
    }
}

pub fn obstacles(window: usize) -> Vec<Rect> {
    if window == 0 || !allowed() {
        return Vec::new();
    }
    answer(move || platform::obstacles(window)).unwrap_or_default()
}

pub fn click(window: usize, name: &str) -> Result<String, String> {
    click_with(window, name, crate::config::load().silent_actions)
}

fn control_label(control: &Control) -> String {
    let kind = if control.kind.trim().is_empty() {
        "control".to_string()
    } else {
        control.kind.trim().to_string()
    };
    let mut chars = kind.chars();
    match chars.next() {
        Some(first) => format!(
            "{}{} \"{}\"",
            first.to_uppercase(),
            chars.as_str(),
            control.name
        ),
        None => format!("Control \"{}\"", control.name),
    }
}

fn guard_control(control: &Control) -> Result<(), String> {
    let label = control_label(control);
    if !control.enabled {
        return Err(format!("{label} is currently disabled."));
    }
    if control.offscreen {
        return Err(format!("{label} is not visible on screen."));
    }
    Ok(())
}

fn check_focused_field(window: usize) -> Result<(), String> {
    let Ok(screen) = read(window) else {
        return Ok(());
    };
    if let Some(control) = screen.controls.iter().find(|control| control.focused) {
        guard_control(control)?;
    }
    Ok(())
}

pub fn click_with(window: usize, reference: &str, silent: bool) -> Result<String, String> {
    if let Some(message) = hung_block(window).or_else(|| elevation_block(window)) {
        return Err(message);
    }
    let wanted = checked_name(reference)?;
    if parse_id(&wanted).is_none() {
        if is_destructive(&wanted) {
            return Err(format!(
                "Murmur will not click \"{wanted}\" on its own. Click it only after the person confirms; nothing is done before that."
            ));
        }
        if !silent && (window == 0 || !platform::front(window)) {
            return Err(NOT_FRONT.to_string());
        }
    }
    let control = control_of(window, &wanted)?;
    if !control.enabled {
        return Err(format!(
            "{} is currently disabled.",
            control_label(&control)
        ));
    }
    if is_destructive(&control.name) {
        return Err(format!(
            "Murmur will not click \"{}\" on its own. Click it only after the person confirms; nothing is done before that.",
            control.name
        ));
    }
    if silent {
        let background = control.clone();
        if let Ok(done) = answer(move || platform::click_pattern(window, &background)) {
            invalidate();
            return Ok(done);
        }
    }
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let result = answer(move || platform::click(window, &control));
    invalidate();
    result
}

pub fn rect(window: usize, reference: &str) -> Result<Rect, String> {
    let control = control_of(window, reference)?;
    answer(move || platform::rect(window, &control))
}

pub fn navigation_target(window: usize, name: &str) -> bool {
    let Ok(screen) = read(window) else {
        return false;
    };
    let Ok(control) = pick(&screen.controls, name) else {
        return false;
    };
    let kind = control.kind.trim().to_ascii_lowercase();
    if matches!(
        kind.as_str(),
        "link" | "menu item" | "tab" | "list item" | "tree item"
    ) {
        return true;
    }
    if kind != "button" {
        return false;
    }
    let label = fold(&control.name);
    [
        "open",
        "menu",
        "more",
        "next",
        "back",
        "go",
        "show",
        "view",
        "select",
        "abrir",
        "mais",
        "seguinte",
        "voltar",
        "selecionar",
        "mostrar",
    ]
    .iter()
    .any(|word| label.contains(word))
}

pub fn background_request(request: &str) -> bool {
    mentions_action(
        request,
        &[
            "background",
            "segundo plano",
            "sem mexer no rato",
            "sem mover o rato",
            "sem roubar o foco",
            "silently",
            "silent",
            "silencioso",
            "without moving the pointer",
            "without focus",
            "without taking focus",
        ],
    )
}

fn checked_name(name: &str) -> Result<String, String> {
    let wanted = clean(name);
    if wanted.is_empty() {
        return Err("click_control needs the name of a control.".to_string());
    }
    if wanted.chars().count() > MAX_NAME {
        return Err(format!(
            "The control name is longer than {MAX_NAME} characters; shorten it."
        ));
    }
    Ok(wanted)
}

mod confirm;
pub use confirm::*;

mod request;
pub(crate) use request::mentions_action;
pub use request::{clear_requested, click_requested, drag_requested, navigate_requested};

mod focus;
pub use focus::*;

pub fn click_now(window: usize, x: i32, y: i32, right: bool, count: u8) -> Result<String, String> {
    if let Some(message) = hung_block(window).or_else(|| elevation_block(window)) {
        return Err(message);
    }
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
    let target = format!("{x}, {y}");
    let result = answer(move || platform::click_at(window, x, y, right, count));
    invalidate();
    match &result {
        Ok(done) => crate::activity::record("click_at", &target, done, true),
        Err(error) => crate::activity::record("click_at", &target, error, false),
    }
    result
}

pub fn drag_now(window: usize, x1: i32, y1: i32, x2: i32, y2: i32) -> Result<String, String> {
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
    let target = format!("{x1}, {y1} to {x2}, {y2}");
    let result = answer(move || platform::drag(window, x1, y1, x2, y2));
    invalidate();
    match &result {
        Ok(done) => crate::activity::record("drag", &target, done, true),
        Err(error) => crate::activity::record("drag", &target, error, false),
    }
    result
}

pub fn summary(window: usize) -> Option<String> {
    if window == 0 || !allowed() {
        return None;
    }
    read(window).ok().map(|screen| {
        let mut text = brief(&screen);
        if let Some(bounds) = window_bounds(window) {
            text.push_str(&format!(
                "\nWindow area: x={} y={} width={} height={}",
                bounds.x, bounds.y, bounds.width, bounds.height
            ));
        }
        text
    })
}

/// Reads the window once for both the accessibility brief and the semantic line.
pub fn snapshot(window: usize) -> (String, String) {
    if window == 0 || !allowed() {
        return (String::new(), String::new());
    }
    let process = window_process(window).unwrap_or_default();
    let Ok(screen) = read(window) else {
        return (String::new(), String::new());
    };
    let mut text = brief(&screen);
    if let Some(bounds) = window_bounds(window) {
        text.push_str(&format!(
            "\nWindow area: x={} y={} width={} height={}",
            bounds.x, bounds.y, bounds.width, bounds.height
        ));
    }
    (text, semantic_from_process(&screen, &process))
}

/// The outer rectangle of the window on screen, used to keep OCR clicks and
/// relative recipe coordinates inside the right app.
pub fn window_bounds(window: usize) -> Option<Rect> {
    if window == 0 {
        return None;
    }
    answer(move || platform::bounds(window)).ok()
}

/// True when a large window exposes fewer than three usable controls in its
/// accessibility tree, the usual shape of Electron and canvas apps. Those
/// windows get the OCR fallback before any click by control name.
pub fn sparse(window: usize) -> bool {
    if window == 0 || !allowed() {
        return false;
    }
    let Some(bounds) = window_bounds(window) else {
        return false;
    };
    read(window)
        .map(|screen| sparse_screen(&screen, bounds))
        .unwrap_or(false)
}

fn sparse_screen(screen: &Screen, bounds: Rect) -> bool {
    let area = i64::from(bounds.width.max(0)) * i64::from(bounds.height.max(0));
    if area < 640 * 480 {
        return false;
    }
    let interactive = screen
        .controls
        .iter()
        .filter(|control| control.enabled && !control.offscreen && interactive_kind(&control.kind))
        .count();
    interactive < 3
}

fn interactive_kind(kind: &str) -> bool {
    matches!(
        kind,
        "button"
            | "link"
            | "field"
            | "combo box"
            | "check box"
            | "radio button"
            | "list item"
            | "menu item"
            | "tab"
            | "tree item"
    )
}

#[cfg(windows)]
fn window_process(window: usize) -> Option<String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    let mut process = 0u32;
    unsafe {
        GetWindowThreadProcessId(HWND(window as *mut core::ffi::c_void), Some(&mut process));
    }
    (process != 0)
        .then_some(crate::insert::app_name_of(process))
        .flatten()
}

#[cfg(not(windows))]
fn window_process(_window: usize) -> Option<String> {
    None
}

fn private_name(process: &str) -> bool {
    let key = process
        .trim()
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let key = key.strip_suffix(".exe").unwrap_or(&key);
    PRIVATE_APPS.contains(&key)
}

fn private_process(process: &str) -> bool {
    private_name(process) || crate::config::load().is_excluded(process)
}

/// True for password manager and Windows security windows, which Murmur never
/// captures or reads.
pub(crate) fn private_window(window: usize) -> bool {
    window != 0 && window_process(window).is_some_and(|process| private_process(&process))
}

fn rects_overlap(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    let (ax, ay, aw, ah) = a;
    let (bx, by, bw, bh) = b;
    aw > 0
        && ah > 0
        && bw > 0
        && bh > 0
        && ax < bx + bw
        && ax + aw > bx
        && ay < by + bh
        && ay + ah > by
}

/// True when a visible password manager or Windows security window overlaps the
/// screen area `(x, y, width, height)`, so capture must pause.
#[cfg(windows)]
pub(crate) fn private_window_on(x: i32, y: i32, width: i32, height: i32) -> bool {
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    };

    struct Search {
        area: (i32, i32, i32, i32),
        found: bool,
        excluded: dictate_core::settings::Config,
    }

    unsafe extern "system" fn visit(window: HWND, param: LPARAM) -> windows::core::BOOL {
        let search = unsafe { &mut *(param.0 as *mut Search) };
        if unsafe { IsWindowVisible(window) }.as_bool() && !unsafe { IsIconic(window) }.as_bool() {
            let mut rect = RECT::default();
            if unsafe { GetWindowRect(window, &mut rect) }.is_ok() {
                let bounds = (
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                );
                if rects_overlap(search.area, bounds) {
                    let mut process = 0u32;
                    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
                    if let Some(name) = crate::insert::app_name_of(process) {
                        if private_name(&name) || search.excluded.is_excluded(&name) {
                            search.found = true;
                            return windows::core::BOOL(0);
                        }
                    }
                }
            }
        }
        windows::core::BOOL(1)
    }

    let mut search = Search {
        area: (x, y, width, height),
        found: false,
        excluded: crate::config::load(),
    };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM((&raw mut search) as isize));
    }
    search.found
}

#[cfg(not(windows))]
pub(crate) fn private_window_on(_x: i32, _y: i32, _width: i32, _height: i32) -> bool {
    false
}

/// Screen rectangles of password fields in `window`, so captures can black
/// them out before OCR or a vision model sees them.
pub(crate) fn password_rects(window: usize) -> Vec<Rect> {
    if window == 0 {
        return Vec::new();
    }
    platform::password_rects(window)
}

/// True when a password manager or Windows security window is visible on the
/// display of `window`, so nothing from that display may be captured.
pub(crate) fn private_window_near(window: usize) -> bool {
    crate::eyes::capture::monitor_rect(window)
        .is_some_and(|(x, y, width, height)| private_window_on(x, y, width, height))
}

mod semantic;
use semantic::*;

pub fn locate(window: usize, name: &str) -> Result<(Rect, String), String> {
    let wanted = checked_name(name)?;
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let screen = answer(move || platform::read(window))?;
    let control = pick(&screen.controls, &wanted)?.clone();
    let name = control.name.clone();
    let rect = answer(move || platform::rect(window, &control))?;
    Ok((rect, name))
}

pub fn decline() -> String {
    let taken = PENDING.lock().ok().and_then(|mut slot| slot.take());
    if let Some(pending) = taken {
        let (action, target) = pending_info(&pending.action);
        crate::activity::record(action, &target, "Declined.", false);
    }
    "Nothing was pressed.".to_string()
}

mod keys;
pub(crate) use keys::click_blocked;
#[cfg(test)]
pub(crate) use keys::covering_blocker;
pub use keys::{key_of, way_of, Key, Rect, Way};

pub fn press_key(window: usize, keys: &str) -> Result<String, String> {
    let key = key_of(keys)?;
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    crate::insert::press_key(window, key.vk, key.mods)?;
    invalidate();
    Ok(format!("Pressed {}.", key.label))
}

pub(crate) fn browser_key(key: &crate::reflex::Key) -> bool {
    use crate::reflex::Key;
    matches!(
        key,
        Key::NextTab | Key::PrevTab | Key::ZoomIn | Key::ZoomOut | Key::NewTab
    )
}

pub fn reflex_key(window: usize, key: crate::reflex::Key) -> Result<String, String> {
    use crate::reflex::Key;
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    if browser_key(&key) {
        let browser = crate::insert::app_of_window(window)
            .is_some_and(|app| crate::desktop::browser_app(&app));
        if !browser {
            return Err("That key only works in a browser window.".to_string());
        }
    }
    let label = match key {
        Key::Left => {
            crate::insert::press_key(window, 0x25, crate::insert::KeyModifiers::default())?;
            "Left"
        }
        Key::Right => {
            crate::insert::press_key(window, 0x27, crate::insert::KeyModifiers::default())?;
            "Right"
        }
        Key::Up => {
            crate::insert::press_key(window, 0x26, crate::insert::KeyModifiers::default())?;
            "Up"
        }
        Key::Down => {
            crate::insert::press_key(window, 0x28, crate::insert::KeyModifiers::default())?;
            "Down"
        }
        Key::PageUp => {
            crate::insert::press_key(window, 0x21, crate::insert::KeyModifiers::default())?;
            "Page Up"
        }
        Key::PageDown => {
            crate::insert::press_key(window, 0x22, crate::insert::KeyModifiers::default())?;
            "Page Down"
        }
        Key::Backspace => {
            crate::insert::press_key(window, 0x08, crate::insert::KeyModifiers::default())?;
            "Backspace"
        }
        Key::Delete => {
            crate::insert::press_key(window, 0x2E, crate::insert::KeyModifiers::default())?;
            "Delete"
        }
        Key::Enter => {
            crate::insert::press_enter(window)?;
            "Enter"
        }
        Key::Escape => {
            crate::insert::press_key(window, 0x1B, crate::insert::KeyModifiers::default())?;
            "Escape"
        }
        Key::Tab => return press_key(window, "tab"),
        Key::Space => return press_key(window, "space"),
        Key::Home => return press_key(window, "home"),
        Key::End => return press_key(window, "end"),
        Key::NextTab => return press_key(window, "ctrl+tab"),
        Key::PrevTab => return press_key(window, "ctrl+shift+tab"),
        Key::ZoomIn => return press_key(window, "ctrl+equals"),
        Key::ZoomOut => return press_key(window, "ctrl+minus"),
        Key::NewTab => return press_key(window, "ctrl+t"),
    };
    invalidate();
    Ok(format!("Pressed {label}."))
}

#[cfg(test)]
pub fn scroll(window: usize, direction: &str, amount: u32) -> Result<String, String> {
    scroll_cooperative(window, direction, amount, &|| true)
}

fn scroll_steps(amount: u32) -> (bool, u32) {
    if amount >= 5 {
        (true, 1)
    } else {
        (false, amount)
    }
}

fn wheel_delta(way: Way, large: bool) -> (bool, i32) {
    let delta = if large { 480 } else { 120 };
    match way {
        Way::Up => (false, delta),
        Way::Down => (false, -delta),
        Way::Left => (true, -delta),
        Way::Right => (true, delta),
    }
}

pub fn scroll_cooperative(
    window: usize,
    direction: &str,
    amount: u32,
    keep_going: &dyn Fn() -> bool,
) -> Result<String, String> {
    let way = way_of(direction)?;
    let amount = amount.clamp(1, MAX_SCROLL);
    if !keep_going() {
        return Err("Stopped scrolling.".to_string());
    }
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let (large, times) = scroll_steps(amount);
    for _ in 0..times {
        if !keep_going() {
            return Err("Stopped scrolling.".to_string());
        }
        if !platform::front(window) {
            return Err(NOT_FRONT.to_string());
        }
        answer(move || platform::scroll(window, way, large))?;
    }
    if !keep_going() {
        return Err("Stopped scrolling.".to_string());
    }
    invalidate();
    Ok(format!("Scrolled {}.", way.label()))
}

pub fn scroll_wheel_cooperative(
    window: usize,
    direction: &str,
    amount: u32,
    keep_going: &dyn Fn() -> bool,
) -> Result<String, String> {
    let way = way_of(direction)?;
    let amount = amount.clamp(1, MAX_SCROLL);
    if !keep_going() {
        return Err("Stopped scrolling.".to_string());
    }
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let bounds = answer(move || platform::bounds(window))?;
    let x = bounds.x + bounds.width / 2;
    let y = bounds.y + bounds.height / 2;
    if !platform::on_monitor(x, y) {
        return Err("The window is not on an active monitor.".to_string());
    }
    let (large, times) = scroll_steps(amount);
    let (horizontal, delta) = wheel_delta(way, large);
    for _ in 0..times {
        if !keep_going() {
            return Err("Stopped scrolling.".to_string());
        }
        if !platform::front(window) {
            return Err(NOT_FRONT.to_string());
        }
        crate::insert::scroll_wheel(window, x, y, horizontal, delta)?;
    }
    if !keep_going() {
        return Err("Stopped scrolling.".to_string());
    }
    invalidate();
    Ok(format!("Scrolled {}.", way.label()))
}

pub fn type_text(window: usize, text: &str) -> Result<String, String> {
    type_text_with(window, text, crate::config::load().silent_actions)
}

pub fn type_text_with(window: usize, text: &str, silent: bool) -> Result<String, String> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    if text.trim().is_empty() {
        return Err("type_text needs the text to type.".to_string());
    }
    if text.chars().count() > MAX_TEXT {
        return Err(format!(
            "The text is longer than {MAX_TEXT} characters; shorten it."
        ));
    }
    if text.lines().count() > MAX_LINES {
        return Err(format!(
            "Murmur types up to {MAX_LINES} lines at a time; shorten the text."
        ));
    }
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    check_focused_field(window)?;
    if crate::secure::focused_is_password() {
        return Err(
            "The field in front is a password field. Murmur will not type in it.".to_string(),
        );
    }
    if silent {
        let typed_text = text.clone();
        if let Ok(done) = answer(move || platform::type_pattern(window, &typed_text)) {
            invalidate();
            return Ok(done);
        }
    }
    match platform::editable(window) {
        Ok(true) => {}
        Ok(false) => {
            return Err("The focus is not in a text field. Click the field first.".to_string())
        }
        Err(error) => return Err(error),
    }
    crate::insert::type_text(window, &text)
        .map_err(|error| format!("The text could not be placed for typing: {error}"))?;
    std::thread::sleep(std::time::Duration::from_millis(35));
    invalidate();
    Ok(typed(platform::focused_value(window).as_deref()))
}

mod describe;
use describe::{answer, clean, clip, fold, parse_id, pick, typed};
pub use describe::{brief, describe, is_destructive};
#[cfg(windows)]
#[path = "screen/platform_win.rs"]
mod platform;
#[cfg(not(windows))]
#[path = "screen/platform_stub.rs"]
mod platform;

#[cfg(test)]
mod tests;
