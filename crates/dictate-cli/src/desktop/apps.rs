// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

pub(super) fn folder_home() -> Result<PathBuf, String> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .ok_or_else(|| "The home folder could not be found.".to_string())
}

pub(super) fn folder_target(
    folder: &str,
    home: &Path,
) -> Result<(String, String, PathBuf), String> {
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

pub(super) fn bad_shortcut(name: &str) -> bool {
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

pub(super) fn pick_shortcut(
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

pub(super) fn find_shortcuts(dir: &Path, depth: usize, out: &mut Vec<(String, PathBuf)>) {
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

pub(super) fn start_menu_shortcuts() -> Vec<(String, PathBuf)> {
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

pub(super) fn push_program(out: &mut Vec<(String, PathBuf)>, name: &str, path: PathBuf) {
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

pub(super) fn find_exes(dir: &Path, depth: usize, out: &mut Vec<(String, PathBuf)>, plain: bool) {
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

pub(super) fn local_programs(out: &mut Vec<(String, PathBuf)>) {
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

pub(super) fn steam_roots() -> Vec<PathBuf> {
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

pub(super) fn steam_libraries(root: &Path) -> Vec<PathBuf> {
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

pub(super) fn game_exe(folder: &str, exes: &[(String, PathBuf)]) -> Option<PathBuf> {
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

pub(super) fn steam_app_ids(library: &Path) -> Vec<(String, String)> {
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

pub(super) fn steam_programs(out: &mut Vec<(String, PathBuf)>) {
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
