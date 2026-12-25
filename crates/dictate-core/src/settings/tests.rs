// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

#[test]
fn a_marker_beside_the_executable_keeps_the_data_there() {
    let folder = std::env::temp_dir().join(format!("dictate-portable-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let exe = folder.join("dictate.exe");
    assert_eq!(portable_root(&exe), None);
    fs::write(folder.join("dictate.portable"), b"").unwrap();
    assert_eq!(portable_root(&exe), Some(folder.join("dictate-data")));
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn defaults_carry_the_documented_shortcut() {
    assert_eq!(Config::default().shortcut, DEFAULT_SHORTCUT);
    assert_eq!(Config::default().hands_free, DEFAULT_HANDS_FREE);
    assert_eq!(Config::default().panic_stop_shortcut, "Ctrl+Alt+Backspace");
    assert!(Config::default().tap_records);
    let saved = serde_json::to_value(Config::default()).unwrap();
    assert_eq!(saved["panic_stop_shortcut"], "Ctrl+Alt+Backspace");
    let disabled = Config {
        panic_stop_shortcut: String::new(),
        ..Config::default()
    };
    let round = serde_json::to_string(&disabled).unwrap();
    assert_eq!(
        serde_json::from_str::<Config>(&round)
            .unwrap()
            .panic_stop_shortcut,
        ""
    );
}

#[test]
fn old_configs_keep_working() {
    let config: Config =
        serde_json::from_str("{\"port\": 9000, \"to\": \"pt\", \"features\": {\"voice\": false}}")
            .unwrap();
    assert_eq!(config.port, 9000);
    assert_eq!(config.from, "en");
    assert!(config.dictation_enabled);
    let text = serde_json::to_string(&config).unwrap();
    assert_eq!(serde_json::from_str::<Config>(&text).unwrap(), config);
}

#[test]
fn debug_never_prints_a_secret() {
    let config = Config {
        writer_api_key: "sk-live-secret".to_string(),
        hf_token: "hf_secret".to_string(),
        ..Config::default()
    };
    let printed = format!("{config:?}");
    assert!(!printed.contains("sk-live-secret"));
    assert!(!printed.contains("hf_secret"));
    assert!(printed.contains("[REDACTED]"));
}

#[test]
fn one_mode_sets_the_three_acting_switches() {
    let mut config = Config::default();
    assert_eq!(config.agent_mode(), "drive");
    config.set_agent_mode("dry_run").unwrap();
    assert!(config.dry_run && !config.guide_mode && !config.silent_actions);
    config.set_agent_mode("background").unwrap();
    assert!(!config.dry_run && !config.guide_mode && config.silent_actions);
    assert!(config.set_agent_mode("fly").is_err());
    assert_eq!(config.agent_mode(), "background");
}

#[test]
fn frontier_mode_needs_a_saved_consent() {
    assert!(!Config::default().frontier_consent);
    assert!(!Config::default().skydive_mode);
}

#[test]
fn screen_memory_waits_for_consent() {
    let config = Config::default();
    assert!(!config.screen_memory_consent);
    assert!(!config.screen_memory_on());
    let allowed = Config {
        screen_memory_consent: true,
        ..Config::default()
    };
    assert!(allowed.screen_memory_on());
}

#[test]
fn excluded_apps_match_by_process_name() {
    let config = Config {
        excluded_apps: vec!["notepad".to_string(), "My Bank App.exe".to_string()],
        ..Config::default()
    };
    assert!(config.is_excluded("notepad"));
    assert!(config.is_excluded("Notepad.EXE"));
    assert!(config.is_excluded("C:\\Apps\\notepad.exe"));
    assert!(config.is_excluded("my bank app"));
    assert!(!config.is_excluded("chrome"));
    assert!(!config.is_excluded(""));
    assert!(!Config::default().is_excluded("notepad"));
    let round = serde_json::to_string(&config).unwrap();
    assert_eq!(
        serde_json::from_str::<Config>(&round)
            .unwrap()
            .excluded_apps,
        config.excluded_apps
    );
}

#[test]
fn a_guess_falls_back_to_the_spoken_language() {
    let config = Config {
        from: "pt".to_string(),
        ..Config::default()
    };
    assert_eq!(config.preferred_languages(), vec!["pt".to_string()]);
}
