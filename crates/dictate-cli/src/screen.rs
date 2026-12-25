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

enum PendingAction {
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

fn pending_info(action: &PendingAction) -> (&'static str, String) {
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

fn risky_combo(key: &Key) -> Option<&'static str> {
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

fn point_in(bounds: Rect, x: i32, y: i32) -> bool {
    x >= bounds.x
        && y >= bounds.y
        && x < bounds.x.saturating_add(bounds.width)
        && y < bounds.y.saturating_add(bounds.height)
}

pub fn on_active_monitor(x: i32, y: i32) -> bool {
    platform::on_monitor(x, y)
}

struct Pending {
    window: usize,
    action: PendingAction,
    at: std::time::Instant,
}

static PENDING: std::sync::Mutex<Option<Pending>> = std::sync::Mutex::new(None);
const CONFIRM_FOR: std::time::Duration = std::time::Duration::from_secs(60);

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

mod request;
pub(crate) use request::mentions_action;
pub use request::{clear_requested, click_requested, drag_requested, navigate_requested};

fn editable_control(control: &Control) -> bool {
    matches!(control.kind.as_str(), "document" | "field" | "combo box")
}

static LAST_EDITABLE: std::sync::Mutex<Vec<(usize, Control)>> = std::sync::Mutex::new(Vec::new());

#[derive(Clone, Debug, PartialEq, Eq)]
enum FocusChoice {
    Keep,
    Restore(Control),
    None,
}

fn focus_choice(editable: bool, remembered: Option<&Control>) -> FocusChoice {
    if editable {
        FocusChoice::Keep
    } else if let Some(control) = remembered {
        FocusChoice::Restore(control.clone())
    } else {
        FocusChoice::None
    }
}

fn remember_editable(window: usize, control: &Control) {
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

fn last_editable(window: usize) -> Option<Control> {
    let list = LAST_EDITABLE.lock().ok()?;
    list.iter()
        .rev()
        .find(|(kept, _)| *kept == window)
        .map(|(_, control)| control.clone())
}

const ELEVATION_MESSAGE: &str =
    "Target window is running as Administrator; run Murmur as Administrator or click it manually.";

fn elevation_message(target_elevated: bool, self_elevated: bool) -> Option<&'static str> {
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

fn hung_message(title: &str) -> String {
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

fn highlight_elevated(window: usize) {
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

fn page_document(control: &Control, title: &str, browser: bool) -> bool {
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

fn looks_like_url(value: &str) -> bool {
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

fn expired_confirmation() -> String {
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
        .then(|| crate::insert::app_name_of(process))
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
