// SPDX-License-Identifier: AGPL-3.0-only
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PENDING_FOR: Duration = Duration::from_secs(60);
const COMMAND_LIMIT: usize = 1000;
const PATH_LIMIT: usize = 500;
const READ_LIMIT: usize = 64 * 1024;
const READ_CHARS: usize = 1200;
const WRITE_LIMIT: usize = 50_000;
const OUTPUT_LIMIT: usize = 1400;
const LIST_LIMIT: usize = 40;
const TIMEOUT_MAX: u64 = 20;
const UNDO_KEEP: usize = 10;
const BACKUP_LIMIT: u64 = 20 * 1024 * 1024;
const SEARCH_MATCHES: usize = 15;
const SEARCH_VISITED: usize = 4000;
const SEARCH_DEPTH: usize = 6;
const SEARCH_BUDGET: Duration = Duration::from_millis(1500);
const SEARCH_FILE_BYTES: u64 = 512 * 1024;
const SEARCH_CONTENT_FILES: usize = 250;
const SEARCH_QUERY_CHARS: usize = 100;
const SKIP_DIRS: &[&str] = &[
    "appdata",
    "application data",
    "node_modules",
    "$recycle.bin",
    "system volume information",
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    ".git",
    "target",
];
const TEXT_EXTENSIONS: &[&str] = &[
    "txt", "md", "csv", "json", "log", "rst", "toml", "yaml", "yml", "xml", "html", "htm", "css",
    "js", "ts", "py", "rs", "ini", "cfg", "tex",
];
const HOME_ALIASES: &[(&str, &str)] = &[
    ("desktop", "Desktop"),
    ("documents", "Documents"),
    ("downloads", "Downloads"),
    ("pictures", "Pictures"),
    ("music", "Music"),
    ("videos", "Videos"),
];

const DESTRUCTIVE_COMMANDS: &[&str] = &[
    "remove-item",
    "ri",
    "rm",
    "del",
    "erase",
    "rd",
    "rmdir",
    "remove",
    "remove-appxpackage",
    "remove-partition",
    "remove-volume",
    "format",
    "format-volume",
    "clear-disk",
    "clear-content",
    "set-content",
    "out-file",
    "add-content",
    "tee-object",
    "truncate",
    "shutdown",
    "restart",
    "restart-computer",
    "stop-computer",
    "logoff",
    "taskkill",
    "stop-process",
    "start-process",
    "saps",
    "spps",
    "stop-service",
    "suspend-service",
    "set-service",
    "set-mppreference",
    "add-mppreference",
    "kill",
    "tskill",
    "uninstall",
    "set-executionpolicy",
    "takeown",
    "icacls",
    "diskpart",
    "bcdedit",
    "vssadmin",
    "wbadmin",
    "cipher",
    "reg",
    "sc",
    "schtasks",
    "wmic",
    "netsh",
    "cmdkey",
    "runas",
    "sudo",
    "invoke-expression",
    "iex",
    "powershell",
    "pwsh",
    "cmd",
    "wscript",
    "cscript",
    "mshta",
    "bash",
    "sh",
    "move",
    "move-item",
    "mv",
    "rename-item",
    "ren",
    "copy-item",
    "copy",
    "cp",
    "xcopy",
    "robocopy",
    "curl",
    "wget",
    "invoke-webrequest",
    "iwr",
    "invoke-restmethod",
    "irm",
    "start-bitstransfer",
    "certutil",
    "bitsadmin",
    "msiexec",
    "setx",
    "set-itemproperty",
    "new-itemproperty",
    "downloadstring",
    "downloadfile",
    "frombase64string",
    "rundll32",
    "regsvr32",
    "forfiles",
    "fsutil",
    "ftp",
    "tftp",
];

#[derive(Clone, Debug)]
enum Action {
    Run {
        command: String,
        timeout: u64,
    },
    Write {
        path: PathBuf,
        text: String,
        append: bool,
    },
}

#[derive(Clone, Debug)]
pub struct Prepared {
    action: Action,
    mentions: Vec<String>,
}

static PENDING: Mutex<Option<(Prepared, Instant)>> = Mutex::new(None);

fn home_dir() -> Result<PathBuf, String> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .ok_or_else(|| "The home folder could not be found.".to_string())
}

fn known_dir(home: &Path, name: &str) -> PathBuf {
    let direct = home.join(name);
    if direct.is_dir() {
        return direct;
    }
    let onedrive = home.join("OneDrive").join(name);
    if onedrive.is_dir() {
        return onedrive;
    }
    direct
}

pub fn resolve_path(raw: &str) -> Result<PathBuf, String> {
    let text = raw.trim();
    if text.is_empty() {
        return Err("The path is empty.".to_string());
    }
    if text.chars().count() > PATH_LIMIT {
        return Err("The path is too long.".to_string());
    }
    if text.chars().any(|character| character.is_control()) {
        return Err("The path contains control characters.".to_string());
    }
    let home = home_dir()?;
    let lower = text.to_lowercase();
    let trimmed = lower.trim_end_matches(['/', '\\']);
    if lower == "~" || trimmed == "home" {
        return Ok(home);
    }
    if let Some((_, folder)) = HOME_ALIASES.iter().find(|(alias, _)| trimmed == *alias) {
        return Ok(known_dir(&home, folder));
    }
    if let Some(rest) = text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\")) {
        return Ok(if rest.trim().is_empty() {
            home
        } else {
            home.join(rest)
        });
    }
    let path = PathBuf::from(text);
    if path.is_absolute() {
        Ok(path)
    } else {
        Ok(home.join(path))
    }
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn size_label(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{} KB", bytes / 1024)
    } else {
        format!("{bytes} B")
    }
}

pub fn read_file(raw_path: &str) -> Result<String, String> {
    let path = resolve_path(raw_path)?;
    let meta =
        fs::metadata(&path).map_err(|error| format!("The file could not be read: {error}"))?;
    if !meta.is_file() {
        return Err("That path is not a file.".to_string());
    }
    let file =
        fs::File::open(&path).map_err(|error| format!("The file could not be read: {error}"))?;
    let mut bytes = Vec::new();
    file.take((READ_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("The file could not be read: {error}"))?;
    if bytes.iter().take(4096).any(|byte| *byte == 0) {
        return Err("That file is not plain text.".to_string());
    }
    let text = String::from_utf8_lossy(&bytes)
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let content = clip(text.trim_end(), READ_CHARS);
    let mut out = format!("File {}:\n{}", path.display(), content);
    if meta.len() > content.len() as u64 {
        out.push_str(&format!("\n(truncated; the file has {} bytes)", meta.len()));
    }
    Ok(clip(&out, OUTPUT_LIMIT))
}

pub fn list_folder(raw_path: Option<&str>) -> Result<String, String> {
    let path = match raw_path.map(str::trim).filter(|value| !value.is_empty()) {
        Some(raw) => resolve_path(raw)?,
        None => home_dir()?,
    };
    let entries =
        fs::read_dir(&path).map_err(|error| format!("The folder could not be listed: {error}"))?;
    let mut folders: Vec<String> = Vec::new();
    let mut files: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.is_empty() {
            continue;
        }
        let directory = entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false);
        if directory {
            folders.push(format!("{name}/"));
        } else {
            let bytes = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            files.push(format!("{name} ({})", size_label(bytes)));
        }
    }
    folders.sort_by_key(|name| name.to_lowercase());
    files.sort_by_key(|name| name.to_lowercase());
    let total = folders.len() + files.len();
    let truncated = total > LIST_LIMIT;
    let mut lines: Vec<String> = folders.into_iter().chain(files).collect();
    lines.truncate(LIST_LIMIT);
    let mut out = if lines.is_empty() {
        format!("Folder {} is empty.", path.display())
    } else {
        format!("Folder {}:\n{}", path.display(), lines.join("\n"))
    };
    if truncated {
        out.push_str(&format!("\n... and {} more", total - LIST_LIMIT));
    }
    Ok(clip(&out, OUTPUT_LIMIT))
}

pub fn prepare_command(command: &str, timeout: u64) -> Result<Prepared, String> {
    let text = command.trim();
    if text.is_empty() {
        return Err("run_command needs a command.".to_string());
    }
    if text.chars().count() > COMMAND_LIMIT {
        return Err(format!(
            "The command is longer than {COMMAND_LIMIT} characters; shorten it."
        ));
    }
    if text
        .chars()
        .any(|character| character == '\n' || character == '\r' || character == '\0')
    {
        return Err("The command must be one line.".to_string());
    }
    Ok(Prepared {
        action: Action::Run {
            command: text.to_string(),
            timeout: timeout.clamp(1, TIMEOUT_MAX),
        },
        mentions: vec![text.to_string()],
    })
}

pub fn prepare_write(raw_path: &str, text: &str, append: bool) -> Result<Prepared, String> {
    if text.trim().is_empty() {
        return Err("write_file needs the text to write.".to_string());
    }
    if text.chars().count() > WRITE_LIMIT {
        return Err(format!(
            "The text is longer than {WRITE_LIMIT} characters; shorten it."
        ));
    }
    let path = resolve_path(raw_path)?;
    if path.is_dir() {
        return Err("That path is a folder, not a file.".to_string());
    }
    let name = path
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_default();
    if name.trim().is_empty() {
        return Err("The file needs a name.".to_string());
    }
    let parent = path
        .parent()
        .ok_or_else(|| "The file has no folder.".to_string())?;
    if !parent.is_dir() {
        return Err("The folder for that file does not exist.".to_string());
    }
    let display = path.display().to_string();
    Ok(Prepared {
        action: Action::Write {
            path: path.clone(),
            text: text.to_string(),
            append,
        },
        mentions: vec![name, display],
    })
}

fn destructive_command(command: &str) -> bool {
    let lower = command.to_lowercase();
    if lower.contains('>') {
        return true;
    }
    let expanded = lower
        .replace("$env:comspec", " cmd ")
        .replace("${env:comspec}", " cmd ")
        .replace("%comspec%", " cmd ");
    let chars: Vec<char> = expanded.chars().collect();
    let mut cleaned = String::with_capacity(expanded.len());
    let mut index = 0;
    while index < chars.len() {
        let character = chars[index];
        if matches!(character, '`' | '^' | '"' | '\'' | '+') {
            index += 1;
            continue;
        }
        if matches!(character, '%' | '!') {
            if let Some(close) = chars[index + 1..]
                .iter()
                .position(|item| *item == character)
            {
                index += close + 2;
            } else {
                index += 1;
            }
            continue;
        }
        if character == '$' && chars.get(index + 1) == Some(&'{') {
            if let Some(close) = chars[index + 2..].iter().position(|item| *item == '}') {
                index += close + 3;
            } else {
                index += 1;
            }
            continue;
        }
        if chars[index..].starts_with(&['$', 'e', 'n', 'v', ':']) {
            index += 5;
            while chars
                .get(index)
                .is_some_and(|item| item.is_ascii_alphanumeric() || *item == '_')
            {
                index += 1;
            }
            continue;
        }
        cleaned.push(character);
        index += 1;
    }
    cleaned
        .split(|character: char| character.is_whitespace() || ";|&(){},=".contains(character))
        .filter(|word| !word.is_empty())
        .any(|word| {
            let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
            let stem = [".exe", ".com", ".cmd", ".bat", ".ps1"]
                .iter()
                .find_map(|extension| name.strip_suffix(extension))
                .unwrap_or(name);
            DESTRUCTIVE_COMMANDS.contains(&name) || DESTRUCTIVE_COMMANDS.contains(&stem)
        })
}

pub fn approved(prepared: &Prepared, request: &str) -> bool {
    if crate::desktop::negated(request) {
        return false;
    }
    match &prepared.action {
        Action::Run { command, .. } if destructive_command(command) => return false,
        Action::Write {
            path,
            append: false,
            ..
        } if path.exists() => return false,
        _ => {}
    }
    let text = crate::desktop::normalize(request);
    prepared.mentions.iter().any(|mention| {
        let needle = crate::desktop::normalize(mention);
        needle.chars().count() >= 3 && crate::desktop::has_phrase(&text, &needle)
    })
}

pub fn forget() {
    if let Ok(mut slot) = PENDING.lock() {
        *slot = None;
    }
}

pub fn ask(prepared: Prepared) -> String {
    forget();
    crate::desktop::forget();
    crate::screen::forget();
    let message = match &prepared.action {
        Action::Run { command, .. } => format!("Run \"{}\"?", clip(command, 100)),
        Action::Write { path, text, append } => format!(
            "{} \"{}\" with {:?}?",
            if *append { "Append to" } else { "Save to" },
            clip(&path.display().to_string(), 100),
            clip(text.trim(), 60)
        ),
    };
    if let Ok(mut slot) = PENDING.lock() {
        *slot = Some((prepared, Instant::now()));
    }
    message
}

pub fn pending() -> bool {
    PENDING.lock().map(|slot| slot.is_some()).unwrap_or(false)
}

pub fn decline_pending() -> Option<String> {
    PENDING
        .lock()
        .ok()
        .and_then(|mut slot| slot.take())
        .map(|(prepared, _)| {
            let (action, target) = match &prepared.action {
                Action::Run { command, .. } => ("run_command", command.clone()),
                Action::Write { path, .. } => ("write_file", path.display().to_string()),
            };
            crate::activity::record(action, &target, "Declined.", false);
            "Nothing was done.".to_string()
        })
}

pub fn confirm_remaining() -> Option<u64> {
    let slot = PENDING.lock().ok()?;
    let (_, at) = slot.as_ref()?;
    let left = PENDING_FOR.checked_sub(at.elapsed())?;
    Some(left.as_secs_f64().ceil() as u64)
}

pub fn confirm_pending(keep_going: &dyn Fn() -> bool) -> Result<String, String> {
    let (prepared, at) = PENDING
        .lock()
        .ok()
        .and_then(|mut slot| slot.take())
        .ok_or_else(|| "There is nothing waiting for a confirmation.".to_string())?;
    if at.elapsed() > PENDING_FOR {
        return Err(format!(
            "The confirmation expired after {} s, so nothing was done. Ask again to try it.",
            PENDING_FOR.as_secs()
        ));
    }
    if !crate::screen::allowed() {
        return Err(crate::screen::OFF.to_string());
    }
    let (action, target) = match &prepared.action {
        Action::Run { command, .. } => ("run_command", command.clone()),
        Action::Write { path, .. } => ("write_file", path.display().to_string()),
    };
    let outcome = perform(&prepared, keep_going);
    match &outcome {
        Ok(done) => crate::activity::record(action, &target, done, true),
        Err(error) => crate::activity::record(action, &target, error, false),
    }
    outcome
}

pub fn perform(prepared: &Prepared, keep_going: &dyn Fn() -> bool) -> Result<String, String> {
    match &prepared.action {
        Action::Run { command, timeout } => {
            run_command(command, Duration::from_secs(*timeout), keep_going)
        }
        Action::Write { path, text, append } => {
            perform_write_in(&crate::config::data_root(), path, text, *append)
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct UndoEntry {
    path: String,
    backup: Option<String>,
    existed: bool,
    at: u64,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

fn undo_file(root: &Path) -> PathBuf {
    root.join("file_undo.json")
}

fn backup_folder(root: &Path) -> PathBuf {
    root.join("file_backups")
}

fn read_undo(root: &Path) -> Vec<UndoEntry> {
    fs::read_to_string(undo_file(root))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn write_undo(root: &Path, stack: &[UndoEntry]) -> Result<(), String> {
    fs::create_dir_all(root).map_err(|error| format!("{}: {error}", root.display()))?;
    let text = serde_json::to_string_pretty(stack).map_err(|error| error.to_string())?;
    let file = undo_file(root);
    fs::write(&file, text).map_err(|error| format!("{}: {error}", file.display()))
}

fn push_undo(root: &Path, entry: UndoEntry) -> Result<(), String> {
    let mut stack = read_undo(root);
    stack.push(entry);
    while stack.len() > UNDO_KEEP {
        let old = stack.remove(0);
        if let Some(backup) = old.backup {
            let _ = fs::remove_file(backup_folder(root).join(backup));
        }
    }
    write_undo(root, &stack)
}

fn perform_write_in(root: &Path, path: &Path, text: &str, append: bool) -> Result<String, String> {
    static BACKUP_ID: AtomicU64 = AtomicU64::new(1);
    let existed = path.exists();
    let mut backup = None;
    if existed {
        let meta = fs::metadata(path)
            .map_err(|error| format!("The file could not be read before writing: {error}"))?;
        if meta.len() <= BACKUP_LIMIT {
            let folder = backup_folder(root);
            fs::create_dir_all(&folder)
                .map_err(|error| format!("The backup folder could not be created: {error}"))?;
            let millis = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|elapsed| elapsed.as_millis())
                .unwrap_or_default();
            let name = format!("{millis}-{}.bak", BACKUP_ID.fetch_add(1, Ordering::Relaxed));
            fs::copy(path, folder.join(&name)).map_err(|error| {
                format!("The old file could not be backed up, so nothing was changed: {error}")
            })?;
            backup = Some(name);
        }
    }
    let mut options = OpenOptions::new();
    options.create(true).write(true);
    if append {
        options.append(true);
    } else {
        options.truncate(true);
    }
    let mut file = options
        .open(path)
        .map_err(|error| format!("The file could not be opened for writing: {error}"))?;
    file.write_all(text.as_bytes())
        .map_err(|error| format!("The file could not be written: {error}"))?;
    let mut message = format!(
        "{} {} characters to {}.",
        if append { "Appended" } else { "Saved" },
        text.chars().count(),
        path.display()
    );
    let entry = UndoEntry {
        path: path.display().to_string(),
        backup,
        existed,
        at: now_secs(),
    };
    if let Err(error) = push_undo(root, entry) {
        message.push_str(&format!(" The undo record could not be saved: {error}"));
    }
    Ok(message)
}

fn undo_in(root: &Path) -> Result<String, String> {
    let mut stack = read_undo(root);
    let entry = stack
        .pop()
        .ok_or_else(|| "There is no file change to undo.".to_string())?;
    let path = PathBuf::from(&entry.path);
    if entry.existed {
        let Some(backup) = entry.backup.as_ref() else {
            stack.push(entry);
            return Err(
                "The last file change could not be undone because the old file was too large to back up."
                    .to_string(),
            );
        };
        let source = backup_folder(root).join(backup);
        if let Err(error) = fs::copy(&source, &path) {
            stack.push(entry);
            return Err(format!("The old file could not be restored: {error}"));
        }
        let _ = fs::remove_file(&source);
        write_undo(root, &stack)?;
        Ok(format!("Restored \"{}\".", path.display()))
    } else {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                stack.push(entry);
                return Err(format!("The new file could not be removed: {error}"));
            }
        }
        write_undo(root, &stack)?;
        Ok(format!("Removed \"{}\".", path.display()))
    }
}

pub fn undo_last() -> Result<String, String> {
    undo_in(&crate::config::data_root())
}

pub fn can_undo() -> bool {
    !read_undo(&crate::config::data_root()).is_empty()
}

fn searchable(path: &Path) -> bool {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !TEXT_EXTENSIONS.contains(&extension.as_str()) {
        return false;
    }
    fs::metadata(path)
        .map(|meta| meta.is_file() && meta.len() <= SEARCH_FILE_BYTES)
        .unwrap_or(false)
}

fn inside_text(path: &Path, needle: &str) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    if bytes.iter().take(4096).any(|byte| *byte == 0) {
        return false;
    }
    String::from_utf8_lossy(&bytes)
        .to_lowercase()
        .contains(needle)
}

pub fn search_files(query: &str, raw_path: Option<&str>) -> Result<String, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("search_files needs a word to look for.".to_string());
    }
    if query.chars().count() > SEARCH_QUERY_CHARS {
        return Err("The search is too long; use a shorter word.".to_string());
    }
    let root = match raw_path.map(str::trim).filter(|value| !value.is_empty()) {
        Some(raw) => resolve_path(raw)?,
        None => home_dir()?,
    };
    if !root.is_dir() {
        return Err("The folder for that search does not exist.".to_string());
    }
    let needle = query.to_lowercase();
    let deadline = Instant::now() + SEARCH_BUDGET;
    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();
    queue.push_back((root.clone(), 0));
    let mut visited = 0usize;
    let mut content_reads = 0usize;
    let mut matches: Vec<String> = Vec::new();
    let mut cut = false;
    while let Some((folder, depth)) = queue.pop_front() {
        if Instant::now() >= deadline || visited >= SEARCH_VISITED {
            cut = true;
            break;
        }
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            if Instant::now() >= deadline || visited >= SEARCH_VISITED {
                cut = true;
                break;
            }
            visited += 1;
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let file_type = match entry.file_type() {
                Ok(kind) => kind,
                Err(_) => continue,
            };
            let path = entry.path();
            if file_type.is_dir() {
                if depth < SEARCH_DEPTH && !SKIP_DIRS.contains(&name.to_lowercase().as_str()) {
                    queue.push_back((path, depth + 1));
                }
                continue;
            }
            if !file_type.is_file() {
                continue;
            }
            if name.to_lowercase().contains(&needle) {
                let bytes = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
                matches.push(format!("{} ({})", path.display(), size_label(bytes)));
            } else if content_reads < SEARCH_CONTENT_FILES && searchable(&path) {
                content_reads += 1;
                if inside_text(&path, &needle) {
                    matches.push(format!("{} (text match)", path.display()));
                }
            }
            if matches.len() >= SEARCH_MATCHES {
                cut = true;
                break;
            }
        }
        if cut {
            break;
        }
    }
    if matches.is_empty() {
        return Ok(format!(
            "No files match \"{query}\" in {}{}",
            root.display(),
            if cut {
                " (the search stopped early)."
            } else {
                "."
            }
        ));
    }
    let mut out = format!(
        "Matches for \"{query}\" in {}:\n{}",
        root.display(),
        matches.join("\n")
    );
    if cut {
        out.push_str("\n... the search stopped early; narrow the folder or the word.");
    }
    Ok(clip(&out, OUTPUT_LIMIT))
}

#[cfg(windows)]
fn read_pipe<R: Read + Send + 'static>(mut pipe: R) -> std::sync::mpsc::Receiver<Vec<u8>> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let mut buffer = [0u8; 4096];
        loop {
            match pipe.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    if out.len() < 64 * 1024 {
                        out.extend_from_slice(&buffer[..count]);
                    }
                }
            }
        }
        let _ = sender.send(out);
    });
    receiver
}

#[cfg(windows)]
fn stop_tree(child: &mut std::process::Child) {
    let pid = child.id().to_string();
    let _ = crate::quiet::command("taskkill")
        .args(["/F", "/T", "/PID", &pid])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(windows)]
fn run_command(
    command: &str,
    timeout: Duration,
    keep_going: &dyn Fn() -> bool,
) -> Result<String, String> {
    let script = format!(
        "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $OutputEncoding = [System.Text.Encoding]::UTF8; {command}"
    );
    let mut child = crate::quiet::command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .current_dir(home_dir()?)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("The command could not start: {error}"))?;
    let stdout = child.stdout.take().map(read_pipe);
    let stderr = child.stderr.take().map(read_pipe);
    let deadline = Instant::now() + timeout;
    let status = loop {
        if !keep_going() {
            stop_tree(&mut child);
            return Err("Stopped the command.".to_string());
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => {
                stop_tree(&mut child);
                return Err(format!("The command could not be watched: {error}"));
            }
        }
        if Instant::now() >= deadline {
            stop_tree(&mut child);
            return Err(format!(
                "The command took longer than {} seconds and was stopped.",
                timeout.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    let mut text = String::new();
    if let Some(pipe) = stdout {
        if let Ok(bytes) = pipe.recv_timeout(Duration::from_millis(600)) {
            text.push_str(&String::from_utf8_lossy(&bytes));
        }
    }
    if let Some(pipe) = stderr {
        if let Ok(bytes) = pipe.recv_timeout(Duration::from_millis(600)) {
            let error = String::from_utf8_lossy(&bytes);
            if !error.trim().is_empty() {
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(&error);
            }
        }
    }
    let tidy = text.replace("\r\n", "\n").replace('\r', "\n");
    let body = if tidy.trim().is_empty() {
        "(no output)".to_string()
    } else {
        clip(tidy.trim(), OUTPUT_LIMIT)
    };
    let code = status.code().unwrap_or(-1);
    Ok(format!("Exit code {code}.\n{body}"))
}

#[cfg(not(windows))]
fn run_command(
    _command: &str,
    _timeout: Duration,
    _keep_going: &dyn Fn() -> bool,
) -> Result<String, String> {
    Err("run_command is Windows only for now.".to_string())
}

#[cfg(test)]
#[path = "pc_tests.rs"]
mod tests;
