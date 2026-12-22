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
    let wanted = checked_name(reference)?;
    if parse_id(&wanted).is_none() {
        if is_destructive(&wanted) {
            return Err(format!(
                "Dictate will not press \"{wanted}\" on its own. Ask the person to confirm it."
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
            "Dictate will not press \"{}\" on its own. Ask the person to confirm it.",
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
}

fn pending_info(action: &PendingAction) -> (&'static str, String) {
    match action {
        PendingAction::Control(control) => ("click_control", control.name.clone()),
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
    mentions_action(
        request,
        &[
            "drag",
            "dragging",
            "arrasta",
            "arrastar",
            "puxa",
            "puxar",
            "draw",
            "draws",
            "drawing",
            "desenha",
            "desenhar",
            "desenho",
            "trace",
            "traca",
            "tracar",
            "traco",
            "risca",
            "riscar",
            "pinta",
            "pintar",
            "circulo",
            "circle",
            "quadrado",
            "square",
            "retangulo",
            "rectangle",
            "forma",
            "shape",
            "linha",
            "line",
            "seleciona",
            "selecionar",
            "select",
            "move",
            "mover",
            "redimensiona",
            "redimensionar",
            "resize",
        ],
    )
}

pub fn clear_requested(request: &str) -> bool {
    mentions_action(
        request,
        &[
            "clear",
            "erase",
            "delete",
            "replace",
            "overwrite",
            "apaga",
            "apagar",
            "apague",
            "limpa",
            "limpar",
            "limpe",
            "esvazia",
            "esvaziar",
            "esvazie",
            "substitui",
            "substituir",
            "reescreve",
            "reescrever",
        ],
    )
}

pub fn delete_requested(request: &str) -> bool {
    mentions_action(
        request,
        &[
            "clear", "erase", "delete", "apaga", "apagar", "apague", "limpa", "limpar", "limpe",
            "esvazia", "esvaziar", "esvazie",
        ],
    )
}

pub fn write_requested(request: &str) -> bool {
    mentions_action(
        request,
        &[
            "escreve",
            "escrever",
            "escreva",
            "digita",
            "digitar",
            "digite",
            "type",
            "write",
            "acrescenta",
            "acrescentar",
            "adiciona",
            "adicionar",
            "insere",
            "inserir",
            "poe",
            "mete",
            "substitui",
            "substituir",
            "reescreve",
            "reescrever",
            "replace",
            "overwrite",
            "manda",
            "mandar",
            "envia",
            "enviar",
        ],
    )
}

pub fn navigate_requested(request: &str) -> bool {
    mentions_action(
        request,
        &[
            "pesquisa",
            "pesquisar",
            "pesquise",
            "procura",
            "procurar",
            "procure",
            "busca",
            "buscar",
            "busque",
            "search",
            "abre",
            "abrir",
            "abra",
            "open",
            "vai",
            "ir",
            "va",
            "go",
            "entra",
            "entrar",
            "entre",
            "enter",
            "visita",
            "visitar",
            "navega",
            "navegar",
            "acede",
            "aceder",
        ],
    )
}

fn editable_control(control: &Control) -> bool {
    matches!(control.kind.as_str(), "document" | "field" | "combo box")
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
    read(window)
        .ok()?
        .controls
        .into_iter()
        .find(|control| control.focused && control.enabled && !control.offscreen)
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

fn title_parts(title: &str) -> Vec<String> {
    let mut split = title.to_string();
    for separator in [" - ", " — ", " – ", " | ", " · "] {
        split = split.replace(separator, "\n");
    }
    split
        .split('\n')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

fn app_aliases(process: &str) -> (&'static str, &'static [&'static str]) {
    let key = process
        .trim()
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match key.as_str() {
        "chrome.exe" => ("Chrome", &["google chrome", "chrome"]),
        "msedge.exe" => ("Edge", &["microsoft edge", "edge"]),
        "firefox.exe" => ("Firefox", &["mozilla firefox", "firefox"]),
        "brave.exe" => ("Brave", &["brave", "brave browser"]),
        "opera.exe" => ("Opera", &["opera"]),
        "vivaldi.exe" => ("Vivaldi", &["vivaldi"]),
        "explorer.exe" => (
            "File Explorer",
            &[
                "file explorer",
                "windows explorer",
                "explorador de ficheiros",
                "explorador de arquivos",
            ],
        ),
        "code.exe" => ("VS Code", &["visual studio code", "vs code", "code"]),
        "cursor.exe" => ("Cursor", &["cursor"]),
        "notepad.exe" => ("Notepad", &["notepad", "bloco de notas"]),
        "notepad++.exe" => ("Notepad++", &["notepad++"]),
        "sublime_text.exe" => ("Sublime Text", &["sublime text"]),
        "pycharm64.exe" => ("PyCharm", &["pycharm"]),
        "idea64.exe" => ("IntelliJ", &["intellij idea", "intellij"]),
        "winword.exe" => ("Word", &["microsoft word", "word"]),
        _ => ("", &[]),
    }
}

fn semantic_from_process(screen: &Screen, process: &str) -> String {
    let (name, aliases) = app_aliases(process);
    if name.is_empty() {
        return semantic_from(screen);
    }
    let title = screen.title.trim();
    let parts = title_parts(title);
    let kept: Vec<&str> = parts
        .iter()
        .map(String::as_str)
        .filter(|part| {
            let folded = part.to_ascii_lowercase();
            !aliases.iter().any(|alias| *alias == folded)
        })
        .collect();
    let head = kept.join(" - ");
    let head: String = head.chars().take(80).collect();
    if process_is_browser(process) {
        let host = screen
            .controls
            .iter()
            .find_map(|control| control_url_host(&control.value))
            .unwrap_or_default();
        let mut out = vec![format!("Web page in {name}")];
        if !head.is_empty() {
            out.push(format!("tab \"{head}\""));
        }
        if !host.is_empty() {
            out.push(format!("site {host}"));
        }
        return out.join(" · ");
    }
    if process.eq_ignore_ascii_case("explorer.exe") {
        return if head.is_empty() {
            "File Explorer".to_string()
        } else {
            format!("Folder \"{head}\" in File Explorer")
        };
    }
    let document = kept.first().copied().unwrap_or("");
    if document.is_empty() {
        format!("Document in {name}")
    } else {
        format!("Document \"{document}\" in {name}")
    }
}

fn process_is_browser(process: &str) -> bool {
    let key = process
        .trim()
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        key.as_str(),
        "chrome.exe" | "msedge.exe" | "firefox.exe" | "brave.exe" | "opera.exe" | "vivaldi.exe"
    )
}

fn semantic_from(screen: &Screen) -> String {
    let title = screen.title.trim();
    if title.is_empty() {
        return String::new();
    }
    let lower = title.to_lowercase();
    let browsers = [
        (" - google chrome", "Chrome"),
        (" - microsoft edge", "Edge"),
        (" - mozilla firefox", "Firefox"),
        (" — mozilla firefox", "Firefox"),
        (" - brave", "Brave"),
    ];
    if let Some((suffix, name)) = browsers.iter().find(|(suffix, _)| lower.ends_with(suffix)) {
        let tab = title[..title.len() - suffix.len()].trim();
        let host = screen
            .controls
            .iter()
            .find_map(|control| control_url_host(&control.value))
            .unwrap_or_default();
        let mut parts = vec![format!("Web page in {name}")];
        if !tab.is_empty() {
            parts.push(format!("tab \"{tab}\""));
        }
        if !host.is_empty() {
            parts.push(format!("site {host}"));
        }
        return parts.join(" · ");
    }
    if lower.ends_with(" - file explorer") || lower == "file explorer" {
        let folder = title
            .strip_suffix(" - File Explorer")
            .unwrap_or(title)
            .trim();
        return if folder.is_empty() {
            "File Explorer".to_string()
        } else {
            format!("Folder \"{folder}\" in File Explorer")
        };
    }
    let editors = [
        (" - visual studio code", "VS Code"),
        (" - notepad", "Notepad"),
        (" - word", "Word"),
        (" - notepad++", "Notepad++"),
        (" - sublime text", "Sublime Text"),
        (" - pycharm", "PyCharm"),
        (" - intellij idea", "IntelliJ"),
    ];
    if let Some((suffix, name)) = editors.iter().find(|(suffix, _)| lower.ends_with(suffix)) {
        let head = title[..title.len() - suffix.len()].trim();
        let file = head.split(" - ").next().unwrap_or(head).trim();
        return if file.is_empty() {
            format!("Document in {name}")
        } else {
            format!("Document \"{file}\" in {name}")
        };
    }
    String::new()
}

fn control_url_host(value: &str) -> Option<String> {
    let text = value.trim();
    if !(text.contains("://") || (text.contains('.') && !text.contains(' '))) {
        return None;
    }
    let after = text.split_once("://").map_or(text, |(_, rest)| rest);
    let host = after
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .trim_start_matches("www.")
        .to_lowercase();
    if host.len() < 3 || host.contains(' ') || !host.contains('.') {
        return None;
    }
    Some(host)
}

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub label: String,
    pub vk: u16,
    pub mods: crate::insert::KeyModifiers,
}

const KEY_LIST: &str = "letters, digits, F1 to F12, Tab, Enter, Escape, Space, Backspace, Delete, Insert, Home, End, Page Up, Page Down, the arrow keys, and combinations with Ctrl, Alt, Shift or Win";

fn key_name(name: &str) -> Option<(u16, String)> {
    const NAMED: &[(&str, u16, &str)] = &[
        ("tab", 0x09, "Tab"),
        ("enter", 0x0D, "Enter"),
        ("return", 0x0D, "Enter"),
        ("escape", 0x1B, "Escape"),
        ("esc", 0x1B, "Escape"),
        ("space", 0x20, "Space"),
        ("spacebar", 0x20, "Space"),
        ("backspace", 0x08, "Backspace"),
        ("delete", 0x2E, "Delete"),
        ("del", 0x2E, "Delete"),
        ("insert", 0x2D, "Insert"),
        ("ins", 0x2D, "Insert"),
        ("home", 0x24, "Home"),
        ("end", 0x23, "End"),
        ("pageup", 0x21, "Page Up"),
        ("pgup", 0x21, "Page Up"),
        ("pagedown", 0x22, "Page Down"),
        ("pgdn", 0x22, "Page Down"),
        ("up", 0x26, "Up"),
        ("down", 0x28, "Down"),
        ("left", 0x25, "Left"),
        ("right", 0x27, "Right"),
    ];
    if let Some((_, vk, label)) = NAMED.iter().find(|(key, _, _)| *key == name) {
        return Some((*vk, (*label).to_string()));
    }
    if let Some(rest) = name.strip_prefix('f') {
        if let Ok(number) = rest.parse::<u16>() {
            if (1..=12).contains(&number) {
                let vk = 0x70 + number - 1;
                return Some((vk, format!("F{number}")));
            }
        }
    }
    let bytes = name.as_bytes();
    if bytes.len() == 1 {
        let ch = bytes[0];
        if ch.is_ascii_lowercase() {
            let upper = ch.to_ascii_uppercase();
            return Some((u16::from(upper), (upper as char).to_string()));
        }
        if ch.is_ascii_digit() {
            return Some((u16::from(ch), (ch as char).to_string()));
        }
    }
    None
}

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
    let parts: Vec<&str> = folded.split('+').collect();
    if parts.iter().any(|part| part.is_empty()) {
        return Err(format!(
            "press_key does not understand \"{keys}\". Use a key or a combination like ctrl+a. Dictate presses {KEY_LIST}."
        ));
    }
    let main = parts[parts.len() - 1];
    let mut mods = crate::insert::KeyModifiers::default();
    for modifier in &parts[..parts.len() - 1] {
        let slot = match *modifier {
            "ctrl" | "control" => &mut mods.ctrl,
            "alt" | "option" => &mut mods.alt,
            "shift" => &mut mods.shift,
            "win" | "windows" | "meta" | "super" | "cmd" => &mut mods.win,
            _ => {
                return Err(format!(
                    "press_key does not understand the modifier \"{modifier}\" in \"{keys}\". Use ctrl, alt, shift or win."
                ));
            }
        };
        if *slot {
            return Err(format!("press_key lists a modifier twice in \"{keys}\"."));
        }
        *slot = true;
    }
    let Some((vk, name)) = key_name(main) else {
        return Err(format!(
            "press_key does not press \"{keys}\". Dictate presses {KEY_LIST}."
        ));
    };
    let mut label = String::new();
    if mods.ctrl {
        label.push_str("Ctrl+");
    }
    if mods.alt {
        label.push_str("Alt+");
    }
    if mods.shift {
        label.push_str("Shift+");
    }
    if mods.win {
        label.push_str("Win+");
    }
    label.push_str(&name);
    Ok(Key { label, vk, mods })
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
    crate::insert::press_key(window, key.vk, key.mods)?;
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
            "Dictate types up to {MAX_LINES} lines at a time; shorten the text."
        ));
    }
    if !platform::front(window) {
        return Err(NOT_FRONT.to_string());
    }
    check_focused_field(window)?;
    if crate::secure::focused_is_password() {
        return Err(
            "The field in front is a password field. Dictate will not type in it.".to_string(),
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
mod platform {
    use super::*;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationExpandCollapsePattern,
        IUIAutomationInvokePattern, IUIAutomationLegacyIAccessiblePattern,
        IUIAutomationScrollItemPattern, IUIAutomationScrollPattern,
        IUIAutomationSelectionItemPattern, IUIAutomationTextPattern, IUIAutomationTogglePattern,
        IUIAutomationTreeWalker, IUIAutomationValuePattern, ScrollAmount_LargeIncrement,
        ScrollAmount_NoAmount, ScrollAmount_SmallIncrement, UIA_ButtonControlTypeId,
        UIA_CheckBoxControlTypeId, UIA_ComboBoxControlTypeId, UIA_DocumentControlTypeId,
        UIA_EditControlTypeId, UIA_ExpandCollapsePatternId, UIA_HyperlinkControlTypeId,
        UIA_InvokePatternId, UIA_LegacyIAccessiblePatternId, UIA_ListControlTypeId,
        UIA_ListItemControlTypeId, UIA_MenuItemControlTypeId, UIA_PaneControlTypeId,
        UIA_RadioButtonControlTypeId, UIA_ScrollItemPatternId, UIA_ScrollPatternId,
        UIA_SelectionItemPatternId, UIA_TabItemControlTypeId, UIA_TableControlTypeId,
        UIA_TextControlTypeId, UIA_TextPatternId, UIA_TogglePatternId, UIA_TreeItemControlTypeId,
        UIA_ValuePatternId, UIA_CONTROLTYPE_ID,
    };

    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> *mut core::ffi::c_void;
        fn GetWindowThreadProcessId(window: *mut core::ffi::c_void, process: *mut u32) -> u32;
        fn GetWindow(window: *mut core::ffi::c_void, command: u32) -> *mut core::ffi::c_void;
        fn GetWindowLongW(window: *mut core::ffi::c_void, index: i32) -> i32;
    }

    pub(super) fn front(window: usize) -> bool {
        unsafe {
            let target = window as *mut core::ffi::c_void;
            let foreground = GetForegroundWindow();
            if foreground == target {
                return true;
            }
            if foreground.is_null() {
                return false;
            }
            let mut front_process = 0u32;
            let mut target_process = 0u32;
            GetWindowThreadProcessId(foreground, &mut front_process);
            GetWindowThreadProcessId(target, &mut target_process);
            if front_process == 0 || front_process != target_process {
                return false;
            }
            const GWL_STYLE: i32 = -16;
            const WS_CAPTION: u32 = 0x00C0_0000;
            const GW_OWNER: u32 = 4;
            if (GetWindowLongW(foreground, GWL_STYLE) as u32) & WS_CAPTION != 0 {
                return false;
            }
            let mut current = foreground;
            for _ in 0..8 {
                let owner = GetWindow(current, GW_OWNER);
                if owner.is_null() || owner == current {
                    return false;
                }
                if owner == target {
                    return true;
                }
                current = owner;
            }
            false
        }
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
        let mut text = None;
        let mut scrollable = None;
        collect(
            &walker,
            &root,
            0,
            &mut nodes,
            &mut controls,
            &mut text,
            &mut scrollable,
        );
        Ok(Screen {
            title: clip(&name(&root), MAX_NAME),
            controls,
            scroll: position(scrollable),
            text: text.unwrap_or_default(),
        })
    }

    pub(super) fn click(window: usize, control: &Control) -> Result<String, String> {
        if !front(window) {
            return Err(NOT_FRONT.to_string());
        }
        let control_label = control.name.clone();
        let automation = automation()?;
        let root = root(&automation, window)?;
        let walker = walker(&automation)?;
        let element = find_control(&walker, &root, control)?;
        if !flag(&element, IUIAutomationElement::CurrentIsOffscreen) {
            if let Some((x, y)) = clickable_center(&element) {
                if crate::insert::click_point(window, x, y, false, 1).is_ok() {
                    return Ok(format!("Clicked \"{control_label}\"."));
                }
            }
        } else if let Ok(scroll) = unsafe {
            element.GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId)
        } {
            if unsafe { scroll.ScrollIntoView() }.is_ok() {
                std::thread::sleep(std::time::Duration::from_millis(180));
                if !front(window) {
                    return Err(NOT_FRONT.to_string());
                }
                if !flag(&element, IUIAutomationElement::CurrentIsOffscreen) {
                    if let Some((x, y)) = clickable_center(&element) {
                        if crate::insert::click_point(window, x, y, false, 1).is_ok() {
                            return Ok(format!("Clicked \"{control_label}\"."));
                        }
                    }
                }
            }
        }
        if !front(window) {
            return Err(NOT_FRONT.to_string());
        }
        if press(&element).is_ok() {
            return Ok(format!("Pressed \"{control_label}\"."));
        }
        Err(format!(
            "\"{control_label}\" could not be clicked in front or through the accessibility tree."
        ))
    }

    fn clickable_center(element: &IUIAutomationElement) -> Option<(i32, i32)> {
        let area = unsafe { element.CurrentBoundingRectangle() }.ok()?;
        let width = area.right - area.left;
        let height = area.bottom - area.top;
        (width > 0 && height > 0).then_some((area.left + width / 2, area.top + height / 2))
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

    pub(super) fn rect(window: usize, control: &Control) -> Result<Rect, String> {
        let automation = automation()?;
        let root = root(&automation, window)?;
        let walker = walker(&automation)?;
        let element = find_control(&walker, &root, control)?;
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

    pub(super) fn on_monitor(x: i32, y: i32) -> bool {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONULL};
        let monitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) };
        !monitor.0.is_null()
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

    fn position(target: Option<IUIAutomationElement>) -> Option<Scroll> {
        let target = target?;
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
        text: &mut Option<String>,
        scrollable: &mut Option<IUIAutomationElement>,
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
            if let Ok(kind) = unsafe { element.CurrentControlType() } {
                if !kind_name(kind).is_empty() {
                    if let Some(control) = control(&element, kind) {
                        out.push(control);
                    }
                }
                if text.is_none()
                    && kind == UIA_DocumentControlTypeId
                    && !flag(&element, IUIAutomationElement::CurrentIsPassword)
                {
                    *text = text_of(&element);
                }
                if scrollable.is_none()
                    && (kind == UIA_PaneControlTypeId
                        || kind == UIA_DocumentControlTypeId
                        || kind == UIA_ListControlTypeId
                        || kind == UIA_TableControlTypeId)
                    && scrolls(&element)
                {
                    *scrollable = Some(element.clone());
                }
            }
            collect(walker, &element, depth + 1, nodes, out, text, scrollable);
            child = unsafe { walker.GetNextSiblingElement(&element) };
        }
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

    fn find_control(
        walker: &IUIAutomationTreeWalker,
        parent: &IUIAutomationElement,
        control: &Control,
    ) -> Result<IUIAutomationElement, String> {
        let mut best: Option<(i32, IUIAutomationElement)> = None;
        let mut nodes = 0;
        search_control(walker, parent, control, 0, &mut nodes, &mut best);
        best.map(|(_, element)| element)
            .ok_or_else(|| format!("No control named \"{}\" is available.", control.name))
    }

    fn search_control(
        walker: &IUIAutomationTreeWalker,
        parent: &IUIAutomationElement,
        control: &Control,
        depth: usize,
        nodes: &mut usize,
        best: &mut Option<(i32, IUIAutomationElement)>,
    ) {
        if depth > MAX_DEPTH || *nodes >= MAX_NODES {
            return;
        }
        let mut child = unsafe { walker.GetFirstChildElement(parent) };
        while let Ok(element) = child {
            *nodes += 1;
            if *nodes >= MAX_NODES {
                return;
            }
            if fold(&name(&element)) == fold(&control.name)
                && !flag(&element, IUIAutomationElement::CurrentIsPassword)
                && flag(&element, IUIAutomationElement::CurrentIsEnabled)
            {
                let kind = unsafe { element.CurrentControlType() }.unwrap_or(UIA_CONTROLTYPE_ID(0));
                let mut score = 0;
                if !control.kind.trim().is_empty()
                    && kind_name(kind).eq_ignore_ascii_case(control.kind.trim())
                {
                    score += 8;
                }
                if !control.value.is_empty() && value(&element) == control.value {
                    score += 4;
                }
                if !flag(&element, IUIAutomationElement::CurrentIsOffscreen) {
                    score += 2;
                }
                if best.as_ref().is_none_or(|(known, _)| score > *known) {
                    *best = Some((score, element.clone()));
                }
            }
            search_control(walker, &element, control, depth + 1, nodes, best);
            child = unsafe { walker.GetNextSiblingElement(&element) };
        }
    }

    fn press(element: &IUIAutomationElement) -> Result<(), String> {
        if let Ok(invoke) = unsafe {
            element.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
        } {
            if unsafe { invoke.Invoke() }.is_ok() {
                return Ok(());
            }
        }
        if let Ok(select) = unsafe {
            element.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                UIA_SelectionItemPatternId,
            )
        } {
            if unsafe { select.Select() }.is_ok() {
                return Ok(());
            }
        }
        if let Ok(expand) = unsafe {
            element.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                UIA_ExpandCollapsePatternId,
            )
        } {
            if unsafe { expand.Expand() }.is_ok() {
                return Ok(());
            }
        }
        if let Ok(toggle) = unsafe {
            element.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
        } {
            if unsafe { toggle.Toggle() }.is_ok() {
                return Ok(());
            }
        }
        if let Ok(legacy) = unsafe {
            element.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
                UIA_LegacyIAccessiblePatternId,
            )
        } {
            if unsafe { legacy.DoDefaultAction() }.is_ok() {
                return Ok(());
            }
        }
        Err("This control cannot be pressed from here.".to_string())
    }

    pub(super) fn click_pattern(window: usize, control: &Control) -> Result<String, String> {
        let automation = automation()?;
        let root = root(&automation, window)?;
        let walker = walker(&automation)?;
        let element = find_control(&walker, &root, control)?;
        if flag(&element, IUIAutomationElement::CurrentIsPassword)
            || !flag(&element, IUIAutomationElement::CurrentIsEnabled)
            || flag(&element, IUIAutomationElement::CurrentIsOffscreen)
        {
            return Err("This control cannot be used in the background.".to_string());
        }
        if press(&element).is_ok() {
            return Ok(format!("Pressed \"{}\" in the background.", control.name));
        }
        Err("This control cannot be pressed in the background.".to_string())
    }

    fn field_candidates(
        walker: &IUIAutomationTreeWalker,
        parent: &IUIAutomationElement,
        depth: usize,
        nodes: &mut usize,
        out: &mut Vec<(IUIAutomationElement, String, String)>,
    ) {
        if depth > MAX_DEPTH || *nodes >= MAX_NODES || out.len() >= 8 {
            return;
        }
        let mut child = unsafe { walker.GetFirstChildElement(parent) };
        while let Ok(element) = child {
            *nodes += 1;
            if *nodes >= MAX_NODES || out.len() >= 8 {
                return;
            }
            if !flag(&element, IUIAutomationElement::CurrentIsPassword)
                && flag(&element, IUIAutomationElement::CurrentIsEnabled)
                && !flag(&element, IUIAutomationElement::CurrentIsOffscreen)
            {
                let kind = unsafe { element.CurrentControlType() }.unwrap_or(UIA_CONTROLTYPE_ID(0));
                if kind == UIA_EditControlTypeId
                    || kind == UIA_DocumentControlTypeId
                    || kind == UIA_ComboBoxControlTypeId
                {
                    if let Ok(value) = unsafe {
                        element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    } {
                        let read_only = unsafe { value.CurrentIsReadOnly() }
                            .map(|flag| flag.as_bool())
                            .unwrap_or(true);
                        if !read_only {
                            let current = unsafe { value.CurrentValue() }
                                .map(|text| text.to_string())
                                .unwrap_or_default();
                            out.push((element.clone(), name(&element), current));
                        }
                    }
                }
            }
            field_candidates(walker, &element, depth + 1, nodes, out);
            child = unsafe { walker.GetNextSiblingElement(&element) };
        }
    }

    pub(super) fn type_pattern(window: usize, text: &str) -> Result<String, String> {
        let automation = automation()?;
        if front(window) {
            let focused = unsafe { automation.GetFocusedElement() }
                .map_err(|_| "The focused field could not be read.".to_string())?;
            if flag(&focused, IUIAutomationElement::CurrentIsPassword) {
                return Err("The field in front is a password field.".to_string());
            }
            if let Ok(pattern) = unsafe {
                focused.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            } {
                let read_only = unsafe { pattern.CurrentIsReadOnly() }
                    .map(|flag| flag.as_bool())
                    .unwrap_or(true);
                let current = unsafe { pattern.CurrentValue() }
                    .map(|value| value.to_string())
                    .unwrap_or_default();
                if !read_only && current.trim().is_empty() {
                    unsafe { pattern.SetValue(&windows::core::BSTR::from(text)) }
                        .map_err(|error| format!("The field could not be filled: {error}"))?;
                    return Ok(typed(Some(text)));
                }
            }
            return Err("The focused field needs the normal typing path.".to_string());
        }
        let root = root(&automation, window)?;
        let walker = walker(&automation)?;
        let mut fields = Vec::new();
        let mut nodes = 0;
        field_candidates(&walker, &root, 0, &mut nodes, &mut fields);
        let mut empty: Vec<(IUIAutomationElement, String)> = fields
            .into_iter()
            .filter(|(_, _, current)| current.trim().is_empty())
            .map(|(element, label, _)| (element, label))
            .collect();
        if empty.is_empty() {
            return Err("No empty field is available in the background.".to_string());
        }
        let target = if empty.len() == 1 {
            empty.remove(0)
        } else if front(window) {
            let focused = unsafe { automation.GetFocusedElement() }.ok();
            empty
                .into_iter()
                .find(|(element, _)| {
                    focused.as_ref().is_some_and(|focused| {
                        unsafe { focused.GetRuntimeId() }
                            .ok()
                            .zip(unsafe { element.GetRuntimeId() }.ok())
                            .is_some_and(|(left, right)| left == right)
                    })
                })
                .ok_or_else(|| {
                    "More than one empty field is open; click the one to fill.".to_string()
                })?
        } else {
            return Err("More than one empty field is open; click the one to fill.".to_string());
        };
        let (element, label) = target;
        let pattern =
            unsafe { element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
                .map_err(|_| "The field cannot be filled in the background.".to_string())?;
        unsafe { pattern.SetValue(&windows::core::BSTR::from(text)) }
            .map_err(|error| format!("The field could not be filled: {error}"))?;
        let shown = if label.trim().is_empty() {
            "the empty field".to_string()
        } else {
            format!("\"{}\"", clip(&clean(&label), 60))
        };
        Ok(format!("Typed into {shown} in the background."))
    }

    fn control(element: &IUIAutomationElement, kind_id: UIA_CONTROLTYPE_ID) -> Option<Control> {
        let kind = kind_name(kind_id);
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

    pub(super) fn click(_window: usize, _control: &Control) -> Result<String, String> {
        Err("Pressing a control is Windows only for now.".to_string())
    }

    pub(super) fn click_pattern(_window: usize, _control: &Control) -> Result<String, String> {
        Err("Pressing a control in the background is Windows only for now.".to_string())
    }

    pub(super) fn type_pattern(_window: usize, _text: &str) -> Result<String, String> {
        Err("Typing in the background is Windows only for now.".to_string())
    }

    pub(super) fn scroll(_window: usize, _way: Way, _large: bool) -> Result<(), String> {
        Err("Scrolling a window is Windows only for now.".to_string())
    }

    pub(super) fn rect(_window: usize, _control: &Control) -> Result<Rect, String> {
        Err("Showing a control on screen is Windows only for now.".to_string())
    }

    pub(super) fn on_monitor(_x: i32, _y: i32) -> bool {
        true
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

    pub(super) fn editable(_window: usize) -> Result<bool, String> {
        Ok(false)
    }

    pub(super) fn focused_value(_window: usize) -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests;
