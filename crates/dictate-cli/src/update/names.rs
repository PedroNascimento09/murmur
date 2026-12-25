// SPDX-License-Identifier: AGPL-3.0-only

use std::path::{Path, PathBuf};

pub struct Latest {
    pub version: String,
    pub notes: String,
    pub notes_url: String,
    pub archive_url: Option<String>,
    pub checksum_url: Option<String>,
    pub signature_url: Option<String>,
}
pub fn archive_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "dictate-windows.zip"
    } else if cfg!(target_os = "macos") {
        "dictate-macos-aarch64.tar.gz"
    } else {
        "dictate-linux-x86_64.tar.gz"
    }
}
pub fn binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "dictate.exe"
    } else {
        "dictate"
    }
}
pub fn app_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "dictate-app.exe"
    } else {
        "dictate-app"
    }
}
pub fn payload_names() -> Vec<&'static str> {
    let mut names = vec![
        binary_name(),
        app_name(),
        "dictate-engine",
        "dictate-engine-rs",
    ];
    if cfg!(target_os = "windows") {
        names.push("WebView2Loader.dll");
    }
    names
}
pub fn payloads(staging: &Path, install: &Path) -> Vec<(PathBuf, PathBuf)> {
    payload_names()
        .into_iter()
        .map(|name| (staging.join(name), install.join(name)))
        .filter(|(from, _)| from.exists())
        .collect()
}
pub fn restart_args(executable: &Path) -> &'static str {
    let name = executable
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if name.starts_with("dictate-app") {
        ""
    } else {
        "app"
    }
}
