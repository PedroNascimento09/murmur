// SPDX-License-Identifier: AGPL-3.0-only

pub struct Inputs {
    pub engine: Result<(), String>,
    pub stt: Result<(), String>,
    pub speech_ready: bool,
    pub microphone: Result<String, String>,
    pub writer_missing: Option<String>,
    pub window_front: bool,
    pub memory: String,
    pub mode: &'static str,
    pub screen: String,
    pub data_folder: Result<String, String>,
    pub egress: String,
    pub call: String,
    pub capture_error: Option<String>,
}

fn screen_detail(mode: &str, memory: bool) -> String {
    let capture = match mode {
        "dxgi" => "Screen capture is ready with DXGI duplication".to_string(),
        "gdi" => "Screen capture is ready with the GDI fallback".to_string(),
        _ if memory => {
            "Screen memory is on; capture starts when Murmur needs the screen".to_string()
        }
        _ => "Screen memory is off; Murmur captures the screen only for a screen question"
            .to_string(),
    };
    format!(
"{capture}. Murmur can see the display where the front window is. Screen capture pauses while a password manager window, an excluded app window or a Windows security prompt is visible on the captured screen. Frames stay in memory on this PC and are not saved; in local mode screen data never leaves this PC. A cloud screen question sends the image to the provider you chose."
    )
}

fn egress_detail(config: &dictate_core::settings::Config) -> String {
    let local = crate::writer::provider::normalize(&config.writer_provider) == "local";
    if config.skydive_mode {
        "Frontier mode is on. Screen and voice go to the provider you chose. Turn it off on the AI Writer page to stop that.".to_string()
    } else if local || !config.writer {
        "In local mode nothing is sent. Speech stays on this PC; a local AI model sees the screen on this PC only.".to_string()
    } else {
        "The provider you chose receives the request, a summary of the window in front, and only for a screen question the frame. Local speech stays on this PC.".to_string()
    }
}

fn call_detail(config: &dictate_core::settings::Config) -> String {
    if config.call_mute {
        "While a call app is in front, voice orders are refused so another voice cannot drive Murmur. Stop and pause still work.".to_string()
    } else {
        "Call mute is off. Voice orders run even while a call app is in front.".to_string()
    }
}

fn capture_error(eyes: &serde_json::Value) -> Option<String> {
    let error = eyes["error"].as_str()?.trim();
    (!error.is_empty()).then_some(error.chars().take(200).collect())
}

pub(crate) fn egress_json(config: &dictate_core::settings::Config) -> serde_json::Value {
    let provider = config.writer_provider.clone();
    let local = crate::writer::provider::normalize(&provider) == "local";
    let leaves = if config.skydive_mode {
        vec!["screen", "voice"]
    } else if local || !config.writer {
        vec![]
    } else {
        vec!["request", "window_summary"]
    };
    serde_json::json!({
        "provider": provider,
        "frontier_mode": config.skydive_mode,
        "leaves_this_pc": leaves,
        "local_speech_stays_local": true,
        "detail": egress_detail(config),
    })
}

fn mode_detail(mode: &str) -> String {
    match mode {
        "dry_run" => "Dry run is on: Murmur plans and answers, but does not act.".to_string(),
        "guide" => {
            "Guide mode is on: Murmur points at controls and never clicks or types.".to_string()
        }
        "background" => {
            "Background mode is on: Murmur works without moving your pointer.".to_string()
        }
        _ => "Drive mode is on: Murmur uses your mouse and keyboard.".to_string(),
    }
}

pub struct Check {
    pub label: &'static str,
    pub ok: bool,
    pub detail: String,
}

pub fn build(inputs: &Inputs) -> Vec<Check> {
    let checks = vec![
        Check {
            label: "Speech engine",
            ok: inputs.engine.is_ok(),
            detail: match &inputs.engine {
                Ok(()) => "The speech engine name is valid.".to_string(),
                Err(error) => error.clone(),
            },
        },
        Check {
            label: "Speech recogniser",
            ok: inputs.stt.is_ok(),
            detail: match &inputs.stt {
                Ok(()) => "The speech recogniser name is valid.".to_string(),
                Err(error) => error.clone(),
            },
        },
        Check {
            label: "Speech model",
            ok: inputs.speech_ready,
            detail: if inputs.speech_ready {
                "A speech model is installed on this computer.".to_string()
            } else {
                "No speech model is installed. Open the app, go to the Dictation page, and install one."
                    .to_string()
            },
        },
        Check {
            label: "Microphone",
            ok: inputs.microphone.is_ok(),
            detail: match &inputs.microphone {
                Ok(name) if name.is_empty() => {
                    "Murmur will listen to the system default microphone.".to_string()
                }
                Ok(name) => format!("Murmur will listen to {name}."),
                Err(error) => error.clone(),
            },
        },
        Check {
            label: "AI Writer model",
            ok: inputs.writer_missing.is_none(),
            detail: match &inputs.writer_missing {
                None => "The AI Writer model or provider is ready.".to_string(),
                Some(missing) => missing.clone(),
            },
        },
        Check {
            label: "Window in front",
            ok: inputs.window_front,
            detail: if inputs.window_front {
                "A window is in front, so Murmur can type into it.".to_string()
            } else {
                "No window is in front right now. Bring a window to the front, then try again."
                    .to_string()
            },
        },
        Check {
            label: "Computer memory",
            ok: true,
            detail: format!("This computer has {}.", inputs.memory),
        },
        Check {
            label: "Mode",
            ok: true,
            detail: mode_detail(inputs.mode),
        },
        Check {
            label: "Screen access",
            ok: true,
            detail: inputs.screen.clone(),
        },
        Check {
            label: "What leaves this PC",
            ok: true,
            detail: inputs.egress.clone(),
        },
        Check {
            label: "Voice orders during a call",
            ok: true,
            detail: inputs.call.clone(),
        },
        Check {
            label: "Screen capture",
            ok: inputs.capture_error.is_none(),
            detail: match &inputs.capture_error {
                None => "Screen capture is working.".to_string(),
                Some(error) => error.clone(),
            },
        },
        Check {
            label: "Data folder",
            ok: inputs.data_folder.is_ok(),
            detail: match &inputs.data_folder {
                Ok(detail) => detail.clone(),
                Err(error) => error.clone(),
            },
        },
    ];
    checks
}

pub fn report() -> Vec<Check> {
    let config = crate::config::load();
    let eyes = crate::eyes::status();
    let mode = eyes["last"]["source"]
        .as_str()
        .or_else(|| eyes["mode"].as_str())
        .unwrap_or("off")
        .to_string();
    let root = crate::config::data_root();
    let data_folder = match std::fs::metadata(&root) {
        Ok(meta) if meta.is_dir() => Ok(format!(
            "Your data is in {}. Nothing there leaves this PC.",
            root.display()
        )),
        Ok(_) => Err(format!(
            "{} is not a folder. Rename it or move it, then run this check again.",
            root.display()
        )),
        Err(_) => Err(format!(
            "The data folder {} is missing. Start Murmur once so it creates the folder.",
            root.display()
        )),
    };
    build(&Inputs {
        egress: egress_detail(&config),
        call: call_detail(&config),
        capture_error: capture_error(&eyes),
        engine: crate::config::check_engine(&config.engine),
        stt: crate::config::check_stt(&config.stt),
        speech_ready: crate::models::dictation_ready(),
        microphone: crate::config::check_microphone(&config.microphone),
        writer_missing: crate::writer::provider::missing(),
        window_front: crate::screen::foreground().is_some(),
        memory: crate::devices::memory_label(crate::devices::detect().memory_bytes),
        mode: config.agent_mode(),
        screen: screen_detail(&mode, config.screen_memory_on()),
        data_folder,
    })
}

pub fn json() -> serde_json::Value {
    let checks = report();
    let failed = checks.iter().filter(|check| !check.ok).count();
    serde_json::json!({
        "ok": failed == 0,
        "failed": failed,
        "checks": checks
            .iter()
            .map(|check| serde_json::json!({
                "label": check.label,
                "ok": check.ok,
                "detail": check.detail,
            }))
            .collect::<Vec<_>>(),
    })
}

/// Writes the same readiness report to `readiness.json` in the data folder,
/// with no keys, audio or typed text, so other programs can read what is
/// missing. Returns the path written.
pub fn publish() -> std::io::Result<std::path::PathBuf> {
    let path = crate::config::data_root().join("readiness.json");
    let report = json();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, report.to_string())?;
    Ok(path)
}

pub(crate) fn command() -> Result<(), String> {
    println!("Murmur {VERSION} - health check", VERSION = crate::VERSION);
    let checks = report();
    let _ = publish();
    let mut failed = 0;
    for check in &checks {
        if check.ok {
            println!("ok   {} - {}", check.label, check.detail);
        } else {
            failed += 1;
            println!("fix  {} - {}", check.label, check.detail);
        }
    }
    println!();
    if failed == 0 {
        println!("Everything is ready.");
    } else {
        println!("{failed} thing(s) need attention. Fix them above, then run this again.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{build, screen_detail, Inputs};

    fn good() -> Inputs {
        Inputs {
            engine: Ok(()),
            stt: Ok(()),
            speech_ready: true,
            microphone: Ok("the system default microphone".to_string()),
            writer_missing: None,
            window_front: true,
            memory: "16 GB of memory".to_string(),
            mode: "drive",
            screen: screen_detail("off", true),
            data_folder: Ok("Your data is in a folder.".to_string()),
            egress: "In local mode nothing is sent.".to_string(),
            call: "Voice orders are refused during a call.".to_string(),
            capture_error: None,
        }
    }

    #[test]
    fn a_healthy_computer_has_no_fixes() {
        let checks = build(&good());
        assert!(checks.iter().all(|check| check.ok));
    }

    #[test]
    fn each_problem_names_a_fix_in_plain_words() {
        let checks = build(&Inputs {
            engine: Err("the engine name is not known".to_string()),
            stt: Ok(()),
            speech_ready: false,
            microphone: Err("the microphone name is not known".to_string()),
            writer_missing: Some("no model is ready".to_string()),
            window_front: false,
            memory: "8 GB of memory".to_string(),
            mode: "dry_run",
            screen: screen_detail("dxgi", true),
            egress: "In local mode nothing is sent.".to_string(),
            call: "Voice orders are refused during a call.".to_string(),
            capture_error: Some(
                "Screen capture failed. Check Screen Recording permission.".to_string(),
            ),
            data_folder: Err(
                "The data folder is missing. Start Murmur once so it creates the folder."
                    .to_string(),
            ),
        });
        let failed: Vec<_> = checks.iter().filter(|check| !check.ok).collect();
        assert_eq!(failed.len(), 7);
        assert!(checks
            .iter()
            .any(|check| check.label == "Screen access"
                && check.detail.contains("never leaves this PC")));
        assert!(failed
            .iter()
            .any(|check| check.label == "Data folder" && check.detail.contains("Start Murmur")));
        assert!(failed
            .iter()
            .any(|check| check.label == "Speech model" && check.detail.contains("Dictation page")));
        assert!(failed
            .iter()
            .any(|check| check.label == "AI Writer model" && check.detail == "no model is ready"));
        assert!(failed
            .iter()
            .any(|check| check.label == "Screen capture"
                && check.detail.contains("Screen Recording")));
        assert!(checks
            .iter()
            .find(|check| check.label == "Mode")
            .is_some_and(|check| check.ok && check.detail.contains("does not act")));
    }
}
