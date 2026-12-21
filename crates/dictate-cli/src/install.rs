// SPDX-License-Identifier: AGPL-3.0-only
use std::env;
use std::path::PathBuf;

pub fn window_binary() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "dictate-app.exe"
    } else {
        "dictate-app"
    };
    let beside = env::current_exe().ok()?.parent()?.join(name);
    beside.is_file().then_some(beside)
}
