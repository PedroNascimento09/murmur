// SPDX-License-Identifier: AGPL-3.0-only
use std::ffi::OsStr;
use std::process::Command;

pub fn run(program: &str, arguments: &[&OsStr]) -> Result<String, String> {
    let output = crate::quiet::command(program)
        .args(arguments)
        .output()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => {
                format!("{program} is not installed, so the text goes to the clipboard instead")
            }
            _ => format!("{program} could not run: {error}"),
        })?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if reason.is_empty() {
            format!("{program} refused the command")
        } else {
            format!("{program} says {reason}")
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub fn active_window() -> Result<usize, String> {
    if std::env::var("WAYLAND_DISPLAY")
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
    {
        return Err(
            "Wayland does not let one program type into another window, so the text goes to the clipboard"
                .to_string(),
        );
    }
    let named = run("xdotool", &[OsStr::new("getactivewindow")])?;
    named
        .parse::<usize>()
        .map_err(|_| "xdotool did not name the active window".to_string())
}

pub fn window_name(window: usize) -> String {
    let id = window.to_string();
    run("xdotool", &[OsStr::new("getwindowname"), OsStr::new(&id)])
        .unwrap_or_else(|_| "another program".to_string())
}

pub fn key(chord: &str) -> Result<(), String> {
    run(
        "xdotool",
        &[
            OsStr::new("key"),
            OsStr::new("--clearmodifiers"),
            OsStr::new(chord),
        ],
    )
    .map(|_| ())
}

pub fn write(text: &str) -> Result<(), String> {
    run(
        "xdotool",
        &[
            OsStr::new("type"),
            OsStr::new("--clearmodifiers"),
            OsStr::new("--delay"),
            OsStr::new("0"),
            OsStr::new("--"),
            OsStr::new(text),
        ],
    )
    .map(|_| ())
}
