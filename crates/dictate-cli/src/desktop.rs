// SPDX-License-Identifier: AGPL-3.0-only

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const PENDING_FOR: Duration = Duration::from_secs(60);
const URL_LIMIT: usize = 500;
const WINDOW_LIMIT: usize = 14;
const SHORTCUTS_LIMIT: usize = 400;
const LAUNCH_WAIT: Duration = Duration::from_millis(1800);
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
    normalize(request)
        .split(' ')
        .any(|word| ["nao", "nunca", "jamais", "never", "not", "dont", "doesnt"].contains(&word))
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

fn checked_url(input: &str) -> Result<String, String> {
    let url = input.trim();
    if url.is_empty() {
        return Err("open needs a web address after url.".to_string());
    }
    if url.chars().count() > URL_LIMIT {
        return Err("That web address is too long.".to_string());
    }
    if url.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return Err("A web address cannot contain spaces or line breaks.".to_string());
    }
    let lower = url.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .ok_or_else(|| {
            "Use a full web address that starts with https:// or http://.".to_string()
        })?;
    let host = rest.split('/').next().unwrap_or("");
    let host = host.split(':').next().unwrap_or("");
    if host.is_empty()
        || host.len() > 253
        || !host.contains('.')
        || host.starts_with('.')
        || host.ends_with('.')
        || host.starts_with('-')
        || host.ends_with('-')
        || host.contains('@')
        || !host
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-')
    {
        return Err(format!("\"{url}\" is not a web address Murmur can open."));
    }
    Ok(url.to_string())
}

fn folder_home() -> Result<PathBuf, String> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .ok_or_else(|| "The home folder could not be found.".to_string())
}

fn folder_target(folder: &str, home: &Path) -> Result<(String, String, PathBuf), String> {
    let wanted = normalize(folder);
    if wanted.is_empty() {
        return Err("open needs a folder name after folder.".to_string());
    }
    let row = FOLDERS
        .iter()
        .find(|(name, _, aliases)| {
            has_phrase(&wanted, &normalize(name))
                || aliases
                    .iter()
                    .any(|alias| has_phrase(&wanted, &normalize(alias)))
        })
        .ok_or_else(|| {
            "That folder is not on the list. Use home, documents, downloads, desktop or pictures."
                .to_string()
        })?;
    let path = if row.1.is_empty() {
        home.to_path_buf()
    } else {
        home.join(row.1)
    };
    if !path.is_dir() {
        return Err(format!(
            "The {} folder was not found on this computer.",
            row.0
        ));
    }
    let label = if row.0 == "Home" {
        "your home folder".to_string()
    } else {
        format!("the {} folder", row.0)
    };
    Ok((row.0.to_string(), label, path))
}

fn bad_shortcut(name: &str) -> bool {
    let folded = normalize(name);
    [
        "uninstall",
        "desinstalar",
        "readme",
        "help",
        "ajuda",
        "website",
        "documentation",
        "manual",
    ]
    .iter()
    .any(|word| has_phrase(&folded, word))
}

fn pick_shortcut(
    entries: &[(String, PathBuf)],
    wanted: &str,
) -> Result<Option<(String, PathBuf)>, String> {
    let needle = normalize(wanted);
    if needle.is_empty() {
        return Ok(None);
    }
    let exact: Vec<&(String, PathBuf)> = entries
        .iter()
        .filter(|(name, _)| normalize(name) == needle)
        .collect();
    if exact.len() == 1 {
        return Ok(Some(exact[0].clone()));
    }
    let mut matches: Vec<&(String, PathBuf)> = entries
        .iter()
        .filter(|(name, _)| has_phrase(&normalize(name), &needle))
        .collect();
    matches.sort_by(|a, b| a.0.cmp(&b.0));
    matches.dedup_by(|a, b| normalize(&a.0) == normalize(&b.0));
    if matches.is_empty() {
        return Ok(None);
    }
    if matches.len() == 1 {
        return Ok(Some(matches[0].clone()));
    }
    let names: Vec<String> = matches
        .iter()
        .take(4)
        .map(|(name, _)| name.clone())
        .collect();
    Err(format!(
        "More than one installed app matches \"{wanted}\": {}. Use a fuller name.",
        names.join(", ")
    ))
}

fn find_shortcuts(dir: &Path, depth: usize, out: &mut Vec<(String, PathBuf)>) {
    if depth > 3 || out.len() >= SHORTCUTS_LIMIT {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= SHORTCUTS_LIMIT {
            return;
        }
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|part| part.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            find_shortcuts(&path, depth + 1, out);
            continue;
        }
        if !path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
        {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|part| part.to_str()) else {
            continue;
        };
        let stem = stem.trim();
        if stem.is_empty() || bad_shortcut(stem) {
            continue;
        }
        out.push((stem.to_string(), path));
    }
}

fn start_menu_shortcuts() -> Vec<(String, PathBuf)> {
    if let Ok(slot) = SHORTCUTS.lock() {
        if let Some((seen, entries)) = slot.as_ref() {
            if seen.elapsed() < SHORTCUTS_TTL {
                return entries.clone();
            }
        }
    }
    let mut out = Vec::new();
    for root in ["APPDATA", "PROGRAMDATA"] {
        let Some(base) = std::env::var_os(root) else {
            continue;
        };
        let programs = PathBuf::from(base)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs");
        find_shortcuts(&programs, 0, &mut out);
    }
    local_programs(&mut out);
    steam_programs(&mut out);
    out.sort_by_key(|entry| entry.0.to_lowercase());
    if let Ok(mut slot) = SHORTCUTS.lock() {
        *slot = Some((Instant::now(), out.clone()));
    }
    out
}

fn push_program(out: &mut Vec<(String, PathBuf)>, name: &str, path: PathBuf) {
    let name = name.trim();
    if name.is_empty() || bad_shortcut(name) || out.len() >= SHORTCUTS_LIMIT {
        return;
    }
    if out
        .iter()
        .any(|(existing, _)| normalize(existing) == normalize(name))
    {
        return;
    }
    out.push((name.to_string(), path));
}

fn find_exes(dir: &Path, depth: usize, out: &mut Vec<(String, PathBuf)>, plain: bool) {
    if depth > 3 || out.len() >= SHORTCUTS_LIMIT {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= SHORTCUTS_LIMIT {
            return;
        }
        let path = entry.path();
        if path.is_dir() {
            if !plain {
                find_exes(&path, depth + 1, out, plain);
            }
            continue;
        }
        if !path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|part| part.to_str()) else {
            continue;
        };
        let stem = stem.to_string();
        push_program(out, &stem, path);
    }
}

fn local_programs(out: &mut Vec<(String, PathBuf)>) {
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let programs = PathBuf::from(base).join("Programs");
    let Ok(entries) = std::fs::read_dir(&programs) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            find_exes(&path, 1, out, true);
        }
    }
}

fn steam_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for variable in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
        let Some(base) = std::env::var_os(variable) else {
            continue;
        };
        let root = PathBuf::from(base).join("Steam");
        if root.is_dir() && !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}

fn steam_libraries(root: &Path) -> Vec<PathBuf> {
    let mut libraries = vec![root.to_path_buf()];
    let manifest = root.join("steamapps").join("libraryfolders.vdf");
    let Ok(text) = std::fs::read_to_string(manifest) else {
        return libraries;
    };
    for line in text.lines() {
        let Some((_, value)) = line.split_once("\"path\"") else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        if value.is_empty() {
            continue;
        }
        let library = PathBuf::from(value);
        if library.is_dir() && !libraries.contains(&library) {
            libraries.push(library);
        }
    }
    libraries
}

fn game_exe(folder: &str, exes: &[(String, PathBuf)]) -> Option<PathBuf> {
    let wanted = normalize(folder);
    for (stem, path) in exes {
        if normalize(stem) == wanted {
            return Some(path.clone());
        }
    }
    if exes.len() == 1 {
        return exes.first().map(|(_, path)| path.clone());
    }
    None
}

fn steam_app_ids(library: &Path) -> Vec<(String, String)> {
    let mut ids = Vec::new();
    let apps = library.join("steamapps");
    let Ok(entries) = std::fs::read_dir(&apps) else {
        return ids;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|part| part.to_str()) else {
            continue;
        };
        if !name.starts_with("appmanifest_")
            || path.extension().and_then(|ext| ext.to_str()) != Some("acf")
        {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let field = |key: &str| {
            text.lines()
                .find_map(|line| line.split_once(key))
                .map(|(_, value)| value.trim().trim_matches('"').to_string())
        };
        let (Some(appid), Some(folder)) = (field("\"appid\""), field("\"installdir\"")) else {
            continue;
        };
        if !appid.is_empty() && !folder.is_empty() && appid.chars().all(|ch| ch.is_ascii_digit()) {
            ids.push((folder, appid));
        }
    }
    ids
}

fn steam_programs(out: &mut Vec<(String, PathBuf)>) {
    for root in steam_roots() {
        push_program(out, "Steam", root.join("steam.exe"));
        for library in steam_libraries(&root) {
            let app_ids = steam_app_ids(&library);
            let common = library.join("steamapps").join("common");
            let Ok(entries) = std::fs::read_dir(&common) else {
                continue;
            };
            for entry in entries.flatten() {
                let game = entry.path();
                if !game.is_dir() {
                    continue;
                }
                let Some(folder) = game.file_name().and_then(|part| part.to_str()) else {
                    continue;
                };
                let mut exes = Vec::new();
                find_exes(&game, 0, &mut exes, false);
                if let Some((_, appid)) = app_ids
                    .iter()
                    .find(|(installed, _)| normalize(installed) == normalize(folder))
                {
                    push_program(
                        out,
                        folder,
                        PathBuf::from(format!("steam://rungameid/{appid}")),
                    );
                } else if let Some(path) = game_exe(folder, &exes) {
                    push_program(out, folder, path);
                }
                for (stem, path) in &exes {
                    push_program(out, stem, path.clone());
                }
            }
        }
    }
}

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
        let lower = url.to_ascii_lowercase();
        let host = lower
            .split("://")
            .nth(1)
            .unwrap_or("")
            .split('/')
            .next()
            .unwrap_or("")
            .split(':')
            .next()
            .unwrap_or("")
            .to_string();
        let mut names = vec![url.clone(), host.clone()];
        let plain = host.strip_prefix("www.").unwrap_or(&host);
        if plain != host {
            names.push(plain.to_string());
        }
        if let Some(label) = plain.split('.').next() {
            if label != plain && label.chars().count() >= 3 {
                names.push(label.to_string());
            }
        }
        return Ok(PreparedOpen {
            label: url.clone(),
            launch: Launch::Url(url),
            mentions: names,
        });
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

pub fn ask_open(prepared: &PreparedOpen) -> String {
    forget();
    crate::pc::forget();
    crate::screen::forget();
    if let Ok(mut slot) = PENDING.lock() {
        *slot = Some(Pending::Open(PendingOpen {
            prepared: prepared.clone(),
            at: Instant::now(),
        }));
    }
    format!("Open {}?", prepared.label)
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
        return Err("The confirmation expired. Ask again.".to_string());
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

fn browser_app(app: &str) -> bool {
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
    Ok(OpenOutcome {
        message: format!(
            "{} The window did not show up yet; use list_windows to check.",
            opened_message(prepared)
        ),
        window: None,
    })
}

fn opened_message(prepared: &PreparedOpen) -> String {
    match prepared.launch {
        Launch::Url(_) => format!("Opened {} in the browser.", prepared.label),
        Launch::Search(_) => format!("Opened {} from Windows Search.", prepared.label),
        _ => format!("Opened {}.", prepared.label),
    }
}

#[cfg(not(windows))]
fn launch(_launch: &Launch) -> Result<(), String> {
    Err("Opening apps is Windows only for now.".to_string())
}

#[cfg(not(windows))]
fn front_handle() -> usize {
    0
}

#[cfg(not(windows))]
pub fn list() -> Result<Vec<WindowInfo>, String> {
    Err("Looking at other windows is Windows only for now.".to_string())
}

#[cfg(windows)]
fn launch(target: &Launch) -> Result<(), String> {
    if let Launch::Search(name) = target {
        return crate::insert::search_launch(name);
    }
    let command = match target {
        Launch::Program(program) => program.clone(),
        Launch::Shortcut(path) | Launch::Folder(path) => path.to_string_lossy().to_string(),
        Launch::Url(url) => url.clone(),
        Launch::Search(_) => return Err("The app name could not be searched.".to_string()),
    };
    shell_open(&command)
}

#[cfg(windows)]
fn shell_open(command: &str) -> Result<(), String> {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = HSTRING::from(command);
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &wide,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = result.0 as isize;
    if code <= 32 {
        return Err(format!(
            "Windows could not open that (error {code}). It may not be installed."
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn front_handle() -> usize {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    unsafe { GetForegroundWindow().0 as usize }
}

#[cfg(windows)]
#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmGetWindowAttribute(
        hwnd: windows::Win32::Foundation::HWND,
        attribute: u32,
        value: *mut core::ffi::c_void,
        size: u32,
    ) -> i32;
}

#[cfg(windows)]
fn window_list() -> Vec<WindowInfo> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsWindowVisible, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
    };
    unsafe extern "system" fn each(hwnd: HWND, param: LPARAM) -> BOOL {
        let out = &mut *(param.0 as *mut Vec<HWND>);
        if IsWindowVisible(hwnd).as_bool() {
            out.push(hwnd);
        }
        BOOL(1)
    }
    let mut handles: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(each), LPARAM((&raw mut handles) as isize)) };
    let mine = std::process::id();
    let mut out = Vec::new();
    for hwnd in handles {
        if out.len() >= WINDOW_LIMIT {
            break;
        }
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == 0 || pid == mine {
            continue;
        }
        let style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
        if style & WS_EX_TOOLWINDOW.0 != 0 {
            continue;
        }
        let mut cloaked = 0u32;
        let cloaked_result = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                14,
                (&raw mut cloaked).cast::<core::ffi::c_void>(),
                std::mem::size_of::<u32>() as u32,
            )
        };
        if cloaked_result == 0 && cloaked != 0 {
            continue;
        }
        let length = unsafe { GetWindowTextLengthW(hwnd) };
        if length <= 0 {
            continue;
        }
        let mut buffer = vec![0u16; length as usize + 1];
        let copied = unsafe { GetWindowTextW(hwnd, &mut buffer) };
        if copied <= 0 {
            continue;
        }
        let title = String::from_utf16_lossy(&buffer[..copied as usize])
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let app = crate::insert::app_name_of(pid).unwrap_or_else(|| "window".to_string());
        if [
            "dictate-app",
            "dictate",
            "murmur",
            "textinputhost",
            "shellexperiencehost",
            "startmenuexperiencehost",
            "searchapp",
            "searchhost",
            "lockapp",
            "peopleexperiencehost",
        ]
        .iter()
        .any(|own| app.eq_ignore_ascii_case(own))
            || ["Program Manager", "Windows Input Experience"]
                .iter()
                .any(|noise| title.eq_ignore_ascii_case(noise))
        {
            continue;
        }
        out.push(WindowInfo {
            handle: hwnd.0 as usize,
            app,
            title,
        });
    }
    out
}

#[cfg(windows)]
pub fn list() -> Result<Vec<WindowInfo>, String> {
    Ok(window_list())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(handle: usize, app: &str, title: &str) -> WindowInfo {
        WindowInfo {
            handle,
            app: app.to_string(),
            title: title.to_string(),
        }
    }

    #[test]
    fn web_addresses_need_http_and_a_real_host() {
        assert_eq!(
            checked_url(" https://example.com/a?b=1 ").unwrap(),
            "https://example.com/a?b=1"
        );
        assert!(checked_url("http://localhost:3000").is_err());
        assert!(checked_url("example.com").is_err());
        assert!(checked_url("file:///C:/Windows").is_err());
        assert!(checked_url("javascript:alert(1)").is_err());
        assert!(checked_url("https://user@example.com").is_err());
        assert!(checked_url("https://exa mple.com").is_err());
        assert!(checked_url("https://example.com\nmore").is_err());
    }

    #[test]
    fn known_apps_are_recognized_by_their_names_and_aliases() {
        let exes = vec![
            (
                "crashpad_handler".to_string(),
                PathBuf::from("crashpad_handler.exe"),
            ),
            ("ROB RUN".to_string(), PathBuf::from("ROB RUN.exe")),
        ];
        assert_eq!(
            game_exe("Rob Run", &exes),
            Some(PathBuf::from("ROB RUN.exe"))
        );
        assert_eq!(
            game_exe("Rob Run", &exes[..1]),
            Some(PathBuf::from("crashpad_handler.exe"))
        );
        assert_eq!(game_exe("Rob Run", &[]), None);
        let notepad = prepare_open(Some("notepad"), None, None).unwrap();
        assert_eq!(notepad.label, "Notepad");
        assert_eq!(notepad.launch, Launch::Program("notepad.exe".to_string()));
        assert!(approved(&notepad, "open notepad and write hello"));
        assert!(approved(&notepad, "abre o bloco de notas"));
        assert!(!approved(&notepad, "open the calculator"));

        let calc = prepare_open(Some("calculadora"), None, None).unwrap();
        assert_eq!(calc.label, "Calculator");
        assert!(approved(&calc, "abre a calculadora"));
        assert!(!approved(&calc, "open notepad"));
        assert!(prepare_open(Some("C:/Windows/System32/notepad.exe"), None, None).is_err());
        let unknown = prepare_open(Some("Figma"), None, None).unwrap();
        assert_eq!(unknown.launch, Launch::Search("Figma".to_string()));
        assert!(approved(&unknown, "abre o figma"));
        assert!(!approved(&unknown, "abre o notepad"));
        assert!(!approved(&notepad, "nao abre o notepad"));
        assert!(!approved(&notepad, "do not open notepad"));
        assert!(!approved_close("nao fecha o notepad", Some("Notepad")));
        assert!(!approved_close("do not close notepad", Some("Notepad")));
    }

    #[test]
    fn phrase_boundaries_respect_unicode_letters() {
        assert!(has_phrase("abre o bloco de notas", "bloco"));
        assert!(!has_phrase("abre o bloco ação", "bloco aç"));
        assert!(has_phrase("configuração avançada", "configuração"));
        assert!(!has_phrase("reconfiguração", "configuração"));
        assert!(!has_phrase("ação", "çã"));
    }

    #[test]
    fn a_bare_browser_close_needs_one_browser_and_tabs_are_rejected() {
        let two = vec![
            window(1, "chrome", "Docs - Google Chrome"),
            window(2, "msedge", "Mail"),
        ];
        assert!(pick_close_window(&two, "browser").is_err());
        assert!(pick_close_window(&two, "navegador").is_err());
        let one = vec![
            window(1, "firefox", "Docs"),
            window(2, "notepad", "notes.txt"),
        ];
        assert_eq!(pick_close_window(&one, "browser").unwrap().handle, 1);
        assert_eq!(pick_close_window(&one, "navegador").unwrap().handle, 1);
        assert!(pick_close_window(&one, "aba do browser")
            .unwrap_err()
            .contains("cannot close a single tab"));
        let none = vec![window(2, "notepad", "notes.txt")];
        assert!(pick_close_window(&none, "browser").is_err());
    }

    #[test]
    fn urls_are_approved_only_when_the_request_mentions_the_host() {
        let site = prepare_open(None, Some("https://www.example.com/docs"), None).unwrap();
        assert_eq!(site.label, "https://www.example.com/docs");
        assert!(approved(&site, "open example.com"));
        assert!(approved(&site, "open example"));
        assert!(approved(&site, "abre https://www.example.com/docs"));
        assert!(!approved(&site, "open notepad"));
        let search = prepare_open(
            None,
            Some("https://www.google.com/search?q=paisagens+portuguesas"),
            None,
        )
        .unwrap();
        assert!(approved(
            &search,
            "Vai ao Google e pesquisa paisagens portuguesas."
        ));
        assert!(!approved(&search, "open notepad"));
    }

    #[test]
    fn search_urls_encode_words_and_accents() {
        assert_eq!(
            search_url("paisagens portuguesas"),
            "https://www.google.com/search?q=paisagens+portuguesas"
        );
        assert_eq!(
            search_url("notícias de hoje"),
            "https://www.google.com/search?q=not%C3%ADcias+de+hoje"
        );
    }

    #[test]
    fn folders_resolve_inside_the_profile_and_need_to_exist() {
        let home = std::env::temp_dir().join(format!("murmur-desktop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        let (name, label, path) = folder_target("transferências", &home).unwrap();
        assert_eq!(name, "Downloads");
        assert_eq!(label, "the Downloads folder");
        assert_eq!(path, home.join("Downloads"));
        assert!(folder_target("documents", &home).is_err());
        assert!(folder_target("somewhere else", &home).is_err());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_single_open_request_is_required() {
        assert!(prepare_open(None, None, None).is_err());
        assert!(prepare_open(Some("notepad"), None, Some("downloads")).is_err());
    }

    #[test]
    fn shortcuts_match_by_exact_name_then_unique_word() {
        let entries = vec![
            ("Visual Studio Code".to_string(), PathBuf::from("code.lnk")),
            (
                "Visual Studio Installer".to_string(),
                PathBuf::from("vs.lnk"),
            ),
            ("Spotify".to_string(), PathBuf::from("spotify.lnk")),
        ];
        assert_eq!(
            pick_shortcut(&entries, "spotify").unwrap().unwrap().0,
            "Spotify"
        );
        assert_eq!(
            pick_shortcut(&entries, "code").unwrap().unwrap().0,
            "Visual Studio Code"
        );
        assert!(pick_shortcut(&entries, "visual studio").is_err());
        assert!(pick_shortcut(&entries, "nothing").unwrap().is_none());
    }

    #[test]
    fn opening_without_a_mention_waits_for_confirmation() {
        let prepared = prepare_open(Some("notepad"), None, None).unwrap();
        assert!(!approved(&prepared, "open the text editor"));
        assert_eq!(ask_open(&prepared), "Open Notepad?");
        assert!(pending());
        assert_eq!(decline_open().as_deref(), Some("Nothing was opened."));
        assert!(!pending());
    }

    #[test]
    fn windows_are_picked_by_app_or_title_and_ambiguity_is_reported() {
        let list = vec![
            window(1, "notepad", "notes.txt - Notepad"),
            window(2, "chrome", "Docs - Google Chrome"),
            window(3, "chrome", "Mail - Google Chrome"),
        ];
        assert_eq!(pick_window(&list, "notepad").unwrap().handle, 1);
        assert_eq!(pick_window(&list, "Docs").unwrap().handle, 2);
        assert!(pick_window(&list, "chrome").is_err());
        assert!(pick_window(&list, "nothing").is_err());
        let text = windows_text(&list, 2);
        assert!(text.contains("- notepad: notes.txt - Notepad"));
        assert!(text.contains("(1 more)"));
    }

    #[test]
    fn browser_and_explorer_processes_are_recognized() {
        assert!(super::browser_app("chrome"));
        assert!(super::browser_app("msedge"));
        assert!(super::browser_app("firefox"));
        assert!(super::browser_app("arc"));
        assert!(!super::browser_app("search"));
        assert!(!super::browser_app("notepad"));
        assert!(super::explorer_app("explorer"));
        assert!(!super::explorer_app("explorerx"));
    }
}
