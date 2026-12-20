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

pub(crate) fn foreground() -> Option<usize> {
    foreground_handle()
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
    "Dictate has no window to act in. Start the dictation in the app you want it to use.";
const NOT_FRONT: &str = "The window you were writing in is not in front any more.";
pub(crate) const OFF: &str =
    "Screen actions are off. Turn on \"Let Murmur act in the app window\" on the Murmur page.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Control {
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    pub offscreen: bool,
    pub focused: bool,
    pub value: String,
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
        return answer(move || platform::read(window));
    }
    let screen = answer(move || platform::read(window))?;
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
    Ok(screen)
}

/// Resolves a control reference (`#2` or a name) to the real control name.
pub fn resolved_name(window: usize, reference: &str) -> Result<String, String> {
    let wanted = checked_name(reference)?;
    if parse_id(&wanted).is_none() {
        return Ok(wanted);
    }
    let screen = read(window)?;
    let control = pick(&screen.controls, &wanted)?;
    Ok(control.name.clone())
}

pub fn obstacles(window: usize) -> Vec<Rect> {
    if window == 0 || !allowed() {
        return Vec::new();
    }
    answer(move || platform::obstacles(window)).unwrap_or_default()
}

pub fn click(window: usize, name: &str) -> Result<String, String> {
    let wanted = resolved_name(window, name)?;
    if is_destructive(&wanted) {
        return Err(format!(
            "Dictate will not press \"{wanted}\" on its own. Ask the person to confirm it."
        ));
    }
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let result = answer(move || platform::click(window, &wanted));
    invalidate();
    result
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
    Control(String),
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
}

fn pending_info(action: &PendingAction) -> (&'static str, String) {
    match action {
        PendingAction::Control(control) => ("click_control", control.clone()),
        PendingAction::Point { x, y, .. } => ("click_at", format!("{x}, {y}")),
        PendingAction::Drag { x1, y1, x2, y2 } => ("drag", format!("{x1}, {y1} to {x2}, {y2}")),
    }
}

fn point_in(bounds: Rect, x: i32, y: i32) -> bool {
    x >= bounds.x
        && y >= bounds.y
        && x < bounds.x.saturating_add(bounds.width)
        && y < bounds.y.saturating_add(bounds.height)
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

pub fn ask(window: usize, name: &str) -> Result<String, String> {
    let wanted = checked_name(name)?;
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let screen = answer(move || platform::read(window))?;
    let control = pick(&screen.controls, &wanted)?;
    let control = control.name.clone();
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
    Ok(format!("Press \"{control}\"?"))
}

pub fn ask_point(window: usize, x: i32, y: i32, right: bool, count: u8) -> Result<String, String> {
    if !(1..=2).contains(&count) {
        return Err("The click count must be 1 or 2.".to_string());
    }
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let bounds = answer(move || platform::bounds(window))?;
    if !point_in(bounds, x, y) {
        return Err("The click point is outside the window.".to_string());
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
    if !point_in(bounds, x1, y1) || !point_in(bounds, x2, y2) {
        return Err("The drag points are outside the window.".to_string());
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

fn mentions_action(request: &str, cues: &[&str]) -> bool {
    if crate::desktop::negated(request) {
        return false;
    }
    let text = crate::desktop::normalize(request);
    let padded = format!(" {text} ");
    cues.iter().any(|cue| padded.contains(&format!(" {cue} ")))
}

pub fn click_requested(request: &str) -> bool {
    mentions_action(
        request,
        &[
            "click",
            "clica",
            "clicar",
            "clique",
            "cliques",
            "carrega",
            "carregar",
            "toca",
            "tocar",
            "tap",
            "pressiona",
            "pressionar",
            "premir",
            "prime",
            "double click",
            "duplo clique",
            "right click",
            "botao direito",
        ],
    )
}

pub fn drag_requested(request: &str) -> bool {
    mentions_action(request, &["drag", "arrasta", "arrastar", "puxa", "puxar"])
}

pub fn click_now(window: usize, x: i32, y: i32, right: bool, count: u8) -> Result<String, String> {
    if !(1..=2).contains(&count) {
        return Err("The click count must be 1 or 2.".to_string());
    }
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let bounds = answer(move || platform::bounds(window))?;
    if !point_in(bounds, x, y) {
        return Err("The click point is outside the window.".to_string());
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
    if !point_in(bounds, x1, y1) || !point_in(bounds, x2, y2) {
        return Err("The drag points are outside the window.".to_string());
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

pub fn confirm() -> Result<String, String> {
    let pending = PENDING
        .lock()
        .ok()
        .and_then(|mut slot| slot.take())
        .ok_or_else(|| "There is nothing waiting for a confirmation.".to_string())?;
    if pending.at.elapsed() > CONFIRM_FOR {
        return Err("The confirmation expired. Ask again.".to_string());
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
        return Err("The confirmation expired. Ask again.".to_string());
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
    }
}

pub fn summary(window: usize) -> Option<String> {
    if window == 0 || !allowed() {
        return None;
    }
    read(window).ok().map(|screen| describe(&screen))
}

pub fn locate(window: usize, name: &str) -> Result<(Rect, String), String> {
    let wanted = checked_name(name)?;
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let screen = answer(move || platform::read(window))?;
    let control = pick(&screen.controls, &wanted)?.name.clone();
    let target = control.clone();
    let rect = answer(move || platform::rect(window, &target))?;
    Ok((rect, control))
}

pub fn decline() -> String {
    let taken = PENDING.lock().ok().and_then(|mut slot| slot.take());
    if let Some(pending) = taken {
        let (action, target) = pending_info(&pending.action);
        crate::activity::record(action, &target, "Declined.", false);
    }
    "Nothing was pressed.".to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}

impl Way {
    fn label(self) -> &'static str {
        match self {
            Way::Up => "up",
            Way::Down => "down",
            Way::Left => "left",
            Way::Right => "right",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub label: &'static str,
    pub vk: u16,
    pub shift: bool,
}

const KEYS: &[Key] = &[
    Key {
        label: "Tab",
        vk: 0x09,
        shift: false,
    },
    Key {
        label: "Shift+Tab",
        vk: 0x09,
        shift: true,
    },
    Key {
        label: "Up",
        vk: 0x26,
        shift: false,
    },
    Key {
        label: "Down",
        vk: 0x28,
        shift: false,
    },
    Key {
        label: "Left",
        vk: 0x25,
        shift: false,
    },
    Key {
        label: "Right",
        vk: 0x27,
        shift: false,
    },
    Key {
        label: "Page Up",
        vk: 0x21,
        shift: false,
    },
    Key {
        label: "Page Down",
        vk: 0x22,
        shift: false,
    },
    Key {
        label: "Home",
        vk: 0x24,
        shift: false,
    },
    Key {
        label: "End",
        vk: 0x23,
        shift: false,
    },
    Key {
        label: "Backspace",
        vk: 0x08,
        shift: false,
    },
];

const KEY_LIST: &str =
    "Tab, Shift+Tab, the arrow keys, Page Up, Page Down, Home, End and Backspace";

pub fn key_of(keys: &str) -> Result<Key, String> {
    let folded: String = keys
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase()
        .replace("arrow", "");
    if folded.is_empty() {
        return Err(format!(
            "press_key needs a key. Dictate presses {KEY_LIST}."
        ));
    }
    KEYS.iter()
        .copied()
        .find(|key| {
            let label: String = key
                .label
                .chars()
                .filter(|character| !character.is_whitespace())
                .collect::<String>()
                .to_ascii_lowercase();
            label == folded
        })
        .ok_or_else(|| {
            format!("Dictate does not press \"{keys}\". It presses {KEY_LIST}, and never Enter, Delete or a shortcut.")
        })
}

pub fn way_of(direction: &str) -> Result<Way, String> {
    match direction.trim().to_ascii_lowercase().as_str() {
        "up" => Ok(Way::Up),
        "down" => Ok(Way::Down),
        "left" => Ok(Way::Left),
        "right" => Ok(Way::Right),
        other => Err(format!(
            "scroll needs up, down, left or right, and \"{other}\" is none of them."
        )),
    }
}

pub fn press_key(window: usize, keys: &str) -> Result<String, String> {
    let key = key_of(keys)?;
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    crate::insert::press_key(window, key.vk, key.shift)?;
    invalidate();
    Ok(format!("Pressed {}.", key.label))
}

pub fn reflex_key(window: usize, key: crate::reflex::Key) -> Result<String, String> {
    use crate::reflex::Key;
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let label = match key {
        Key::Left => {
            crate::insert::press_key(window, 0x25, false)?;
            "Left"
        }
        Key::Right => {
            crate::insert::press_key(window, 0x27, false)?;
            "Right"
        }
        Key::Up => {
            crate::insert::press_key(window, 0x26, false)?;
            "Up"
        }
        Key::Down => {
            crate::insert::press_key(window, 0x28, false)?;
            "Down"
        }
        Key::PageUp => {
            crate::insert::press_key(window, 0x21, false)?;
            "Page Up"
        }
        Key::PageDown => {
            crate::insert::press_key(window, 0x22, false)?;
            "Page Down"
        }
        Key::Backspace => {
            crate::insert::press_key(window, 0x08, false)?;
            "Backspace"
        }
        Key::Delete => {
            crate::insert::press_key(window, 0x2E, false)?;
            "Delete"
        }
        Key::Enter => {
            crate::insert::press_enter(window)?;
            "Enter"
        }
        Key::Escape => {
            crate::insert::press_key(window, 0x1B, false)?;
            "Escape"
        }
    };
    invalidate();
    Ok(format!("Pressed {label}."))
}

#[cfg(test)]
pub fn scroll(window: usize, direction: &str, amount: u32) -> Result<String, String> {
    scroll_cooperative(window, direction, amount, &|| true)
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
    let (large, times) = if amount >= 5 {
        (true, 1)
    } else {
        (false, amount)
    };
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

pub fn type_text(window: usize, text: &str) -> Result<String, String> {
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
            "Dictate types up to {MAX_LINES} lines at a time; shorten the text."
        ));
    }
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    if crate::secure::focused_is_password() {
        return Err(
            "The field in front is a password field. Dictate will not type in it.".to_string(),
        );
    }
    match platform::editable(window) {
        Ok(true) => {}
        Ok(false) => {
            return Err("The focus is not in a text field. Click the field first.".to_string())
        }
        Err(error) => return Err(error),
    }
    crate::insert::paste(window, &text)
        .map_err(|error| format!("The text could not be placed for typing: {error}"))?;
    std::thread::sleep(std::time::Duration::from_millis(35));
    invalidate();
    Ok(typed(platform::focused_value(window).as_deref()))
}

fn typed(value: Option<&str>) -> String {
    match value {
        Some(value) if !value.is_empty() => format!(
            "Typed the text. The field now reads: \"{}\"",
            clip(value, MAX_VALUE)
        ),
        _ => "Typed the text into the focused field. Dictate could not read it back.".to_string(),
    }
}

fn parse_id(reference: &str) -> Option<usize> {
    let trimmed = reference.trim();
    let digits = trimmed.strip_prefix('#')?;
    if digits.is_empty() || !digits.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    let id = digits.parse::<usize>().ok()?;
    (id > 0).then_some(id)
}

fn short_kind(kind: &str) -> &str {
    match kind {
        "button" => "btn",
        "link" => "lnk",
        "field" => "inp",
        "combo box" => "cmb",
        "check box" => "chk",
        "radio button" => "rad",
        "list item" => "li",
        "menu item" => "mi",
        "tree item" => "ti",
        "text" => "txt",
        "document" => "doc",
        "" => "el",
        other => other,
    }
}

/// Visible, enabled, non-duplicate controls numbered from #1. Both the dense
/// prompt text and `click_control(id=1)` use this same ordering.
fn indexed(controls: &[Control]) -> Vec<(usize, &Control)> {
    let mut out: Vec<(usize, &Control)> = Vec::new();
    let mut seen: Vec<(String, String, String)> = Vec::new();
    for control in controls {
        if out.len() >= MAX_CONTROLS {
            break;
        }
        if !control.enabled || control.offscreen || control.name.trim().is_empty() {
            continue;
        }
        let key = (
            fold(&control.kind),
            fold(&control.name),
            control.value.clone(),
        );
        if seen.iter().any(|known| known == &key) {
            continue;
        }
        seen.push(key);
        out.push((out.len() + 1, control));
    }
    out
}

pub fn describe(screen: &Screen) -> String {
    let title = if screen.title.trim().is_empty() {
        "untitled"
    } else {
        screen.title.trim()
    };
    let mut out = format!("Window: {title}");
    if let Some(focused) = screen.controls.iter().find(|control| control.focused) {
        out.push_str(&format!("\nFocused: {} \"{}\"", focused.kind, focused.name));
        if !focused.value.is_empty() {
            out.push_str(&format!(" value \"{}\"", focused.value));
        }
    }
    if !screen.text.trim().is_empty() {
        out.push_str("\nText:\n");
        out.push_str(screen.text.trim());
    }
    if let Some(scroll) = &screen.scroll {
        let mut parts: Vec<String> = Vec::new();
        if scroll.vertical > 0.5 {
            parts.push(format!("{:.0}% down", scroll.vertical));
        }
        if scroll.horizontal > 0.5 {
            parts.push(format!("{:.0}% right", scroll.horizontal));
        }
        if !parts.is_empty() {
            out.push_str(&format!("\nScroll: {}", parts.join(", ")));
        }
    }
    let entries = indexed(&screen.controls);
    let mut lines: Vec<String> = Vec::new();
    for (id, control) in entries {
        let mut line = format!("#{id} {} \"{}\"", short_kind(&control.kind), control.name);
        if !control.value.is_empty() {
            line.push_str(&format!(" val=\"{}\"", control.value));
        }
        if control.focused {
            line.push_str(" (focused)");
        }
        lines.push(line);
    }
    if !lines.is_empty() {
        out.push_str("\nControls:\n");
        out.push_str(&lines.join("\n"));
    }
    out
}

fn answer<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver
        .recv_timeout(ANSWER_FOR)
        .map_err(|_| "The window did not answer in time.".to_string())?
}

fn clean(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}

fn fold(text: &str) -> String {
    clean(&text.to_lowercase())
}

fn pick<'a>(controls: &'a [Control], name: &str) -> Result<&'a Control, String> {
    if let Some(id) = parse_id(name) {
        if let Some((_, control)) = indexed(controls)
            .into_iter()
            .find(|(index, _)| *index == id)
        {
            return Ok(control);
        }
        return Err(format!(
            "No visible control with id #{id}. Visible controls: {}.",
            visible(controls)
        ));
    }
    let wanted = fold(name);
    let matches: Vec<&Control> = controls
        .iter()
        .filter(|control| control.enabled && !control.offscreen && fold(&control.name) == wanted)
        .collect();
    match matches.len() {
        1 => Ok(matches[0]),
        0 => Err(format!(
            "No control named \"{name}\" is available. Visible controls: {}.",
            visible(controls)
        )),
        _ => {
            let kinds: Vec<String> = matches
                .iter()
                .take(3)
                .map(|control| control.kind.clone())
                .collect();
            Err(format!(
                "More than one control is named \"{name}\" ({}). Say which one.",
                kinds.join(", ")
            ))
        }
    }
}

fn visible(controls: &[Control]) -> String {
    let names: Vec<&str> = controls
        .iter()
        .filter(|control| control.enabled && !control.offscreen && !control.name.is_empty())
        .map(|control| control.name.as_str())
        .take(8)
        .collect();
    if names.is_empty() {
        "none".to_string()
    } else {
        names.join(", ")
    }
}

pub fn is_destructive(name: &str) -> bool {
    let folded = fold(name);
    let tokens: Vec<&str> = folded
        .split(|character: char| !character.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();
    DESTRUCTIVE.iter().any(|cue| {
        if is_unspaced(cue) {
            folded.contains(cue)
        } else {
            tokens.iter().any(|token| token == cue)
        }
    })
}

fn is_unspaced(cue: &str) -> bool {
    cue.chars().any(|character| {
        ('\u{3040}'..='\u{30ff}').contains(&character)
            || ('\u{4e00}'..='\u{9fff}').contains(&character)
            || ('\u{ac00}'..='\u{d7af}').contains(&character)
    })
}

const DESTRUCTIVE: &[&str] = &[
    "send",
    "submit",
    "delete",
    "remove",
    "erase",
    "discard",
    "pay",
    "buy",
    "purchase",
    "order",
    "close",
    "quit",
    "exit",
    "confirm",
    "unsubscribe",
    "archive",
    "block",
    "report",
    "reset",
    "format",
    "shutdown",
    "restart",
    "install",
    "update",
    "upgrade",
    "allow",
    "accept",
    "decline",
    "reject",
    "cancel",
    "publish",
    "post",
    "share",
    "upload",
    "overwrite",
    "replace",
    "clear",
    "trash",
    "drop",
    "deploy",
    "merge",
    "approve",
    "sign",
    "transfer",
    "withdraw",
    "donate",
    "subscribe",
    "follow",
    "like",
    "ok",
    "okay",
    "yes",
    "continue",
    "proceed",
    "done",
    "apply",
    "finish",
    "save",
    "enviar",
    "eliminar",
    "apagar",
    "excluir",
    "remover",
    "pagar",
    "comprar",
    "fechar",
    "sair",
    "confirmar",
    "cancelar",
    "publicar",
    "partilhar",
    "compartilhar",
    "arquivar",
    "bloquear",
    "denunciar",
    "repor",
    "reiniciar",
    "instalar",
    "atualizar",
    "aceitar",
    "recusar",
    "transferir",
    "levantar",
    "doar",
    "subscrever",
    "seguir",
    "gostar",
    "sim",
    "continuar",
    "concluir",
    "terminar",
    "finalizar",
    "aplicar",
    "guardar",
    "salvar",
    "borrar",
    "quitar",
    "cerrar",
    "salir",
    "restablecer",
    "actualizar",
    "rechazar",
    "retirar",
    "suscribir",
    "sí",
    "si",
    "finalizar",
    "aplicar",
    "guardar",
    "envoyer",
    "supprimer",
    "effacer",
    "retirer",
    "payer",
    "acheter",
    "fermer",
    "quitter",
    "confirmer",
    "annuler",
    "publier",
    "partager",
    "archiver",
    "bloquer",
    "signaler",
    "réinitialiser",
    "redémarrer",
    "installer",
    "accepter",
    "refuser",
    "transférer",
    "donner",
    "s'abonner",
    "abonner",
    "actualiser",
    "suivre",
    "oui",
    "continuer",
    "terminer",
    "appliquer",
    "enregistrer",
    "sauvegarder",
    "senden",
    "schicken",
    "löschen",
    "entfernen",
    "bezahlen",
    "kaufen",
    "schließen",
    "beenden",
    "bestätigen",
    "abbrechen",
    "veröffentlichen",
    "ja",
    "weiter",
    "fertig",
    "abschließen",
    "anwenden",
    "speichern",
    "sichern",
    "teilen",
    "archivieren",
    "blockieren",
    "melden",
    "zurücksetzen",
    "installieren",
    "aktualisieren",
    "akzeptieren",
    "ablehnen",
    "überweisen",
    "spenden",
    "abonnieren",
    "folgen",
    "invia",
    "inviare",
    "elimina",
    "cancella",
    "cancellare",
    "rimuovi",
    "rimuovere",
    "paga",
    "pagare",
    "compra",
    "comprare",
    "chiudi",
    "chiudere",
    "esci",
    "uscire",
    "conferma",
    "confermare",
    "annulla",
    "annullare",
    "pubblica",
    "condividi",
    "archivia",
    "blocca",
    "segnala",
    "ripristina",
    "riavvia",
    "installa",
    "aggiorna",
    "accetta",
    "rifiuta",
    "trasferisci",
    "dona",
    "iscriviti",
    "segui",
    "sì",
    "si",
    "continua",
    "fine",
    "finisci",
    "applica",
    "salva",
    "verzenden",
    "versturen",
    "verwijderen",
    "wissen",
    "betalen",
    "kopen",
    "sluiten",
    "afsluiten",
    "bevestigen",
    "annuleren",
    "publiceren",
    "delen",
    "archiveren",
    "blokkeren",
    "melden",
    "resetten",
    "herstarten",
    "installeren",
    "bijwerken",
    "accepteren",
    "weigeren",
    "overmaken",
    "doneren",
    "abonneren",
    "volgen",
    "doorgaan",
    "verder",
    "voltooien",
    "toepassen",
    "opslaan",
    "bewaren",
    "wyślij",
    "usuń",
    "usunąć",
    "skasuj",
    "zapłać",
    "kup",
    "kupić",
    "zamknij",
    "wyjdź",
    "potwierdź",
    "anuluj",
    "opublikuj",
    "udostępnij",
    "archiwizuj",
    "zablokuj",
    "zgłoś",
    "zresetuj",
    "zainstaluj",
    "zaktualizuj",
    "zaakceptuj",
    "odrzuć",
    "przelej",
    "przekaż",
    "subskrybuj",
    "obserwuj",
    "tak",
    "dalej",
    "kontynuuj",
    "zakończ",
    "zastosuj",
    "zapisz",
    "отправить",
    "удалить",
    "стереть",
    "оплатить",
    "купить",
    "закрыть",
    "выйти",
    "подтвердить",
    "отменить",
    "опубликовать",
    "поделиться",
    "архивировать",
    "заблокировать",
    "пожаловаться",
    "сбросить",
    "перезапустить",
    "установить",
    "обновить",
    "принять",
    "отклонить",
    "перевести",
    "пожертвовать",
    "подписаться",
    "да",
    "продолжить",
    "готово",
    "завершить",
    "применить",
    "сохранить",
    "надіслати",
    "видалити",
    "стерти",
    "оплатити",
    "купити",
    "закрити",
    "вийти",
    "підтвердити",
    "скасувати",
    "опублікувати",
    "поділитися",
    "архівувати",
    "заблокувати",
    "поскаржитися",
    "скинути",
    "перезапустити",
    "встановити",
    "оновити",
    "прийняти",
    "відхилити",
    "переказати",
    "пожертвувати",
    "підписатися",
    "так",
    "продовжити",
    "готово",
    "завершити",
    "застосувати",
    "зберегти",
    "gönder",
    "sil",
    "kaldır",
    "öde",
    "satın",
    "kapat",
    "çık",
    "onayla",
    "iptal",
    "yayınla",
    "paylaş",
    "arşivle",
    "engelle",
    "bildir",
    "sıfırla",
    "yükle",
    "güncelle",
    "kabul",
    "reddet",
    "bağışla",
    "abone",
    "takip",
    "evet",
    "devam",
    "tamam",
    "bitir",
    "uygula",
    "kaydet",
    "trimite",
    "șterge",
    "sterge",
    "elimină",
    "elimin",
    "plătește",
    "cumpără",
    "închide",
    "ieși",
    "confirmă",
    "anulează",
    "publică",
    "distribuie",
    "arhivează",
    "blochează",
    "raportează",
    "resetează",
    "repornește",
    "instalează",
    "actualizează",
    "acceptă",
    "refuză",
    "transferă",
    "donează",
    "abonează",
    "da",
    "continuă",
    "termină",
    "finalizează",
    "aplică",
    "salvează",
    "küldés",
    "küld",
    "törlés",
    "töröl",
    "fizet",
    "vásárol",
    "bezár",
    "kilép",
    "megerősít",
    "mégse",
    "közzététel",
    "megosztás",
    "archivál",
    "blokkol",
    "jelentés",
    "visszaállít",
    "újraindít",
    "telepít",
    "frissít",
    "elfogad",
    "elutasít",
    "átutal",
    "adományoz",
    "feliratkozik",
    "követ",
    "igen",
    "folytatás",
    "kész",
    "befejezés",
    "alkalmaz",
    "mentés",
    "kirim",
    "hapus",
    "bayar",
    "beli",
    "tutup",
    "keluar",
    "konfirmasi",
    "batal",
    "publikasikan",
    "bagikan",
    "arsipkan",
    "blokir",
    "laporkan",
    "pasang",
    "perbarui",
    "terima",
    "tolak",
    "donasi",
    "berlangganan",
    "ikuti",
    "ya",
    "lanjut",
    "selesai",
    "terapkan",
    "simpan",
    "إرسال",
    "حذف",
    "دفع",
    "شراء",
    "إغلاق",
    "خروج",
    "تأكيد",
    "إلغاء",
    "نشر",
    "مشاركة",
    "أرشفة",
    "حظر",
    "إبلاغ",
    "تثبيت",
    "تحديث",
    "قبول",
    "رفض",
    "تحويل",
    "تبرع",
    "اشتراك",
    "متابعة",
    "نعم",
    "تم",
    "إنهاء",
    "تطبيق",
    "حفظ",
    "भेजें",
    "भेजना",
    "हटाएं",
    "मिटाएं",
    "भुगतान",
    "खरीदें",
    "बंद",
    "पुष्टि",
    "रद्द",
    "प्रकाशित",
    "साझा",
    "संग्रह",
    "ब्लॉक",
    "रिपोर्ट",
    "रीसेट",
    "इंस्टॉल",
    "अपडेट",
    "स्वीकार",
    "अस्वीकार",
    "स्थानांतर",
    "दान",
    "सदस्यता",
    "फ़ॉलो",
    "हाँ",
    "हां",
    "जारी",
    "पूर्ण",
    "सहेजें",
    "लागू",
    "发送",
    "提交",
    "删除",
    "移除",
    "付款",
    "支付",
    "购买",
    "关闭",
    "退出",
    "确认",
    "取消",
    "发布",
    "分享",
    "归档",
    "屏蔽",
    "举报",
    "重置",
    "重启",
    "安装",
    "更新",
    "接受",
    "拒绝",
    "转账",
    "捐赠",
    "订阅",
    "关注",
    "是",
    "好",
    "确定",
    "继续",
    "完成",
    "保存",
    "应用",
    "送信",
    "削除",
    "支払",
    "購入",
    "閉じる",
    "終了",
    "確認",
    "キャンセル",
    "公開",
    "共有",
    "アーカイブ",
    "ブロック",
    "報告",
    "リセット",
    "再起動",
    "インストール",
    "更新",
    "承認",
    "拒否",
    "振込",
    "寄付",
    "登録",
    "フォロー",
    "はい",
    "続行",
    "完了",
    "保存",
    "適用",
    "보내기",
    "전송",
    "삭제",
    "제거",
    "결제",
    "구매",
    "닫기",
    "종료",
    "확인",
    "취소",
    "게시",
    "공유",
    "보관",
    "차단",
    "신고",
    "재설정",
    "설치",
    "업데이트",
    "수락",
    "거부",
    "이체",
    "기부",
    "구독",
    "팔로우",
    "예",
    "네",
    "계속",
    "완료",
    "저장",
    "적용",
];

#[cfg(windows)]
mod platform {
    use super::*;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
        IUIAutomationScrollPattern, IUIAutomationSelectionItemPattern, IUIAutomationTextPattern,
        IUIAutomationTreeWalker, IUIAutomationValuePattern, ScrollAmount_LargeIncrement,
        ScrollAmount_NoAmount, ScrollAmount_SmallIncrement, UIA_ButtonControlTypeId,
        UIA_CheckBoxControlTypeId, UIA_ComboBoxControlTypeId, UIA_DocumentControlTypeId,
        UIA_EditControlTypeId, UIA_HyperlinkControlTypeId, UIA_InvokePatternId,
        UIA_ListItemControlTypeId, UIA_MenuItemControlTypeId, UIA_RadioButtonControlTypeId,
        UIA_ScrollPatternId, UIA_SelectionItemPatternId, UIA_TabItemControlTypeId,
        UIA_TextControlTypeId, UIA_TextPatternId, UIA_TreeItemControlTypeId, UIA_ValuePatternId,
        UIA_CONTROLTYPE_ID,
    };

    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> *mut core::ffi::c_void;
        fn GetWindowThreadProcessId(window: *mut core::ffi::c_void, process: *mut u32) -> u32;
    }

    pub(super) fn front(window: usize) -> bool {
        unsafe { GetForegroundWindow() == window as *mut core::ffi::c_void }
    }

    pub(super) fn editable(window: usize) -> Result<bool, String> {
        let automation = automation()?;
        let focused = unsafe { automation.GetFocusedElement() }
            .map_err(|error| format!("The focused field could not be read: {error}"))?;
        let mut process = 0u32;
        unsafe {
            GetWindowThreadProcessId(window as *mut core::ffi::c_void, &mut process);
        }
        if process == 0 {
            return Ok(false);
        }
        let owner = unsafe { focused.CurrentProcessId() }.unwrap_or(0) as u32;
        if owner != process || flag(&focused, IUIAutomationElement::CurrentIsPassword) {
            return Ok(false);
        }
        let kind = unsafe { focused.CurrentControlType() }.unwrap_or(UIA_CONTROLTYPE_ID(0));
        if kind == UIA_EditControlTypeId
            || kind == UIA_DocumentControlTypeId
            || kind == UIA_ComboBoxControlTypeId
        {
            return Ok(true);
        }
        if let Ok(value) =
            unsafe { focused.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
        {
            if unsafe { value.CurrentIsReadOnly() }
                .map(|flag| !flag.as_bool())
                .unwrap_or(false)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn automation() -> Result<IUIAutomation, String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                .map_err(|error| format!("The screen could not be read: {error}"))
        }
    }

    fn root(automation: &IUIAutomation, window: usize) -> Result<IUIAutomationElement, String> {
        unsafe { automation.ElementFromHandle(HWND(window as *mut core::ffi::c_void)) }
            .map_err(|error| format!("The window could not be read: {error}"))
    }

    fn walker(automation: &IUIAutomation) -> Result<IUIAutomationTreeWalker, String> {
        unsafe { automation.ControlViewWalker() }
            .map_err(|error| format!("The window could not be walked: {error}"))
    }

    pub(super) fn obstacles(window: usize) -> Result<Vec<Rect>, String> {
        let automation = automation()?;
        let root = root(&automation, window)?;
        let walker = walker(&automation)?;
        let size = unsafe { root.CurrentBoundingRectangle() }
            .ok()
            .and_then(|bounds| {
                let width = i64::from(bounds.right - bounds.left);
                let height = i64::from(bounds.bottom - bounds.top);
                (width > 0 && height > 0).then_some((width, height))
            });
        let mut rects = Vec::new();
        let mut nodes = 0;
        collect_obstacles(&walker, &root, 0, &mut nodes, &mut rects, size);
        Ok(rects)
    }

    const MAX_OBSTACLES: usize = 90;

    fn collect_obstacles(
        walker: &IUIAutomationTreeWalker,
        parent: &IUIAutomationElement,
        depth: usize,
        nodes: &mut usize,
        out: &mut Vec<Rect>,
        root_size: Option<(i64, i64)>,
    ) {
        if depth > MAX_DEPTH || *nodes >= MAX_NODES || out.len() >= MAX_OBSTACLES {
            return;
        }
        let mut child = unsafe { walker.GetFirstChildElement(parent) };
        while let Ok(element) = child {
            *nodes += 1;
            if *nodes >= MAX_NODES || out.len() >= MAX_OBSTACLES {
                return;
            }
            if !flag(&element, IUIAutomationElement::CurrentIsOffscreen)
                && !flag(&element, IUIAutomationElement::CurrentIsPassword)
            {
                if let Ok(bounds) = unsafe { element.CurrentBoundingRectangle() } {
                    let width = bounds.right - bounds.left;
                    let height = bounds.bottom - bounds.top;
                    let area = i64::from(width) * i64::from(height);
                    let huge = root_size.is_some_and(|(root_w, root_h)| {
                        area >= root_w * root_h * 2 / 3 && area > 0
                    });
                    if width >= 8 && height >= 8 && !huge {
                        out.push(Rect {
                            x: bounds.left,
                            y: bounds.top,
                            width,
                            height,
                        });
                    }
                }
            }
            collect_obstacles(walker, &element, depth + 1, nodes, out, root_size);
            child = unsafe { walker.GetNextSiblingElement(&element) };
        }
    }

    pub(super) fn read(window: usize) -> Result<Screen, String> {
        let automation = automation()?;
        let root = root(&automation, window)?;
        let walker = walker(&automation)?;
        let mut controls = Vec::new();
        let mut nodes = 0;
        collect(&walker, &root, 0, &mut nodes, &mut controls);
        let mut text_nodes = 0;
        let text = document_text(&walker, &root, 0, &mut text_nodes).unwrap_or_default();
        Ok(Screen {
            title: clip(&name(&root), MAX_NAME),
            controls,
            scroll: position(&automation, &walker, &root),
            text,
        })
    }

    pub(super) fn click(window: usize, wanted: &str) -> Result<String, String> {
        if !front(window) {
            return Err(NOT_FRONT.to_string());
        }
        let screen = read(window)?;
        let control = pick(&screen.controls, wanted)?;
        let control_name = control.name.clone();
        let control_label = control.name.clone();
        let automation = automation()?;
        let root = root(&automation, window)?;
        let walker = walker(&automation)?;
        let element = find(&walker, &root, &control_name)?;
        if !front(window) {
            return Err(NOT_FRONT.to_string());
        }
        if let Ok(area) = unsafe { element.CurrentBoundingRectangle() } {
            let width = area.right - area.left;
            let height = area.bottom - area.top;
            if width > 0 && height > 0 {
                let x = area.left + width / 2;
                let y = area.top + height / 2;
                if crate::insert::click_point(window, x, y, false, 1).is_ok() {
                    return Ok(format!("Clicked \"{control_label}\"."));
                }
            }
        }
        if !front(window) {
            return Err(NOT_FRONT.to_string());
        }
        press(&element)?;
        Ok(format!("Pressed \"{control_label}\"."))
    }

    pub(super) fn scroll(window: usize, way: Way, large: bool) -> Result<(), String> {
        let automation = automation()?;
        let root = root(&automation, window)?;
        let walker = walker(&automation)?;
        let target = scrollable(&automation, &walker, &root)?;
        let pattern = unsafe {
            target.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId)
        }
        .map_err(|_| "Nothing in this window scrolls.".to_string())?;
        let step = if large {
            ScrollAmount_LargeIncrement
        } else {
            ScrollAmount_SmallIncrement
        };
        let (horizontal, vertical) = match way {
            Way::Up | Way::Down => (ScrollAmount_NoAmount, step),
            Way::Left | Way::Right => (step, ScrollAmount_NoAmount),
        };
        unsafe { pattern.Scroll(horizontal, vertical) }
            .map_err(|error| format!("The window did not scroll: {error}"))
    }

    #[allow(dead_code)]
    pub(super) fn summary(window: usize) -> Result<String, String> {
        let automation = automation()?;
        let root = root(&automation, window)?;
        let title = clip(&clean(&name(&root)), MAX_NAME);
        let mut out = if title.is_empty() {
            "Window: untitled".to_string()
        } else {
            format!("Window: {title}")
        };
        if let Ok(focused) = unsafe { automation.GetFocusedElement() } {
            let mut process = 0u32;
            unsafe {
                GetWindowThreadProcessId(window as *mut core::ffi::c_void, &mut process);
            }
            let owner = unsafe { focused.CurrentProcessId() }.unwrap_or(0) as u32;
            if process != 0
                && owner == process
                && !flag(&focused, IUIAutomationElement::CurrentIsPassword)
            {
                let kind = kind_name(
                    unsafe { focused.CurrentControlType() }.unwrap_or(UIA_CONTROLTYPE_ID(0)),
                );
                let field = clip(&clean(&name(&focused)), MAX_NAME);
                let value = clip(&clean(&value(&focused)), MAX_VALUE);
                if !kind.is_empty() || !field.is_empty() {
                    out.push_str(&format!("\nFocused: {kind} \"{field}\""));
                    if !value.is_empty() {
                        out.push_str(&format!(" value \"{value}\""));
                    }
                }
            }
        }
        Ok(out)
    }

    pub(super) fn rect(window: usize, wanted: &str) -> Result<Rect, String> {
        let automation = automation()?;
        let root = root(&automation, window)?;
        let walker = walker(&automation)?;
        let element = find(&walker, &root, wanted)?;
        let bounds = unsafe { element.CurrentBoundingRectangle() }
            .map_err(|error| format!("The control has no place on screen: {error}"))?;
        let width = bounds.right - bounds.left;
        let height = bounds.bottom - bounds.top;
        if width <= 0 || height <= 0 {
            return Err("The control has no place on screen.".to_string());
        }
        Ok(Rect {
            x: bounds.left,
            y: bounds.top,
            width,
            height,
        })
    }

    pub(super) fn bounds(window: usize) -> Result<Rect, String> {
        use windows::Win32::Foundation::{HWND, RECT};
        use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
        let mut rect = RECT::default();
        unsafe { GetWindowRect(HWND(window as *mut core::ffi::c_void), &mut rect) }
            .map_err(|error| format!("The window size could not be read: {error}"))?;
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width <= 0 || height <= 0 {
            return Err("The window has no place on screen.".to_string());
        }
        Ok(Rect {
            x: rect.left,
            y: rect.top,
            width,
            height,
        })
    }

    pub(super) fn click_at(
        window: usize,
        x: i32,
        y: i32,
        right: bool,
        count: u8,
    ) -> Result<String, String> {
        crate::insert::click_point(window, x, y, right, count)?;
        let verb = match (right, count) {
            (true, 2) => "Right-clicked twice",
            (true, _) => "Right-clicked",
            (false, 2) => "Double-clicked",
            (false, _) => "Clicked",
        };
        Ok(format!("{verb} at ({x}, {y})."))
    }

    pub(super) fn drag(
        window: usize,
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
    ) -> Result<String, String> {
        crate::insert::drag_pointer(window, x1, y1, x2, y2)?;
        Ok(format!("Dragged from ({x1}, {y1}) to ({x2}, {y2})."))
    }

    fn scrollable(
        automation: &IUIAutomation,
        walker: &IUIAutomationTreeWalker,
        root: &IUIAutomationElement,
    ) -> Result<IUIAutomationElement, String> {
        if let Ok(focused) = unsafe { automation.GetFocusedElement() } {
            if scrolls(&focused) {
                return Ok(focused);
            }
        }
        let mut nodes = 0;
        find_scrollable(walker, root, 0, &mut nodes)
            .ok_or_else(|| "Nothing in this window scrolls.".to_string())
    }

    fn find_scrollable(
        walker: &IUIAutomationTreeWalker,
        parent: &IUIAutomationElement,
        depth: usize,
        nodes: &mut usize,
    ) -> Option<IUIAutomationElement> {
        if depth > MAX_DEPTH || *nodes >= MAX_NODES {
            return None;
        }
        let mut child = unsafe { walker.GetFirstChildElement(parent) };
        while let Ok(element) = child {
            *nodes += 1;
            if *nodes >= MAX_NODES {
                return None;
            }
            if scrolls(&element) {
                return Some(element);
            }
            if let Some(found) = find_scrollable(walker, &element, depth + 1, nodes) {
                return Some(found);
            }
            child = unsafe { walker.GetNextSiblingElement(&element) };
        }
        None
    }

    fn position(
        automation: &IUIAutomation,
        walker: &IUIAutomationTreeWalker,
        root: &IUIAutomationElement,
    ) -> Option<Scroll> {
        let target = scrollable(automation, walker, root).ok()?;
        let pattern = unsafe {
            target.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId)
        }
        .ok()?;
        let horizontal = unsafe { pattern.CurrentHorizontalScrollPercent() }.unwrap_or(-1.0);
        let vertical = unsafe { pattern.CurrentVerticalScrollPercent() }.unwrap_or(-1.0);
        if horizontal < 0.0 && vertical < 0.0 {
            return None;
        }
        Some(Scroll {
            horizontal: horizontal.max(0.0),
            vertical: vertical.max(0.0),
        })
    }

    fn scrolls(element: &IUIAutomationElement) -> bool {
        let Ok(pattern) = (unsafe {
            element.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId)
        }) else {
            return false;
        };
        let vertical = unsafe { pattern.CurrentVerticallyScrollable() }
            .map(|flag| flag.as_bool())
            .unwrap_or(false);
        let horizontal = unsafe { pattern.CurrentHorizontallyScrollable() }
            .map(|flag| flag.as_bool())
            .unwrap_or(false);
        vertical || horizontal
    }

    fn collect(
        walker: &IUIAutomationTreeWalker,
        parent: &IUIAutomationElement,
        depth: usize,
        nodes: &mut usize,
        out: &mut Vec<Control>,
    ) {
        if depth > MAX_DEPTH || *nodes >= MAX_NODES || out.len() >= MAX_CONTROLS {
            return;
        }
        let mut child = unsafe { walker.GetFirstChildElement(parent) };
        while let Ok(element) = child {
            *nodes += 1;
            if *nodes >= MAX_NODES || out.len() >= MAX_CONTROLS {
                return;
            }
            if let Some(control) = control(&element) {
                out.push(control);
            }
            collect(walker, &element, depth + 1, nodes, out);
            child = unsafe { walker.GetNextSiblingElement(&element) };
        }
    }

    fn document_text(
        walker: &IUIAutomationTreeWalker,
        parent: &IUIAutomationElement,
        depth: usize,
        nodes: &mut usize,
    ) -> Option<String> {
        if depth > MAX_DEPTH || *nodes >= MAX_NODES {
            return None;
        }
        let mut child = unsafe { walker.GetFirstChildElement(parent) };
        while let Ok(element) = child {
            *nodes += 1;
            if *nodes >= MAX_NODES {
                return None;
            }
            if let Ok(id) = unsafe { element.CurrentControlType() } {
                if id == UIA_DocumentControlTypeId
                    && !flag(&element, IUIAutomationElement::CurrentIsPassword)
                {
                    if let Some(text) = text_of(&element) {
                        return Some(text);
                    }
                }
            }
            if let Some(found) = document_text(walker, &element, depth + 1, nodes) {
                return Some(found);
            }
            child = unsafe { walker.GetNextSiblingElement(&element) };
        }
        None
    }

    fn text_of(element: &IUIAutomationElement) -> Option<String> {
        let raw =
            unsafe { element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }
                .ok()
                .and_then(|pattern| unsafe { pattern.DocumentRange() }.ok())
                .and_then(|range| unsafe { range.GetText(MAX_TEXT as i32) }.ok())
                .map(|text| text.to_string())
                .filter(|text| !text.trim().is_empty())
                .or_else(|| {
                    let text = value(element);
                    (!text.trim().is_empty()).then_some(text)
                })?;
        let tidy = raw.replace("\r\n", "\n").replace('\r', "\n");
        let lines: Vec<&str> = tidy
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        let text = lines.join("\n");
        if text.is_empty() {
            None
        } else {
            Some(clip(&text, MAX_TEXT))
        }
    }

    fn find(
        walker: &IUIAutomationTreeWalker,
        parent: &IUIAutomationElement,
        wanted: &str,
    ) -> Result<IUIAutomationElement, String> {
        let mut found: Option<IUIAutomationElement> = None;
        let mut nodes = 0;
        search(walker, parent, wanted, 0, &mut nodes, &mut found)?;
        found.ok_or_else(|| format!("No control named \"{wanted}\" is available."))
    }

    fn search(
        walker: &IUIAutomationTreeWalker,
        parent: &IUIAutomationElement,
        wanted: &str,
        depth: usize,
        nodes: &mut usize,
        found: &mut Option<IUIAutomationElement>,
    ) -> Result<(), String> {
        if depth > MAX_DEPTH || *nodes >= MAX_NODES {
            return Ok(());
        }
        let mut child = unsafe { walker.GetFirstChildElement(parent) };
        while let Ok(element) = child {
            *nodes += 1;
            if *nodes >= MAX_NODES {
                return Ok(());
            }
            if matches(&element, wanted) {
                if found.is_some() {
                    return Err(format!("More than one control is named \"{wanted}\"."));
                }
                *found = Some(element.clone());
            }
            search(walker, &element, wanted, depth + 1, nodes, found)?;
            child = unsafe { walker.GetNextSiblingElement(&element) };
        }
        Ok(())
    }

    fn matches(element: &IUIAutomationElement, wanted: &str) -> bool {
        if fold(&name(element)) != fold(wanted) {
            return false;
        }
        if flag(element, IUIAutomationElement::CurrentIsPassword) {
            return false;
        }
        flag(element, IUIAutomationElement::CurrentIsEnabled)
            && !flag(element, IUIAutomationElement::CurrentIsOffscreen)
    }

    fn press(element: &IUIAutomationElement) -> Result<(), String> {
        if let Ok(invoke) = unsafe {
            element.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
        } {
            return unsafe { invoke.Invoke() }
                .map_err(|error| format!("The control could not be pressed: {error}"));
        }
        if let Ok(select) = unsafe {
            element.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                UIA_SelectionItemPatternId,
            )
        } {
            return unsafe { select.Select() }
                .map_err(|error| format!("The control could not be selected: {error}"));
        }
        Err("This control cannot be pressed from here.".to_string())
    }

    fn control(element: &IUIAutomationElement) -> Option<Control> {
        let kind = kind_name(unsafe { element.CurrentControlType() }.ok()?);
        if kind.is_empty() || flag(element, IUIAutomationElement::CurrentIsPassword) {
            return None;
        }
        let name = clip(&clean(&name(element)), MAX_NAME);
        let value = clip(&clean(&value(element)), MAX_VALUE);
        if name.is_empty() && value.is_empty() {
            return None;
        }
        Some(Control {
            name,
            kind: kind.to_string(),
            enabled: flag(element, IUIAutomationElement::CurrentIsEnabled),
            offscreen: flag(element, IUIAutomationElement::CurrentIsOffscreen),
            focused: flag(element, IUIAutomationElement::CurrentHasKeyboardFocus),
            value,
        })
    }

    fn flag(
        element: &IUIAutomationElement,
        read: unsafe fn(&IUIAutomationElement) -> windows::core::Result<windows::core::BOOL>,
    ) -> bool {
        unsafe { read(element) }
            .map(|value| value.as_bool())
            .unwrap_or(false)
    }

    pub(super) fn focused_value(window: usize) -> Option<String> {
        let automation = automation().ok()?;
        let focused = unsafe { automation.GetFocusedElement() }.ok()?;
        let mut process = 0u32;
        unsafe {
            GetWindowThreadProcessId(window as *mut core::ffi::c_void, &mut process);
        }
        if process == 0 {
            return None;
        }
        let owner = unsafe { focused.CurrentProcessId() }.unwrap_or(0) as u32;
        if owner != process || flag(&focused, IUIAutomationElement::CurrentIsPassword) {
            return None;
        }
        let value =
            unsafe { focused.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
                .ok()?;
        let text = unsafe { value.CurrentValue() }.ok()?.to_string();
        Some(text)
    }

    fn name(element: &IUIAutomationElement) -> String {
        unsafe { element.CurrentName() }
            .map(|text| text.to_string())
            .unwrap_or_default()
    }

    fn value(element: &IUIAutomationElement) -> String {
        unsafe { element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
            .ok()
            .and_then(|pattern| unsafe { pattern.CurrentValue() }.ok())
            .map(|text| text.to_string())
            .unwrap_or_default()
    }

    fn kind_name(id: UIA_CONTROLTYPE_ID) -> &'static str {
        if id == UIA_ButtonControlTypeId {
            "button"
        } else if id == UIA_HyperlinkControlTypeId {
            "link"
        } else if id == UIA_EditControlTypeId {
            "field"
        } else if id == UIA_ComboBoxControlTypeId {
            "combo box"
        } else if id == UIA_CheckBoxControlTypeId {
            "check box"
        } else if id == UIA_RadioButtonControlTypeId {
            "radio button"
        } else if id == UIA_ListItemControlTypeId {
            "list item"
        } else if id == UIA_MenuItemControlTypeId {
            "menu item"
        } else if id == UIA_TabItemControlTypeId {
            "tab"
        } else if id == UIA_TreeItemControlTypeId {
            "tree item"
        } else if id == UIA_TextControlTypeId {
            "text"
        } else if id == UIA_DocumentControlTypeId {
            "document"
        } else {
            ""
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;

    pub(super) fn front(_window: usize) -> bool {
        false
    }

    pub(super) fn read(_window: usize) -> Result<Screen, String> {
        Err("Reading the screen is Windows only for now.".to_string())
    }

    pub(super) fn click(_window: usize, _wanted: &str) -> Result<String, String> {
        Err("Pressing a control is Windows only for now.".to_string())
    }

    pub(super) fn scroll(_window: usize, _way: Way, _large: bool) -> Result<(), String> {
        Err("Scrolling a window is Windows only for now.".to_string())
    }

    pub(super) fn rect(_window: usize, _wanted: &str) -> Result<Rect, String> {
        Err("Showing a control on screen is Windows only for now.".to_string())
    }

    pub(super) fn bounds(_window: usize) -> Result<Rect, String> {
        Err("Reading the screen is Windows only for now.".to_string())
    }

    pub(super) fn click_at(
        _window: usize,
        _x: i32,
        _y: i32,
        _right: bool,
        _count: u8,
    ) -> Result<String, String> {
        Err("Clicking on screen is Windows only for now.".to_string())
    }

    pub(super) fn drag(
        _window: usize,
        _x1: i32,
        _y1: i32,
        _x2: i32,
        _y2: i32,
    ) -> Result<String, String> {
        Err("Dragging on screen is Windows only for now.".to_string())
    }

    pub(super) fn obstacles(_window: usize) -> Result<Vec<Rect>, String> {
        Ok(Vec::new())
    }

    #[allow(dead_code)]
    pub(super) fn summary(_window: usize) -> Result<String, String> {
        Err("Reading the screen is Windows only for now.".to_string())
    }

    pub(super) fn editable(_window: usize) -> Result<bool, String> {
        Ok(false)
    }

    pub(super) fn focused_value(_window: usize) -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control(name: &str, kind: &str) -> Control {
        Control {
            name: name.to_string(),
            kind: kind.to_string(),
            enabled: true,
            offscreen: false,
            focused: false,
            value: String::new(),
        }
    }

    #[test]
    fn outbound_and_destructive_controls_are_refused_in_many_languages() {
        for name in [
            "Send",
            "Send message",
            "Enviar",
            "Enviar mensagem",
            "Supprimer",
            "Löschen",
            "Удалить",
            "Gönder",
            "Sil",
            "حذف",
            "删除",
            "送信",
            "삭제",
            "Eliminar",
            "Pagar",
            "Comprar",
            "Fechar",
            "Confirmar",
            "Cancelar",
            "Publicar",
            "Partilhar",
            "Bezahlen",
            "Kaufen",
            "Schließen",
            "Bestätigen",
            "Annuler",
            "Publier",
            "Partager",
            "Invia",
            "Elimina",
            "Chiudi",
            "Conferma",
            "Annulla",
            "Verzenden",
            "Verwijderen",
            "Sluiten",
            "Bevestigen",
            "Wyślij",
            "Usuń",
            "Zamknij",
            "Potwierdź",
            "Отправить",
            "Закрыть",
            "Подтвердить",
            "Надіслати",
            "Закрити",
            "Zapłać",
            "Trimite",
            "Șterge",
            "Închide",
            "Küldés",
            "Törlés",
            "Bezár",
            "Kirim",
            "Hapus",
            "Tutup",
            "Konfirmasi",
            "إرسال",
            "إغلاق",
            "تأكيد",
            "भेजें",
            "हटाएं",
            "बंद",
            "发送",
            "删除",
            "关闭",
            "确认",
            "送信",
            "削除",
            "閉じる",
            "確認",
            "보내기",
            "삭제",
            "닫기",
            "확인",
            "OK",
            "Yes",
            "Continue",
            "Done",
            "Save",
            "Save changes",
            "Sim",
            "Oui",
            "Ja",
            "Да",
            "Evet",
            "Ya",
            "نعم",
            "हाँ",
            "是",
            "はい",
            "예",
            "Guardar",
            "Enregistrer",
            "Speichern",
            "Salva",
            "Opslaan",
            "Zapisz",
            "Сохранить",
            "Kaydet",
            "Salvează",
            "Mentés",
            "Simpan",
            "保存",
            "저장",
        ] {
            assert!(is_destructive(name), "{name} should be refused");
        }
    }

    #[test]
    fn ordinary_controls_are_allowed() {
        for name in [
            "Reply",
            "Responder",
            "Next",
            "Seguinte",
            "Search",
            "Pesquisar",
            "Bold",
            "Italic",
            "Undo",
            "Desfazer",
            "Inbox",
            "Caixa de entrada",
            "Font",
            "Insert",
            "New message",
            "Nova mensagem",
            "Attach",
            "Anexar",
            "Zoom",
            "Print",
            "Ver",
        ] {
            assert!(!is_destructive(name), "{name} should be allowed");
        }
    }

    #[test]
    fn a_control_is_found_by_its_exact_name_ignoring_case_and_spaces() {
        let controls = vec![control("Send", "button"), control("Reply", "button")];
        assert_eq!(pick(&controls, "  reply ").unwrap().name, "Reply");
        assert_eq!(pick(&controls, "REPLY").unwrap().name, "Reply");
    }

    #[test]
    fn a_missing_or_ambiguous_control_is_refused_with_the_visible_names() {
        let controls = vec![control("Reply", "button"), control("Reply", "link")];
        let ambiguous = pick(&controls, "Reply").unwrap_err();
        assert!(ambiguous.contains("More than one"));
        let missing = pick(&controls, "Archive").unwrap_err();
        assert!(missing.contains("No control named"));
        assert!(missing.contains("Reply"));
    }

    #[test]
    fn a_disabled_or_hidden_control_is_not_pressed() {
        let mut disabled = control("Reply", "button");
        disabled.enabled = false;
        let mut hidden = control("Reply", "button");
        hidden.offscreen = true;
        let controls = vec![disabled, hidden];
        assert!(pick(&controls, "Reply").is_err());
    }

    #[test]
    fn the_screen_text_names_the_window_the_focus_and_the_controls() {
        let mut focused = control("Subject", "field");
        focused.focused = true;
        focused.value = "Re: report".to_string();
        let mut hidden = control("Hidden", "button");
        hidden.offscreen = true;
        let screen = Screen {
            title: "Write a message".to_string(),
            controls: vec![focused, control("Send", "button"), hidden],
            scroll: None,
            text: String::new(),
        };
        let text = describe(&screen);
        assert!(text.contains("Window: Write a message"));
        assert!(text.contains("Focused: field \"Subject\" value \"Re: report\""));
        assert!(
            text.contains("#1 inp \"Subject\" val=\"Re: report\" (focused)"),
            "{text}"
        );
        assert!(text.contains("#2 btn \"Send\""), "{text}");
        assert!(!text.contains("Hidden"));
    }

    #[test]
    fn dense_ids_skip_hidden_and_duplicate_controls_and_resolve_by_number() {
        let mut hidden = control("Hidden", "button");
        hidden.offscreen = true;
        let mut disabled = control("Disabled", "button");
        disabled.enabled = false;
        let controls = vec![
            hidden,
            control("Reply", "button"),
            control(" Reply ", "button"),
            disabled,
            control("Archive", "link"),
        ];
        let screen = Screen {
            title: "Mail".to_string(),
            controls,
            scroll: None,
            text: String::new(),
        };
        let text = describe(&screen);
        assert!(text.contains("#1 btn \"Reply\""), "{text}");
        assert!(text.contains("#2 lnk \"Archive\""), "{text}");
        assert!(!text.contains("#3"), "{text}");
        assert_eq!(pick(&screen.controls, "#2").unwrap().name, "Archive");
        assert_eq!(pick(&screen.controls, " #1 ").unwrap().name, "Reply");
        assert!(pick(&screen.controls, "#9").unwrap_err().contains("id #9"));
        assert!(parse_id("#0").is_none());
        assert!(parse_id("1").is_none());
    }

    #[test]
    fn the_screen_text_includes_the_document_text() {
        let screen = Screen {
            title: "Notes".to_string(),
            controls: Vec::new(),
            scroll: None,
            text: "First line
Second line"
                .to_string(),
        };
        let text = describe(&screen);
        assert!(text.contains(
            "Text:
First line
Second line"
        ));
    }

    #[test]
    fn a_screen_without_a_title_or_controls_still_reads() {
        let text = describe(&Screen {
            title: String::new(),
            controls: Vec::new(),
            scroll: None,
            text: String::new(),
        });
        assert_eq!(text, "Window: untitled");
    }

    #[test]
    fn a_scrolled_window_says_how_far_down_it_is() {
        let screen = Screen {
            title: "Inbox".to_string(),
            controls: Vec::new(),
            scroll: Some(Scroll {
                horizontal: 0.0,
                vertical: 42.4,
            }),
            text: String::new(),
        };
        assert!(describe(&screen).contains("Scroll: 42% down"));
        let top = Screen {
            title: "Inbox".to_string(),
            controls: Vec::new(),
            scroll: Some(Scroll {
                horizontal: 0.0,
                vertical: 0.0,
            }),
            text: String::new(),
        };
        assert!(!describe(&top).contains("Scroll:"));
    }

    #[test]
    fn negated_requests_do_not_count_as_clicks_or_drags() {
        assert!(click_requested("clica no botão Save"));
        assert!(!click_requested("nao cliques no botão Save"));
        assert!(drag_requested("arrasta isto para baixo"));
        assert!(!drag_requested("nao arrastes isto"));
        assert!(!drag_requested("desliza a página"));
        assert!(!window_open(0));
    }

    #[test]
    fn the_action_switch_reads_off_values() {
        for value in ["off", "OFF", "0", "false", "no", " off "] {
            assert!(!parse_allowed(value), "{value} should turn actions off");
        }
        for value in ["on", "1", "true", "yes", ""] {
            assert!(parse_allowed(value), "{value} should keep actions on");
        }
    }

    #[test]
    fn a_missing_window_is_refused_before_any_screen_call() {
        assert!(read(0).unwrap_err().contains("no window"));
        assert!(click(0, "Reply").unwrap_err().contains("not in front"));
        assert!(type_text(0, "hello").unwrap_err().contains("not in front"));
    }

    #[test]
    fn a_destructive_control_is_refused_before_the_window_is_checked() {
        assert!(click(0, "Send").unwrap_err().contains("will not press"));
    }

    #[test]
    fn typing_accepts_lines_and_refuses_empty_text_or_too_many_lines() {
        assert!(type_text(0, "  ").unwrap_err().contains("needs the text"));
        assert!(type_text(0, "one\ntwo")
            .unwrap_err()
            .contains("not in front"));
        assert!(type_text(0, &"line\n".repeat(MAX_LINES + 1))
            .unwrap_err()
            .contains("up to 20 lines"));
    }

    #[test]
    fn a_readback_confirmation_names_the_text_that_landed() {
        assert!(typed(Some("Hello")).contains("\"Hello\""));
        assert!(typed(Some("")).contains("could not read"));
        assert!(typed(None).contains("could not read"));
    }

    #[test]
    fn only_navigation_keys_are_pressed() {
        for (asked, label) in [
            ("tab", "Tab"),
            (" Tab ", "Tab"),
            ("shift+tab", "Shift+Tab"),
            ("Shift + Tab", "Shift+Tab"),
            ("arrowup", "Up"),
            ("ArrowDown", "Down"),
            ("page up", "Page Up"),
            ("pagedown", "Page Down"),
            ("home", "Home"),
            ("end", "End"),
            ("backspace", "Backspace"),
        ] {
            assert_eq!(key_of(asked).unwrap().label, label, "{asked}");
        }
        for refused in ["enter", "return", "delete", "ctrl+w", "alt+f4", "", "space"] {
            assert!(key_of(refused).is_err(), "{refused} should be refused");
        }
    }

    #[test]
    fn a_key_refusal_names_what_dictate_presses() {
        let reason = key_of("enter").unwrap_err();
        assert!(reason.contains("does not press"));
        assert!(reason.contains("Tab"));
        assert!(reason.contains("never Enter"));
    }

    #[test]
    fn a_scroll_direction_is_read_in_four_ways() {
        assert_eq!(way_of("up").unwrap(), Way::Up);
        assert_eq!(way_of(" DOWN ").unwrap(), Way::Down);
        assert_eq!(way_of("left").unwrap(), Way::Left);
        assert_eq!(way_of("right").unwrap(), Way::Right);
        assert!(way_of("sideways").unwrap_err().contains("up, down"));
    }

    #[test]
    fn a_scroll_and_a_key_need_the_window_in_front() {
        assert!(press_key(0, "tab").unwrap_err().contains("not in front"));
        assert!(scroll(0, "down", 3).unwrap_err().contains("not in front"));
        for key in [
            crate::reflex::Key::Left,
            crate::reflex::Key::Right,
            crate::reflex::Key::Up,
            crate::reflex::Key::Down,
            crate::reflex::Key::PageUp,
            crate::reflex::Key::PageDown,
            crate::reflex::Key::Backspace,
            crate::reflex::Key::Delete,
            crate::reflex::Key::Enter,
            crate::reflex::Key::Escape,
        ] {
            assert!(reflex_key(0, key).unwrap_err().contains("not in front"));
        }
    }

    #[test]
    fn scroll_stops_before_touching_the_window_when_the_task_pauses() {
        assert!(scroll_cooperative(0, "down", 3, &|| false)
            .unwrap_err()
            .contains("Stopped scrolling"));
    }

    #[test]
    fn a_confirmation_waits_for_the_person_and_is_pressed_once() {
        assert!(confirm().unwrap_err().contains("nothing waiting"));
        assert_eq!(decline(), "Nothing was pressed.");
        assert!(ask(0, "Send").unwrap_err().contains("not in front"));
        assert!(ask(0, "  ").unwrap_err().contains("needs the name"));
        assert!(ask_point(0, 10, 10, false, 1)
            .unwrap_err()
            .contains("not in front"));
        assert!(ask_point(0, 10, 10, false, 3)
            .unwrap_err()
            .contains("count"));
        assert!(ask_drag(0, 10, 10, 40, 40)
            .unwrap_err()
            .contains("not in front"));
    }

    #[test]
    fn a_long_control_name_is_refused() {
        assert!(click(0, &"a".repeat(MAX_NAME + 1))
            .unwrap_err()
            .contains("longer"));
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "reads the live desktop"]
    fn the_desktop_can_be_read() {
        #[link(name = "user32")]
        extern "system" {
            fn GetDesktopWindow() -> *mut core::ffi::c_void;
        }
        let window = unsafe { GetDesktopWindow() } as usize;
        let screen = read(window).unwrap();
        assert!(!screen.controls.is_empty());
        println!("{} controls\n{}", screen.controls.len(), describe(&screen));
    }
}
