// SPDX-License-Identifier: AGPL-3.0-only
#![allow(dead_code)]
use std::path::{Path, PathBuf};

pub fn python_for(script_dir: &Path) -> String {
    if let Ok(explicit) = std::env::var("DICTATE_PYTHON") {
        return explicit;
    }
    find_venv_python(script_dir)
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| "python".to_string())
}

pub fn quiet_python(python: &str) -> String {
    if !cfg!(windows) {
        return python.to_string();
    }
    let path = Path::new(python);
    if path.file_name().and_then(|name| name.to_str()) != Some("python.exe") {
        return python.to_string();
    }
    let windowed = path.with_file_name("pythonw.exe");
    if windowed.is_file() {
        windowed.to_string_lossy().into_owned()
    } else {
        python.to_string()
    }
}

pub(super) fn find_venv_python(script_dir: &Path) -> Option<PathBuf> {
    let executable = if cfg!(windows) {
        "Scripts/python.exe"
    } else {
        "bin/python"
    };
    script_dir
        .ancestors()
        .take(3)
        .map(|base| base.join(".venv").join(executable))
        .find(|candidate| candidate.is_file())
}

pub fn bundled_engine() -> Option<PathBuf> {
    engine_candidates().into_iter().next()
}

fn engine_name() -> &'static str {
    if cfg!(windows) {
        "dictate-engine.exe"
    } else {
        "dictate-engine"
    }
}

pub(super) fn engine_candidates() -> Vec<PathBuf> {
    if let Ok(configured) = std::env::var("DICTATE_ENGINE") {
        let path = PathBuf::from(configured);
        if path.is_file() {
            return vec![path];
        }
    }
    let mut candidates = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .map(|root| {
            vec![
                root.join("dictate-engine").join(engine_name()),
                root.join(engine_name()),
            ]
        })
        .unwrap_or_default();
    candidates.retain(|path| path.is_file());
    candidates
}
