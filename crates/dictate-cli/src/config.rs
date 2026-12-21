// SPDX-License-Identifier: AGPL-3.0-only
#![allow(dead_code)]
pub use dictate_core::settings::{data_root, load, path, save};

/// Hands the Hugging Face token from the settings to an engine that may have to
/// fetch gated weights, and leaves a run without a token untouched.
pub fn apply_huggingface(command: &mut std::process::Command) {
    let config = load();
    let token = config.hf_token.trim();
    if token.is_empty() {
        return;
    }
    command
        .env("HF_TOKEN", token)
        .env("HUGGING_FACE_HUB_TOKEN", token);
}

#[cfg(test)]
pub use dictate_core::settings::Config;

pub use crate::models::IDS as RECOGNISERS;

/// What the engine is started with for a recogniser named in the settings:
/// the backend and, for Whisper, the size faster-whisper loads.
pub fn recogniser(id: &str) -> (&'static str, Option<&'static str>) {
    match id {
        "parakeet" => ("parakeet", None),
        "parakeet-v2" => ("parakeet-v2", None),
        "moonshine-base" => ("moonshine", Some("base")),
        "moonshine-tiny" => ("moonshine", Some("tiny")),
        "sensevoice" => ("sensevoice", None),
        "whisper-torch-large-v3-turbo" => ("torch-whisper", Some("large-v3-turbo")),
        "whisper-torch-large-v3" => ("torch-whisper", Some("large-v3")),
        "whisperx" => ("whisperx", Some("base")),
        "whispercpp" => ("whispercpp", None),
        "sherpa-whisper-tiny" => ("sherpa-whisper", None),
        "whisper-tiny" => ("whisper", Some("tiny")),
        "whisper-small" => ("whisper", Some("small")),
        "whisper-medium" => ("whisper", Some("medium")),
        "whisper-large-v2" => ("whisper", Some("large-v2")),
        "whisper-large-v3" => ("whisper", Some("large-v3")),
        "whisper-large-v3-turbo" => ("whisper", Some("large-v3-turbo")),
        "whisper-distil-large-v3" => ("whisper", Some("distil-large-v3")),
        _ => ("whisper", Some("base")),
    }
}

/// The variables a sidecar is started with so the chosen recogniser is the one
/// that runs, whichever family it belongs to.
pub fn engine_variables(chosen: &str) -> Vec<(&'static str, String)> {
    let (backend, size) = recogniser(chosen);
    let mut pairs = vec![("DICTATE_CASCADE_STT", backend.to_string())];
    if let Some(size) = size {
        pairs.push(("DICTATE_CASCADE_MODEL", size.to_string()));
    }
    pairs
}

pub fn check_engine(value: &str) -> Result<(), String> {
    if matches!(value, "cascade" | "echo") {
        Ok(())
    } else {
        Err(format!("unknown engine: {value}, expected echo or cascade"))
    }
}

pub fn check_stt(value: &str) -> Result<(), String> {
    if RECOGNISERS.contains(&value) {
        Ok(())
    } else {
        Err(format!(
            "unknown recogniser {value}, expected one of {}",
            RECOGNISERS.join(", ")
        ))
    }
}

pub fn check_language(value: &str) -> bool {
    value.len() == 2
        && value
            .chars()
            .all(|character| character.is_ascii_alphabetic())
}

pub fn check_microphone(value: &str) -> Result<String, String> {
    let wanted = value.trim();
    if wanted.is_empty() || matches!(wanted.to_ascii_lowercase().as_str(), "default" | "auto") {
        return Ok(String::new());
    }
    if wanted.chars().count() > 120 {
        return Err("that microphone name is longer than Dictate can store".to_string());
    }
    if wanted.chars().any(char::is_control) {
        return Err("that microphone name has characters Dictate cannot use".to_string());
    }
    Ok(wanted.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_recogniser_the_settings_accept_has_a_model() {
        for id in RECOGNISERS {
            assert!(
                crate::models::spec(id).is_some(),
                "{id} is accepted and not declared in models"
            );
        }
    }

    #[test]
    fn a_recogniser_reaches_the_engine_as_a_backend_and_a_size() {
        assert_eq!(recogniser("parakeet"), ("parakeet", None));
        assert_eq!(recogniser("whisper"), ("whisper", Some("base")));
        assert_eq!(recogniser("whisper-tiny"), ("whisper", Some("tiny")));
        assert_eq!(
            recogniser("whisper-large-v3"),
            ("whisper", Some("large-v3"))
        );
        assert_eq!(recogniser("moonshine-base"), ("moonshine", Some("base")));
        assert_eq!(
            recogniser("whisper-torch-large-v3"),
            ("torch-whisper", Some("large-v3"))
        );
        assert_eq!(recogniser("sherpa-whisper-tiny"), ("sherpa-whisper", None));
    }

    #[test]
    fn the_chosen_recogniser_is_what_the_engine_is_told_to_load() {
        assert_eq!(
            engine_variables("whisper-distil-large-v3"),
            vec![
                ("DICTATE_CASCADE_STT", "whisper".to_string()),
                ("DICTATE_CASCADE_MODEL", "distil-large-v3".to_string()),
            ]
        );
        assert_eq!(
            engine_variables("parakeet"),
            vec![("DICTATE_CASCADE_STT", "parakeet".to_string())]
        );
    }

    #[test]
    fn defaults_match_the_documented_settings() {
        let config = Config::default();
        assert_eq!(config.engine, "cascade");
        assert_eq!(config.from, "en");
        assert_eq!(config.port, 8787);
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let config: Config = serde_json::from_str("{\"port\": 9000}").unwrap();
        assert_eq!(config.port, 9000);
        assert_eq!(config.engine, "cascade");
    }

    #[test]
    fn round_trips_through_json() {
        let config = Config {
            engine: "sidecar".to_string(),
            stt: "whisper".to_string(),
            from: "pt".to_string(),
            style: "casual".to_string(),
            snippets: Default::default(),
            shortcut: "Ctrl+Shift+D".to_string(),
            hands_free: "Ctrl+Alt+Shift+D".to_string(),
            command: "Ctrl+Alt+M".to_string(),
            copy_shortcut: "Ctrl+Alt+F10".to_string(),
            undo: "Ctrl+Alt+Z".to_string(),
            name: "Ana".to_string(),
            ..Config::default()
        };
        let text = serde_json::to_string(&config).unwrap();
        assert_eq!(serde_json::from_str::<Config>(&text).unwrap(), config);
    }

    #[test]
    fn only_the_two_engines_are_accepted() {
        assert!(check_engine("cascade").is_ok());
        assert!(check_engine("echo").is_ok());
        assert!(check_engine("sidecar").is_err());
        assert!(check_engine("").is_err());
    }
}
