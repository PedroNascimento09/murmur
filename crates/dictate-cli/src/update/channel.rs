// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
pub fn check_channel(value: &str) -> Result<String, String> {
    let wanted = value.trim().to_ascii_lowercase();
    if wanted == "preview" {
        return Ok("beta".to_string());
    }
    if CHANNELS.contains(&wanted.as_str()) {
        Ok(wanted)
    } else {
        Err(format!(
            "unknown update channel {value}, expected one of {}",
            CHANNELS.join(", ")
        ))
    }
}
pub fn feed_url(channel: &str) -> &'static str {
    if channel == "beta" || channel == "preview" {
        RELEASES
    } else {
        LATEST
    }
}
