// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

pub(super) fn title_parts(title: &str) -> Vec<String> {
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

pub(super) fn app_aliases(process: &str) -> (&'static str, &'static [&'static str]) {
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

pub(super) fn semantic_from_process(screen: &Screen, process: &str) -> String {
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

pub(super) fn process_is_browser(process: &str) -> bool {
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

pub(super) fn semantic_from(screen: &Screen) -> String {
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

pub(super) fn control_url_host(value: &str) -> Option<String> {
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
