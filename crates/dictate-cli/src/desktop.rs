// SPDX-License-Identifier: AGPL-3.0-only

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const PENDING_FOR: Duration = Duration::from_secs(60);
const URL_LIMIT: usize = 500;
const WINDOW_LIMIT: usize = 14;
const SHORTCUTS_LIMIT: usize = 400;
const LAUNCH_WAIT: Duration = Duration::from_millis(4000);
const FOLDER_WAIT: Duration = Duration::from_millis(900);
const CLOSE_WAIT: Duration = Duration::from_millis(300);
const SHORTCUTS_TTL: Duration = Duration::from_secs(60);

type ShortcutList = Vec<(String, PathBuf)>;
static SHORTCUTS: Mutex<Option<(Instant, ShortcutList)>> = Mutex::new(None);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowInfo {
    pub handle: usize,
    pub app: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Launch {
    Program(String),
    Shortcut(PathBuf),
    Folder(PathBuf),
    Url(String),
    Mailto(String),
    Search(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedOpen {
    pub label: String,
    pub launch: Launch,
    pub mentions: Vec<String>,
}

pub struct OpenOutcome {
    pub message: String,
    pub window: Option<usize>,
}

const APPS: &[(&str, &[&str], &str)] = &[
    (
        "Notepad",
        &["notepad", "notas", "bloco de notas"],
        "notepad.exe",
    ),
    (
        "Calculator",
        &["calculator", "calc", "calculadora"],
        "calc.exe",
    ),
    ("Paint", &["paint", "mspaint"], "mspaint.exe"),
    (
        "File Explorer",
        &["file explorer", "explorer", "explorador", "ficheiros"],
        "explorer.exe",
    ),
    (
        "Settings",
        &[
            "settings",
            "configuracoes",
            "definicoes",
            "windows settings",
        ],
        "ms-settings:",
    ),
    (
        "Task Manager",
        &["task manager", "taskmgr", "gestor de tarefas"],
        "taskmgr.exe",
    ),
    (
        "Control Panel",
        &["control panel", "painel de controlo", "painel de controle"],
        "control.exe",
    ),
    (
        "Snipping Tool",
        &[
            "snipping tool",
            "snipping",
            "ferramenta de recorte",
            "recorte",
        ],
        "snippingtool.exe",
    ),
    ("Word", &["microsoft word", "word"], "winword.exe"),
    ("Excel", &["microsoft excel", "excel"], "excel.exe"),
    (
        "PowerPoint",
        &["microsoft powerpoint", "powerpoint", "power point"],
        "powerpnt.exe",
    ),
    ("Outlook", &["microsoft outlook", "outlook"], "outlook.exe"),
];

const FOLDERS: &[(&str, &str, &[&str])] = &[
    ("Home", "", &["home", "user folder", "pasta pessoal"]),
    ("Documents", "Documents", &["documents", "documentos"]),
    (
        "Downloads",
        "Downloads",
        &["downloads", "transferencias", "transferencias"],
    ),
    ("Desktop", "Desktop", &["desktop", "ambiente de trabalho"]),
    ("Pictures", "Pictures", &["pictures", "imagens", "fotos"]),
];

pub(crate) fn normalize(text: &str) -> String {
    let mut out = String::new();
    let mut spaced = false;
    for ch in text.trim().to_lowercase().chars() {
        let plain = match ch {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            '\\' | '/' | '_' | '-' | ':' | ',' | '.' | ';' => ' ',
            _ => ch,
        };
        if plain.is_whitespace() {
            if !out.is_empty() && !spaced {
                out.push(' ');
                spaced = true;
            }
        } else if plain.is_alphanumeric() || plain == '+' || plain == '@' {
            out.push(plain);
            spaced = false;
        }
    }
    out.trim().to_string()
}

pub(crate) fn search_url(query: &str) -> String {
    let mut out = String::from("https://www.google.com/search?q=");
    for byte in query.trim().as_bytes() {
        match *byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

pub(crate) fn has_phrase(text: &str, phrase: &str) -> bool {
    if phrase.is_empty() {
        return false;
    }
    for (start, _) in text.match_indices(phrase) {
        let before = text[..start]
            .chars()
            .next_back()
            .is_none_or(|ch| !ch.is_alphanumeric());
        let end = start + phrase.len();
        let after = text[end..]
            .chars()
            .next()
            .is_none_or(|ch| !ch.is_alphanumeric());
        if before && after {
            return true;
        }
    }
    false
}

pub(crate) fn negated(request: &str) -> bool {
    const NEGATIONS: &[&str] = &["nao", "nunca", "jamais", "never", "not", "dont", "doesnt"];
    const DISCOURSE: &[&str] = &[
        "sei", "sabes", "sabe", "estas", "esta", "estao", "estamos", "vi", "vejo", "percebi",
        "entendi", "sure", "know",
    ];
    let lower = request
        .to_lowercase()
        .replace(" mas ", ", ")
        .replace(" but ", ", ");
    lower
        .split(['.', '!', '?', ';', ',', '\n'])
        .map(normalize)
        .any(|clause| {
            let words: Vec<&str> = clause.split(' ').filter(|word| !word.is_empty()).collect();
            if words.len() < 2 {
                return false;
            }
            let Some(position) = words.iter().position(|word| NEGATIONS.contains(word)) else {
                return false;
            };
            let next = words.get(position + 1).copied().unwrap_or("");
            !DISCOURSE.contains(&next)
        })
}

fn mentions(prepared: &PreparedOpen, request: &str) -> bool {
    let text = normalize(request);
    prepared.mentions.iter().any(|mention| {
        let needle = normalize(mention);
        needle.chars().count() >= 3 && has_phrase(&text, &needle)
    })
}

pub fn approved(prepared: &PreparedOpen, request: &str) -> bool {
    !negated(request) && mentions(prepared, request)
}

mod urls;
pub(crate) use urls::*;

mod apps;
use apps::*;

fn checked_app_name(app: &str) -> Result<String, String> {
    let name = app.trim();
    if name.is_empty() {
        return Err("open needs an app name after app.".to_string());
    }
    if name.chars().count() > 60 {
        return Err("That app name is too long.".to_string());
    }
    if name
        .chars()
        .any(|ch| ch.is_control() || ch == '/' || ch == '\\')
    {
        return Err("Use the name of an app, not a path.".to_string());
    }
    Ok(name.to_string())
}

pub fn names_app(wanted: &str) -> bool {
    let needle = normalize(wanted);
    if needle.is_empty() {
        return false;
    }
    APPS.iter().any(|(label, aliases, _)| {
        needle == normalize(label)
            || aliases.iter().any(|alias| {
                let alias = normalize(alias);
                alias == needle || has_phrase(&alias, &needle)
            })
    })
}

pub fn prepare_open(
    app: Option<&str>,
    url: Option<&str>,
    folder: Option<&str>,
) -> Result<PreparedOpen, String> {
    let given =
        usize::from(app.is_some()) + usize::from(url.is_some()) + usize::from(folder.is_some());
    if given != 1 {
        return Err("open needs exactly one of app, url or folder.".to_string());
    }
    if let Some(app) = app {
        if let Some(url) = bare_url(app) {
            return Ok(prepared_url(url));
        }
        let name = checked_app_name(app)?;
        let wanted = normalize(&name);
        if let Some((label, aliases, program)) = APPS.iter().find(|(label, aliases, _)| {
            has_phrase(&wanted, &normalize(label))
                || aliases
                    .iter()
                    .any(|alias| has_phrase(&wanted, &normalize(alias)))
        }) {
            let mut names: Vec<String> = aliases
                .iter()
                .map(|alias| alias.to_string())
                .chain(std::iter::once(label.to_string()))
                .collect();
            names.push(name);
            return Ok(PreparedOpen {
                label: label.to_string(),
                launch: Launch::Program(program.to_string()),
                mentions: names,
            });
        }
        let mut entries = start_menu_shortcuts();
        entries.sort_by_key(|a| a.0.to_lowercase());
        if let Some((stem, path)) = pick_shortcut(&entries, &name)? {
            return Ok(PreparedOpen {
                label: stem.clone(),
                launch: Launch::Shortcut(path),
                mentions: vec![stem, name],
            });
        }
        return Ok(PreparedOpen {
            label: name.clone(),
            launch: Launch::Search(name.clone()),
            mentions: vec![name],
        });
    }
    if let Some(url) = url {
        let url = checked_url(url)?;
        return Ok(prepared_url(url));
    }
    let folder = folder.unwrap_or("");
    let home = folder_home()?;
    let (name, label, path) = folder_target(folder, &home)?;
    let given = normalize(folder);
    let aliases = FOLDERS
        .iter()
        .find(|(row, _, _)| *row == name)
        .map(|(_, _, aliases)| aliases.join(" "))
        .unwrap_or_default();
    Ok(PreparedOpen {
        label,
        launch: Launch::Folder(path),
        mentions: vec![name, given, aliases],
    })
}

fn search_terms(url: &str) -> Vec<String> {
    let Some((_, rest)) = url.split_once("?q=") else {
        return Vec::new();
    };
    let query = rest.split('&').next().unwrap_or("");
    let bytes = query.as_bytes();
    let mut decoded: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'+' {
            decoded.push(b' ');
            index += 1;
        } else if bytes[index] == b'%' && index + 2 < bytes.len() {
            let pair = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
            match u8::from_str_radix(pair, 16) {
                Ok(byte) => {
                    decoded.push(byte);
                    index += 3;
                }
                Err(_) => {
                    decoded.push(bytes[index]);
                    index += 1;
                }
            }
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&decoded)
        .split_whitespace()
        .map(|word| {
            word.trim_matches(|ch: char| !ch.is_alphanumeric())
                .to_string()
        })
        .filter(|word| word.chars().count() >= 3)
        .collect()
}

struct PendingOpen {
    prepared: PreparedOpen,
    at: Instant,
}

struct PendingClose {
    window: usize,
    label: String,
    at: Instant,
}

enum Pending {
    Open(PendingOpen),
    Close(PendingClose),
}

static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

pub fn pending() -> bool {
    PENDING.lock().map(|slot| slot.is_some()).unwrap_or(false)
}

pub fn forget() {
    if let Ok(mut slot) = PENDING.lock() {
        *slot = None;
    }
}

fn stash_open(prepared: &PreparedOpen) {
    forget();
    crate::pc::forget();
    crate::screen::forget();
    if let Ok(mut slot) = PENDING.lock() {
        *slot = Some(Pending::Open(PendingOpen {
            prepared: prepared.clone(),
            at: Instant::now(),
        }));
    }
}

pub fn ask_open(prepared: &PreparedOpen) -> String {
    stash_open(prepared);
    format!("Open {}?", prepared.label)
}

/// Asks before opening a web address or mail draft that carries something
/// that looks like a password, key or token.
pub fn ask_open_secret(prepared: &PreparedOpen) -> String {
    stash_open(prepared);
    format!(
        "This web address or draft looks like it carries a password, key or token. Open {} anyway?",
        prepared.label
    )
}

pub fn ask_close(window: usize, label: &str) -> String {
    forget();
    crate::pc::forget();
    crate::screen::forget();
    if let Ok(mut slot) = PENDING.lock() {
        *slot = Some(Pending::Close(PendingClose {
            window,
            label: label.to_string(),
            at: Instant::now(),
        }));
    }
    format!("Close {label}?")
}

pub fn approved_close(request: &str, target: Option<&str>) -> bool {
    let text = normalize(request);
    let closes = [
        "close", "fecha", "fechar", "feche", "quit", "exit", "sair", "encerra",
    ];
    if !closes.iter().any(|cue| has_phrase(&text, &normalize(cue))) {
        return false;
    }
    if negated(request) {
        return false;
    }
    let Some(target) = target else {
        return true;
    };
    let needle = normalize(target);
    if needle.is_empty() || has_phrase(&text, &needle) {
        return true;
    }
    for (label, aliases, _) in APPS {
        let hit = normalize(label) == needle
            || aliases.iter().any(|alias| {
                let alias = normalize(alias);
                alias == needle || has_phrase(&alias, &needle) || has_phrase(&needle, &alias)
            });
        if hit
            && (has_phrase(&text, &normalize(label))
                || aliases
                    .iter()
                    .any(|alias| has_phrase(&text, &normalize(alias))))
        {
            return true;
        }
    }
    [
        "this", "it", "window", "janela", "isto", "esta", "este", "atual", "current",
    ]
    .iter()
    .any(|word| has_phrase(&text, word))
}

pub fn decline_open() -> Option<String> {
    PENDING
        .lock()
        .ok()
        .and_then(|mut slot| slot.take())
        .map(|pending| match pending {
            Pending::Open(open) => {
                crate::activity::record("open", &open.prepared.label, "Declined.", false);
                "Nothing was opened.".to_string()
            }
            Pending::Close(close) => {
                crate::activity::record("close", &close.label, "Declined.", false);
                "Nothing was closed.".to_string()
            }
        })
}

pub fn confirm_remaining() -> Option<u64> {
    let slot = PENDING.lock().ok()?;
    let at = match slot.as_ref()? {
        Pending::Open(open) => open.at,
        Pending::Close(close) => close.at,
    };
    let left = PENDING_FOR.checked_sub(at.elapsed())?;
    Some(left.as_secs_f64().ceil() as u64)
}

pub fn confirm_open() -> Result<String, String> {
    let pending = PENDING
        .lock()
        .ok()
        .and_then(|mut slot| slot.take())
        .ok_or_else(|| "There is nothing waiting for a confirmation.".to_string())?;
    let at = match &pending {
        Pending::Open(open) => open.at,
        Pending::Close(close) => close.at,
    };
    if at.elapsed() > PENDING_FOR {
        return Err(format!(
            "The confirmation expired after {} s, so nothing was done. Ask again to try it.",
            PENDING_FOR.as_secs()
        ));
    }
    if !crate::screen::allowed() {
        return Err(crate::screen::OFF.to_string());
    }
    match pending {
        Pending::Open(open) => {
            let target = open.prepared.label.clone();
            let outcome = perform(&open.prepared).map(|outcome| outcome.message);
            match &outcome {
                Ok(done) => crate::activity::record("open", &target, done, true),
                Err(error) => crate::activity::record("open", &target, error, false),
            }
            outcome
        }
        Pending::Close(pending) => {
            let outcome = close(pending.window, &pending.label);
            match &outcome {
                Ok(done) => crate::activity::record("close", &pending.label, done, true),
                Err(error) => crate::activity::record("close", &pending.label, error, false),
            }
            outcome
        }
    }
}

pub fn close(window: usize, label: &str) -> Result<String, String> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{IsWindow, PostMessageW, WM_CLOSE};
        if window == 0 {
            return Err("There is no window to close.".to_string());
        }
        let hwnd = HWND(window as *mut core::ffi::c_void);
        unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) }
            .map_err(|error| format!("Windows did not let Murmur close that window: {error}"))?;
        let deadline = Instant::now() + CLOSE_WAIT;
        while Instant::now() < deadline {
            if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
                return Ok(format!("Closed {label}."));
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        Ok(format!("Asked {label} to close."))
    }
    #[cfg(not(windows))]
    {
        let _ = (window, label);
        Err("Closing windows is Windows only for now.".to_string())
    }
}

pub fn windows_text(list: &[WindowInfo], max: usize) -> String {
    if list.is_empty() {
        return "No other windows are open.".to_string();
    }
    let mut lines = vec!["Open windows:".to_string()];
    for window in list.iter().take(max) {
        if window.app.is_empty() {
            lines.push(format!("- {}", window.title));
        } else if window.title.eq_ignore_ascii_case(&window.app) {
            lines.push(format!("- {}", window.app));
        } else {
            lines.push(format!("- {}: {}", window.app, window.title));
        }
    }
    if list.len() > max {
        lines.push(format!("({} more)", list.len() - max));
    }
    lines.join("\n")
}

pub fn pick_window(list: &[WindowInfo], wanted: &str) -> Result<WindowInfo, String> {
    let needle = normalize(wanted);
    if needle.is_empty() {
        return Err("focus_window needs the name or title of a window.".to_string());
    }
    let exact: Vec<&WindowInfo> = list
        .iter()
        .filter(|window| normalize(&window.title) == needle || normalize(&window.app) == needle)
        .collect();
    if exact.len() == 1 {
        return Ok(exact[0].clone());
    }
    let partial: Vec<&WindowInfo> = list
        .iter()
        .filter(|window| {
            has_phrase(&normalize(&window.title), &needle)
                || has_phrase(&normalize(&window.app), &needle)
        })
        .collect();
    if exact.is_empty() && partial.len() == 1 {
        return Ok(partial[0].clone());
    }
    let found: Vec<&WindowInfo> = if exact.len() > 1 {
        let titled: Vec<&WindowInfo> = exact
            .iter()
            .copied()
            .filter(|window| normalize(&window.title) == needle)
            .collect();
        if titled.is_empty() {
            exact
        } else {
            titled
        }
    } else {
        partial.clone()
    };
    if found.len() == 1 {
        return Ok(found[0].clone());
    }
    if found.is_empty() {
        return Err(format!(
            "No open window matches \"{wanted}\". Use list_windows to see the open windows, or open to start the app."
        ));
    }
    let names: Vec<String> = found
        .iter()
        .take(3)
        .map(|window| format!("{}: {}", window.app, window.title))
        .collect();
    Err(format!(
        "More than one window matches \"{wanted}\": {}. Use the full title.",
        names.join("; ")
    ))
}

pub fn pick_close_window(list: &[WindowInfo], wanted: &str) -> Result<WindowInfo, String> {
    let needle = normalize(wanted);
    if needle.is_empty() {
        return pick_window(list, wanted);
    }
    if needle
        .split(' ')
        .any(|word| ["aba", "abas", "tab", "tabs", "separador", "separadores"].contains(&word))
    {
        return Err(
            "Murmur cannot close a single tab. Close the whole window by its app name, or close the tab yourself."
                .to_string(),
        );
    }
    if ["browser", "navegador"].contains(&needle.as_str()) {
        let browsers: Vec<&WindowInfo> = list
            .iter()
            .filter(|window| browser_app(&window.app))
            .collect();
        if browsers.len() == 1 {
            return Ok(browsers[0].clone());
        }
        if browsers.is_empty() {
            return Err("No browser window is open.".to_string());
        }
        let names: Vec<String> = browsers
            .iter()
            .take(3)
            .map(|window| format!("{}: {}", window.app, window.title))
            .collect();
        return Err(format!(
            "More than one browser window is open: {}. Use the app name.",
            names.join("; ")
        ));
    }
    let direct = |window: &WindowInfo| {
        let title = normalize(&window.title);
        let app = normalize(&window.app);
        title == needle || app == needle || has_phrase(&title, &needle) || has_phrase(&app, &needle)
    };
    if let Some(found) = list
        .iter()
        .find(|window| normalize(&window.title) == needle || normalize(&window.app) == needle)
    {
        return Ok(found.clone());
    }
    if let Some(found) = list.iter().find(|window| direct(window)) {
        return Ok(found.clone());
    }
    if let Some((_label, aliases, _)) = APPS.iter().find(|(label, aliases, _)| {
        let name = normalize(label);
        name == needle
            || has_phrase(&name, &needle)
            || has_phrase(&needle, &name)
            || aliases.iter().any(|alias| {
                let alias = normalize(alias);
                alias == needle || has_phrase(&alias, &needle) || has_phrase(&needle, &alias)
            })
    }) {
        for alias in *aliases {
            let alias = normalize(alias);
            if let Some(found) = list.iter().find(|window| {
                has_phrase(&normalize(&window.title), &alias)
                    || has_phrase(&normalize(&window.app), &alias)
            }) {
                return Ok(found.clone());
            }
        }
    }
    pick_window(list, wanted)
}

pub fn focus(handle: usize) -> Result<String, String> {
    let list = list()?;
    let window = list
        .iter()
        .find(|window| window.handle == handle)
        .ok_or_else(|| "That window is not open any more.".to_string())?;
    crate::insert::focus_window(handle)?;
    Ok(if window.app.is_empty() {
        format!("Switched to \"{}\".", window.title)
    } else {
        format!("Switched to {}: {}.", window.app, window.title)
    })
}

pub(crate) fn browser_app(app: &str) -> bool {
    let named = app.to_ascii_lowercase();
    [
        "chrome", "msedge", "edge", "firefox", "brave", "opera", "vivaldi", "arc", "browser",
    ]
    .iter()
    .any(|name| named == *name || (name.len() >= 5 && named.contains(name)))
}

fn explorer_app(app: &str) -> bool {
    app.eq_ignore_ascii_case("explorer")
}

pub fn perform(prepared: &PreparedOpen) -> Result<OpenOutcome, String> {
    let before = list().unwrap_or_default();
    let before_front = front_handle();
    let front_window = before.iter().find(|window| window.handle == before_front);
    let browser_front = front_window.is_some_and(|window| browser_app(&window.app));
    let explorer_front = front_window.is_some_and(|window| explorer_app(&window.app));
    launch(&prepared.launch)?;
    if matches!(prepared.launch, Launch::Mailto(_)) {
        return Ok(OpenOutcome {
            message: opened_message(prepared),
            window: None,
        });
    }
    if matches!(prepared.launch, Launch::Url(_)) && browser_front {
        let old_title = front_window.map(|window| window.title.clone());
        let deadline = Instant::now() + Duration::from_millis(900);
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(40));
            let now = list().unwrap_or_default();
            let title = now
                .iter()
                .find(|window| window.handle == before_front)
                .map(|window| window.title.clone());
            if title != old_title {
                break;
            }
        }
        return Ok(OpenOutcome {
            message: opened_message(prepared),
            window: Some(before_front),
        });
    }
    let wait = match prepared.launch {
        Launch::Search(_) => LAUNCH_WAIT + Duration::from_millis(2600),
        Launch::Folder(_) if explorer_front => FOLDER_WAIT,
        _ => LAUNCH_WAIT,
    };
    let deadline = Instant::now() + wait;
    let mut now: Vec<WindowInfo> = Vec::new();
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(25));
        now = list().unwrap_or_default();
        if let Some(fresh) = now
            .iter()
            .find(|window| !before.iter().any(|old| old.handle == window.handle))
        {
            let _ = crate::insert::focus_window(fresh.handle);
            let message = if matches!(prepared.launch, Launch::Search(_)) && browser_app(&fresh.app)
            {
                format!(
                    "Windows Search opened a browser window for {}. Check that it is the right app.",
                    prepared.label
                )
            } else {
                opened_message(prepared)
            };
            return Ok(OpenOutcome {
                message,
                window: Some(fresh.handle),
            });
        }
        let front = front_handle();
        if front != 0 && front != before_front {
            if let Some(window) = now.iter().find(|window| window.handle == front) {
                return Ok(OpenOutcome {
                    message: opened_message(prepared),
                    window: Some(window.handle),
                });
            }
        }
    }
    if matches!(prepared.launch, Launch::Folder(_)) && explorer_front && before_front != 0 {
        return Ok(OpenOutcome {
            message: opened_message(prepared),
            window: Some(before_front),
        });
    }
    if matches!(prepared.launch, Launch::Url(_)) {
        let front = front_handle();
        if front != 0
            && now
                .iter()
                .any(|window| window.handle == front && browser_app(&window.app))
        {
            return Ok(OpenOutcome {
                message: opened_message(prepared),
                window: Some(front),
            });
        }
    }
    if matches!(
        prepared.launch,
        Launch::Program(_) | Launch::Shortcut(_) | Launch::Search(_)
    ) {
        now = list().unwrap_or_default();
        let front = front_handle();
        if let Some(window) = now
            .iter()
            .find(|window| window.handle == front && same_app_window(prepared, window))
        {
            return Ok(OpenOutcome {
                message: opened_message(prepared),
                window: Some(window.handle),
            });
        }
    }
    Err(match prepared.launch {
        Launch::Url(_) => format!("The browser did not open {}.", prepared.label),
        Launch::Search(_) => format!("Windows Search did not open {}.", prepared.label),
        _ => format!(
            "{} did not open. Check that it is installed and try again.",
            prepared.label
        ),
    })
}

fn opened_message(prepared: &PreparedOpen) -> String {
    match prepared.launch {
        Launch::Url(_) => format!("Opened {} in the browser.", prepared.label),
        Launch::Mailto(_) => "Started an email draft in the default mail app.".to_string(),
        Launch::Search(_) => format!("Opened {} from Windows Search.", prepared.label),
        _ => format!("Opened {}.", prepared.label),
    }
}

fn same_app_window(prepared: &PreparedOpen, window: &WindowInfo) -> bool {
    if matches!(
        prepared.launch,
        Launch::Url(_) | Launch::Folder(_) | Launch::Mailto(_)
    ) {
        return false;
    }
    let label = normalize(&prepared.label);
    if label.is_empty() {
        return false;
    }
    let app = normalize(&window.app);
    let title = normalize(&window.title);
    app == label || title == label || has_phrase(&title, &label)
}

mod platform;
pub use platform::list;
use platform::*;

#[cfg(test)]
mod tests;
