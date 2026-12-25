// SPDX-License-Identifier: AGPL-3.0-only
use std::ffi::OsStr;
use std::process::Command;

pub fn run(script: &str) -> Result<String, String> {
    let output = crate::quiet::command("osascript")
        .args([OsStr::new("-e"), OsStr::new(script)])
        .output()
        .map_err(|error| format!("osascript could not run: {error}"))?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if reason.is_empty() {
            "macOS refused the keystroke; allow Murmur under Accessibility".to_string()
        } else {
            format!("macOS refused the keystroke: {reason}")
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub fn frontmost() -> Result<String, String> {
    run("tell application \"System Events\" to get name of first application process whose frontmost is true")
}
