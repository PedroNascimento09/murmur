// SPDX-License-Identifier: AGPL-3.0-only
pub fn check_mode(value: &str) -> Result<String, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "type" | "typing" => Ok("type".to_string()),
        "paste" => Ok("paste".to_string()),
        "clipboard" | "copy" => Ok("clipboard".to_string()),
        other => Err(format!(
            "{other} is not a way to write, use type, paste or clipboard"
        )),
    }
}
