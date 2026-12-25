// SPDX-License-Identifier: AGPL-3.0-only
use std::io::{Read, Write};
use std::process::{Command, Stdio};

use dictate_core::settings::Intelligence;
use serde_json::Value;

pub const MODES: [&str; 4] = ["off", "auto", "local", "cloud"];
/// Maps the cleanup level names people see to the stored values. `none` and
/// `off` keep the words, and `medium` rewrites with the model.
pub fn normalize_clean(value: &str) -> Option<&'static str> {
    match value.trim().to_ascii_lowercase().as_str() {
        "off" | "none" | "original" | "keep" => Some("original"),
        "light" => Some("light"),
        "medium" | "intelligent" | "full" => Some("intelligent"),
        _ => None,
    }
}
pub const PROVIDERS: [&str; 13] = [
    "openai",
    "openrouter",
    "groq",
    "together",
    "deepseek",
    "mistral",
    "xai",
    "moonshot",
    "cerebras",
    "fireworks",
    "anthropic",
    "gemini",
    "compatible",
];
const MAX_URL: usize = 200;
const MAX_MODEL: usize = 64;
const MAX_PROMPT: usize = 600;

pub fn check(settings: &Intelligence) -> Result<(), String> {
    if !MODES.contains(&settings.mode.as_str()) {
        return Err(format!(
            "unknown cleanup engine {}, expected one of {}",
            settings.mode,
            MODES.join(", ")
        ));
    }
    if normalize_clean(&settings.clean).is_none() {
        return Err(format!(
            "unknown cleanup level {}, expected one of off, light, medium",
            settings.clean
        ));
    }
    if !settings.provider.is_empty() && !PROVIDERS.contains(&settings.provider.as_str()) {
        return Err(format!(
            "unknown provider {}, expected one of {}",
            settings.provider,
            PROVIDERS.join(", ")
        ));
    }
    check_model(&settings.model)?;
    check_model(&settings.local_model)?;
    check_url("the local model address", &settings.local_url)?;
    check_url("the compatible server address", &settings.base_url)?;
    if settings.provider == "compatible" && settings.base_url.is_empty() {
        return Err("the compatible provider needs a server address".to_string());
    }
    check_prompt(&settings.prompt)?;
    Ok(())
}

fn check_prompt(prompt: &str) -> Result<(), String> {
    if prompt.chars().count() > MAX_PROMPT {
        return Err(format!(
            "those instructions are longer than {MAX_PROMPT} characters"
        ));
    }
    if prompt
        .chars()
        .any(|character| character.is_control() && character != '\n' && character != '\t')
    {
        return Err("those instructions can only carry text".to_string());
    }
    Ok(())
}

fn check_model(model: &str) -> Result<(), String> {
    if model.len() > MAX_MODEL {
        return Err("that model name is too long".to_string());
    }
    let allowed =
        |character: char| character.is_ascii_alphanumeric() || "._:/-".contains(character);
    if !model.chars().all(allowed) {
        return Err(format!(
            "{model} can only carry letters, digits, dots, dashes, colons and slashes"
        ));
    }
    Ok(())
}

pub(crate) fn check_url(label: &str, url: &str) -> Result<(), String> {
    if url.is_empty() {
        return Ok(());
    }
    if url.len() > MAX_URL {
        return Err(format!("{label} is too long"));
    }
    if let Some(rest) = url.strip_prefix("https://") {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        let host_and_port = authority.rsplit('@').next().unwrap_or("");
        let host = match host_and_port.strip_prefix('[') {
            Some(inner) => inner.split(']').next().unwrap_or(""),
            None => host_and_port.split(':').next().unwrap_or(""),
        };
        if !host.is_empty() {
            return Ok(());
        }
        return Err(format!("{label} needs a site name after https://"));
    }
    let Some(rest) = url.strip_prefix("http://") else {
        return Err(format!(
            "{label} must start with https://, or http:// for a server on this machine"
        ));
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_and_port = authority.rsplit('@').next().unwrap_or("");
    let host = match host_and_port.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or(""),
        None => host_and_port.split(':').next().unwrap_or(""),
    };
    if matches!(host, "localhost" | "127.0.0.1" | "::1") {
        Ok(())
    } else {
        Err(format!(
            "{label} over http:// is only allowed on this machine; use https:// for a server elsewhere"
        ))
    }
}

pub fn status() -> Value {
    run(&serde_json::json!({ "action": "status" }))
        .unwrap_or_else(|error| serde_json::json!({ "error": error }))
}

/// The status starts a Python process. The Cleanup page asks for it when it
/// opens, so keep the answer for a moment.
const STATUS_TTL: std::time::Duration = std::time::Duration::from_secs(30);
static STATUS: std::sync::Mutex<Option<(std::time::Instant, Value)>> = std::sync::Mutex::new(None);

pub fn status_cached() -> Value {
    if let Ok(cache) = STATUS.lock() {
        if let Some((at, value)) = cache.as_ref() {
            if at.elapsed() < STATUS_TTL {
                return value.clone();
            }
        }
    }
    let value = status();
    if let Ok(mut cache) = STATUS.lock() {
        *cache = Some((std::time::Instant::now(), value.clone()));
    }
    value
}

pub fn forget_status() {
    if let Ok(mut cache) = STATUS.lock() {
        *cache = None;
    }
}

/// The AI servers and agent tools on this computer that cleanup can use.
pub fn discover() -> Value {
    crate::writer::provider::discover()
}

pub fn state_json(settings: &Intelligence, status: &Value) -> String {
    let mut state = serde_json::Map::new();
    state.insert(
        "settings".to_string(),
        serde_json::to_value(settings).unwrap_or(Value::Null),
    );
    for key in ["store", "providers", "error"] {
        if let Some(value) = status.get(key) {
            state.insert(key.to_string(), value.clone());
        }
    }
    Value::Object(state).to_string()
}

pub fn run(request: &Value) -> Result<Value, String> {
    let mut command = engine()?;
    let mut child = command
        .env("DICTATE_MODELS_DIR", crate::models::models_root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|error| format!("cannot start the engine: {error}"))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "the engine did not open its input".to_string())?;
    writeln!(stdin, "{request}").map_err(|error| format!("cannot reach the engine: {error}"))?;
    drop(stdin);
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "the engine did not open its output".to_string())?;
    let mut answer = String::new();
    stdout
        .read_to_string(&mut answer)
        .map_err(|error| format!("cannot read the engine: {error}"))?;
    child
        .wait()
        .map_err(|error| format!("the engine did not finish: {error}"))?;
    serde_json::from_str(answer.trim())
        .map_err(|error| format!("the engine answered with something else: {error}"))
}

fn engine() -> Result<Command, String> {
    let configured = crate::models::cascade_dir();
    let directory = std::path::absolute(&configured).unwrap_or(configured);
    if !directory.join("dictate_cascade").is_dir() {
        return Err(format!(
            "cannot find {}; these settings need the engine beside Murmur",
            directory.display()
        ));
    }
    let configured = crate::sidecar::python_for(&directory);
    let python =
        std::path::absolute(&configured).unwrap_or_else(|_| std::path::PathBuf::from(configured));
    let mut command = crate::quiet::command(python);
    command
        .arg("-c")
        .arg("import sys; sys.path.insert(0, sys.argv[1]); from dictate_cascade import admin; raise SystemExit(admin.main())")
        .arg(&directory)
        .env("PYTHONPATH", &directory)
        .current_dir(&directory);
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Intelligence {
        Intelligence::default()
    }

    #[test]
    fn the_defaults_are_accepted() {
        assert!(check(&settings()).is_ok());
    }

    #[test]
    fn an_unknown_mode_is_refused() {
        let wanted = Intelligence {
            mode: "smart".to_string(),
            ..settings()
        };
        assert!(check(&wanted).is_err());
    }

    #[test]
    fn an_unknown_cleanup_amount_is_refused() {
        let wanted = Intelligence {
            clean: "aggressive".to_string(),
            ..settings()
        };
        assert!(check(&wanted).is_err());
    }

    #[test]
    fn the_cleanup_level_names_map_to_the_stored_levels() {
        assert_eq!(normalize_clean("off"), Some("original"));
        assert_eq!(normalize_clean("None"), Some("original"));
        assert_eq!(normalize_clean("keep"), Some("original"));
        assert_eq!(normalize_clean("light"), Some("light"));
        assert_eq!(normalize_clean("medium"), Some("intelligent"));
        assert_eq!(normalize_clean("intelligent"), Some("intelligent"));
        assert_eq!(normalize_clean("aggressive"), None);
        let wanted = Intelligence {
            clean: "medium".to_string(),
            ..settings()
        };
        assert!(check(&wanted).is_ok());
    }

    #[test]
    fn an_unknown_provider_is_refused() {
        let wanted = Intelligence {
            provider: "someone".to_string(),
            ..settings()
        };
        assert!(check(&wanted).is_err());
    }

    #[test]
    fn a_compatible_provider_needs_an_address() {
        let wanted = Intelligence {
            provider: "compatible".to_string(),
            ..settings()
        };
        assert!(check(&wanted).is_err());
    }

    #[test]
    fn loopback_over_plain_http_is_allowed() {
        for url in [
            "http://127.0.0.1:8080/v1/chat/completions",
            "http://localhost:1234/v1",
            "http://[::1]:8000/v1",
        ] {
            assert!(check(&Intelligence {
                local_url: url.to_string(),
                ..settings()
            })
            .is_ok());
        }
    }

    #[test]
    fn a_plain_connection_to_another_machine_is_refused() {
        for url in [
            "http://example.com/v1",
            "http://127.0.0.1.example.com/v1",
            "http://192.168.1.10:8080/v1",
        ] {
            assert!(check(&Intelligence {
                base_url: url.to_string(),
                ..settings()
            })
            .is_err());
        }
    }

    #[test]
    fn https_is_allowed_anywhere() {
        assert!(check(&Intelligence {
            provider: "compatible".to_string(),
            base_url: "https://api.example.com/v1".to_string(),
            ..settings()
        })
        .is_ok());
        for bad in [
            "https://",
            "https:///v1",
            "https://:443/v1",
            "https://user@/v1",
        ] {
            assert!(
                check(&Intelligence {
                    provider: "compatible".to_string(),
                    base_url: bad.to_string(),
                    ..settings()
                })
                .is_err(),
                "{bad} should be refused"
            );
        }
    }

    #[test]
    fn a_model_name_cannot_carry_spaces_or_quotes() {
        assert!(check(&Intelligence {
            model: "gpt 4o".to_string(),
            ..settings()
        })
        .is_err());
        assert!(check(&Intelligence {
            model: "gpt-4o-mini".to_string(),
            ..settings()
        })
        .is_ok());
    }

    #[test]
    fn instructions_are_limited_in_length() {
        assert!(check(&Intelligence {
            prompt: "x".repeat(MAX_PROMPT),
            ..settings()
        })
        .is_ok());
        assert!(check(&Intelligence {
            prompt: "x".repeat(MAX_PROMPT + 1),
            ..settings()
        })
        .is_err());
    }

    #[test]
    fn instructions_cannot_carry_control_characters() {
        assert!(check(&Intelligence {
            prompt: "one line\nanother line\tindented".to_string(),
            ..settings()
        })
        .is_ok());
        assert!(check(&Intelligence {
            prompt: "a bell\u{7}".to_string(),
            ..settings()
        })
        .is_err());
    }

    #[test]
    fn discovery_lists_local_servers_and_tools() {
        let found = discover();
        assert!(found.get("servers").is_some_and(Value::is_array));
        let tools = found["tools"].as_array().expect("tools is a list");
        assert!(tools.iter().any(|tool| tool["name"] == "claude"));
        assert!(tools.iter().all(|tool| tool["found"].is_boolean()));
    }
}
