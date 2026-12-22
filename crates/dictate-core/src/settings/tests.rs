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
    assert!(Config::default().tap_records);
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
fn a_guess_falls_back_to_the_spoken_language() {
    let config = Config {
        from: "pt".to_string(),
        ..Config::default()
    };
    assert_eq!(config.preferred_languages(), vec!["pt".to_string()]);
}
