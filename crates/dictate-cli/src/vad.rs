// SPDX-License-Identifier: AGPL-3.0-only
pub const MODES: [&str; 3] = ["silero", "energy", "off"];

pub fn check(value: &str) -> Result<String, String> {
    let wanted = value.trim().to_ascii_lowercase();
    if MODES.contains(&wanted.as_str()) {
        Ok(wanted)
    } else {
        Err(format!(
            "{wanted} is not a speech detector; pick silero, energy or off"
        ))
    }
}

pub fn configure() -> Result<String, String> {
    let stored = crate::config::load();
    let mode = check(&stored.vad)?;
    std::env::set_var("DICTATE_CASCADE_VAD", &mode);
    Ok(mode)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_three_detectors_are_accepted() {
        for mode in ["silero", "energy", "off"] {
            assert_eq!(check(mode).unwrap(), mode);
        }
        assert_eq!(check("  SILERO ").unwrap(), "silero");
        assert!(check("webrtc").is_err());
        assert!(check("").is_err());
    }

    #[test]
    fn the_default_is_the_model_and_not_the_volume() {
        assert_eq!(dictate_core::settings::Config::default().vad, "silero");
    }
}
