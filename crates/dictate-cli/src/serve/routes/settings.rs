// SPDX-License-Identifier: AGPL-3.0-only
use super::super::auth::authorised;
use super::super::http::{error_json, respond_json, Stream};
use super::super::session::Session;
use super::super::{text_field, Flow, VERSION};
use dictate_core::settings::Intelligence;

pub(crate) fn route(
    method: &str,
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
    body: &[u8],
    session: &Session,
) -> Option<Result<Flow, String>> {
    let known = matches!(
        (method, path),
        ("GET" | "POST", "/settings")
            | ("GET" | "POST", "/autostart")
            | ("GET" | "POST", "/intelligence")
            | ("GET", "/intelligence/discover")
            | (
                "POST",
                "/intelligence/test" | "/intelligence/key" | "/intelligence/key/delete"
            )
            | ("POST", "/huggingface")
    );
    if !known {
        return None;
    }
    let guarded = method == "POST" || (method == "GET" && path == "/intelligence/discover");
    if guarded && !authorised(headers, token) {
        return Some(
            respond_json(stream, "401 Unauthorized", &error_json("wrong token"))
                .map(|()| Flow::Serve),
        );
    }
    Some(match (method, path) {
        ("GET", "/settings") => settings_json(stream),
        ("POST", "/settings") => save_settings(stream, body, session),
        ("GET", "/autostart") => {
            respond_json(stream, "200 OK", &crate::autostart_cmd::state_json())
                .map(|()| Flow::Serve)
        }
        ("POST", "/autostart") => autostart(stream, body),
        ("GET", "/intelligence") => intelligence_state(stream),
        ("GET", "/intelligence/discover") => respond_json(
            stream,
            "200 OK",
            &crate::intelligence::discover().to_string(),
        )
        .map(|()| Flow::Serve),
        ("POST", "/intelligence") => save_intelligence(stream, body),
        ("POST", "/intelligence/test") => intelligence_test(stream),
        ("POST", "/intelligence/key") => intelligence_key(stream, body, true),
        ("POST", "/intelligence/key/delete") => intelligence_key(stream, body, false),
        _ => huggingface(stream, body),
    })
}

fn full_settings() -> serde_json::Value {
    let config = crate::config::load();
    let mut value = serde_json::to_value(&config).unwrap_or_else(|_| serde_json::json!({}));
    value["version"] = serde_json::json!(VERSION);
    let login = dictate_core::autostart::entry();
    value["autostart"] = serde_json::json!(login.is_some());
    value["autostart_entry"] = serde_json::json!(login.unwrap_or_default());
    value["models_ready"] = serde_json::json!(crate::models::ready());
    value["writer_api_key"] = serde_json::json!("");
    value["writer_api_key_set"] = serde_json::json!(!config.writer_api_key.trim().is_empty());
    value["hf_token"] = serde_json::json!("");
    value["hf_token_set"] = serde_json::json!(!config.hf_token.trim().is_empty());
    value
}

fn settings_json(stream: &mut dyn Stream) -> Result<Flow, String> {
    respond_json(stream, "200 OK", &full_settings().to_string()).map(|()| Flow::Serve)
}

fn fail(stream: &mut dyn Stream, status: &str, message: &str) -> Result<Flow, String> {
    respond_json(stream, status, &error_json(message)).map(|()| Flow::Serve)
}

fn save_settings(stream: &mut dyn Stream, body: &[u8], session: &Session) -> Result<Flow, String> {
    let request: serde_json::Value = match serde_json::from_slice(body) {
        Ok(request) => request,
        Err(error) => return fail(stream, "400 Bad Request", &error.to_string()),
    };
    let Some(fields) = request.as_object() else {
        return fail(stream, "400 Bad Request", "settings must be a JSON object");
    };
    let mut config = crate::config::load();
    let previous = config.clone();
    let mut autostart_turn: Option<bool> = None;
    let mut writer_provider_given: Option<String> = None;
    let mut writer_key_given = false;

    for (key, value) in fields {
        match key.as_str() {
            "agent_mode" => {
                if let Some(text) = value.as_str() {
                    if let Err(message) = config.set_agent_mode(text.trim()) {
                        return fail(stream, "400 Bad Request", &message);
                    }
                }
            }
            "engine" => {
                if let Some(text) = value.as_str() {
                    let text = text.trim();
                    if let Err(message) = crate::config::check_engine(text) {
                        return fail(stream, "400 Bad Request", &message);
                    }
                    config.engine = text.to_string();
                }
            }
            "stt" => {
                if let Some(text) = value.as_str() {
                    if let Err(message) = crate::config::check_stt(text) {
                        return fail(stream, "400 Bad Request", &message);
                    }
                    config.stt = text.to_string();
                }
            }
            "from" => {
                if let Some(text) = value.as_str() {
                    let code = text.trim().to_ascii_lowercase();
                    if !crate::config::check_language(&code) {
                        return fail(
                            stream,
                            "400 Bad Request",
                            "the spoken language needs a two letter code",
                        );
                    }
                    config.from = code;
                }
            }
            "style" => {
                if let Some(text) = value.as_str() {
                    let style = text.trim().to_ascii_lowercase();
                    if !style.is_empty() && !crate::style::is_known(&style) {
                        return fail(
                            stream,
                            "400 Bad Request",
                            "style needs formal, casual or excited",
                        );
                    }
                    config.style = style;
                }
            }
            "app_styles" => {
                let Some(map) = value.as_object() else {
                    return fail(stream, "400 Bad Request", "app_styles must be an object");
                };
                let mut updated = std::collections::BTreeMap::new();
                for (process, style) in map {
                    let key = process.trim().to_ascii_lowercase();
                    let Some(text) = style.as_str() else {
                        return fail(stream, "400 Bad Request", "app style values must be text");
                    };
                    let chosen = text.trim().to_ascii_lowercase();
                    if key.is_empty() || !crate::style::is_app_value(&chosen) {
                        return fail(
                            stream,
                            "400 Bad Request",
                            "app_styles needs process names with formal, casual, excited, technical or off",
                        );
                    }
                    if !chosen.is_empty() {
                        updated.insert(key, chosen);
                    }
                }
                config.app_styles = updated;
            }
            "app_instructions" => {
                let Some(map) = value.as_object() else {
                    return fail(
                        stream,
                        "400 Bad Request",
                        "app_instructions must be an object",
                    );
                };
                let mut updated = std::collections::BTreeMap::new();
                for (process, note) in map {
                    let key = process.trim().to_ascii_lowercase();
                    let Some(text) = note.as_str() else {
                        return fail(
                            stream,
                            "400 Bad Request",
                            "app instruction values must be text",
                        );
                    };
                    let text = text.trim();
                    if key.is_empty()
                        || key.chars().count() > 120
                        || key.chars().any(char::is_control)
                        || text.chars().count() > 2000
                    {
                        return fail(
                            stream,
                            "400 Bad Request",
                            "app_instructions needs process names with notes up to 2000 characters",
                        );
                    }
                    if !text.is_empty() {
                        updated.insert(key, text.to_string());
                    }
                }
                config.app_instructions = updated;
            }
            "excluded_apps" => {
                let Some(list) = value.as_array() else {
                    return fail(
                        stream,
                        "400 Bad Request",
                        "excluded_apps must be a list of names",
                    );
                };
                let mut updated = Vec::new();
                for app in list {
                    let Some(text) = app.as_str() else {
                        return fail(stream, "400 Bad Request", "excluded app names must be text");
                    };
                    let text = text.trim();
                    if !text.is_empty()
                        && text.chars().count() <= 120
                        && !text.chars().any(char::is_control)
                        && !updated.contains(&text.to_string())
                    {
                        updated.push(text.to_string());
                    }
                }
                if updated.len() > 50 {
                    return fail(
                        stream,
                        "400 Bad Request",
                        "excluded_apps takes up to 50 names",
                    );
                }
                config.excluded_apps = updated;
            }
            "shortcut" | "hands_free" | "command" | "undo" => {
                if let Some(text) = value.as_str() {
                    if let Err(message) = dictate_core::Shortcut::parse(text) {
                        return fail(stream, "400 Bad Request", &message);
                    }
                    let text = text.trim().to_string();
                    match key.as_str() {
                        "shortcut" => config.shortcut = text,
                        "hands_free" => config.hands_free = text,
                        "command" => config.command = text,
                        _ => config.undo = text,
                    }
                }
            }
            "panic_stop_shortcut" => {
                if let Some(text) = value.as_str() {
                    if let Err(message) = dictate_core::Shortcut::optional(text) {
                        return fail(stream, "400 Bad Request", &message);
                    }
                    config.panic_stop_shortcut = text.trim().to_string();
                }
            }
            "copy_shortcut" => {
                if let Some(text) = value.as_str() {
                    let text = text.trim();
                    if !text.is_empty() {
                        if let Err(message) = dictate_core::Shortcut::parse(text) {
                            return fail(stream, "400 Bad Request", &message);
                        }
                    }
                    config.copy_shortcut = text.to_string();
                }
            }
            "name" | "locale" | "update_channel" | "writer_device" => {
                if let Some(text) = value.as_str() {
                    let text = text.trim().to_string();
                    match key.as_str() {
                        "name" => config.name = text,
                        "locale" => config.locale = text,
                        "writer_device" => config.writer_device = text,
                        _ => match crate::update::check_channel(&text) {
                            Ok(channel) => config.update_channel = channel,
                            Err(message) => return fail(stream, "400 Bad Request", &message),
                        },
                    }
                }
            }
            "writer_provider" => {
                if let Some(text) = value.as_str() {
                    config.writer_provider = text.trim().to_ascii_lowercase();
                    writer_provider_given = Some(config.writer_provider.clone());
                }
            }
            "writer_base_url" => {
                if let Some(text) = value.as_str() {
                    config.writer_base_url = text.trim().chars().take(500).collect();
                }
            }
            "writer_model" => {
                if let Some(text) = value.as_str() {
                    config.writer_model = text.trim().chars().take(150).collect();
                }
            }
            "writer_command" => {
                if let Some(text) = value.as_str() {
                    config.writer_command = text.trim().chars().take(400).collect();
                }
            }
            "writer_vision" => {
                if let Some(text) = value.as_str() {
                    let mode = text.trim().to_ascii_lowercase();
                    if !matches!(mode.as_str(), "" | "auto" | "on" | "off") {
                        return fail(
                            stream,
                            "400 Bad Request",
                            "the screen vision setting needs auto, on or off",
                        );
                    }
                    config.writer_vision = mode;
                }
            }
            "vision_model" => {
                if let Some(text) = value.as_str() {
                    let id = text.trim().to_ascii_lowercase();
                    if !id.is_empty() && crate::generate::vision::profile(&id).is_none() {
                        return fail(
                            stream,
                            "400 Bad Request",
                            "there is no screen vision model called that",
                        );
                    }
                    config.vision_model = id;
                }
            }
            "writer_instructions" => {
                if let Some(text) = value.as_str() {
                    config.writer_instructions = text.trim().chars().take(2000).collect();
                }
            }
            "cursor_speed" => {
                if let Some(text) = value.as_str() {
                    let text = text.trim().to_ascii_lowercase();
                    if !["deliberate", "normal", "fast"].contains(&text.as_str()) {
                        return fail(
                            stream,
                            "400 Bad Request",
                            "cursor_speed needs deliberate, normal or fast",
                        );
                    }
                    config.cursor_speed = text;
                }
            }
            "pointer_tolerance" => {
                if let Some(text) = value.as_str() {
                    let text = text.trim().to_ascii_lowercase();
                    if !["normal", "assistive"].contains(&text.as_str()) {
                        return fail(
                            stream,
                            "400 Bad Request",
                            "pointer_tolerance needs normal or assistive",
                        );
                    }
                    config.pointer_tolerance = text;
                }
            }
            "writer_api_key" => {
                if let Some(text) = value.as_str() {
                    let text = text.trim();
                    if !text.is_empty() {
                        config.writer_api_key = text.chars().take(512).collect();
                        writer_key_given = true;
                    }
                }
            }
            "writer_context_window" => {
                if let Some(number) = value.as_u64() {
                    config.writer_context_window = number.min(u32::MAX as u64) as u32;
                }
            }
            "insert_mode" => {
                if let Some(text) = value.as_str() {
                    match crate::insert::check_mode(text) {
                        Ok(mode) => config.insert_mode = mode,
                        Err(message) => return fail(stream, "400 Bad Request", &message),
                    }
                }
            }
            "inference" => {
                if let Some(text) = value.as_str() {
                    let text = text.trim().to_ascii_lowercase();
                    if !["auto", "cuda", "directml", "vulkan", "cpu"].contains(&text.as_str()) {
                        return fail(
                            stream,
                            "400 Bad Request",
                            "inference needs auto, cuda, directml, vulkan or cpu",
                        );
                    }
                    config.inference = text;
                }
            }
            "vad" => {
                if let Some(text) = value.as_str() {
                    let text = text.trim().to_ascii_lowercase();
                    if !["silero", "energy", "off"].contains(&text.as_str()) {
                        return fail(stream, "400 Bad Request", "vad needs silero, energy or off");
                    }
                    config.vad = text;
                }
            }
            "compute" => {
                if let Some(text) = value.as_str() {
                    match dictate_core::settings::check_compute(text) {
                        Ok(value) => config.compute = value,
                        Err(message) => return fail(stream, "400 Bad Request", &message),
                    }
                }
            }
            "microphone" => {
                if let Some(text) = value.as_str() {
                    match crate::config::check_microphone(text) {
                        Ok(value) => config.microphone = value,
                        Err(message) => return fail(stream, "400 Bad Request", &message),
                    }
                }
            }
            "screen_memory" => {
                if let Some(flag) = value.as_bool() {
                    config.screen_memory = flag;
                    config.screen_memory_consent = true;
                }
            }
            "auto_language" | "live_mode" | "trailing_space" | "submit" | "mute_playing"
            | "tap_records" | "live_type" | "start_hidden" | "dictation_enabled"
            | "remove_fillers" | "apply_corrections" | "preserve_technical" | "echo_cancel"
            | "compact_island" | "writer" | "writer_review" | "writer_actions" | "skydive_mode"
            | "guide_mode" | "dry_run" | "manage_memory" | "onboarding_done" | "show_tips"
            | "silent_actions" | "ui_sounds" | "frontier_consent" | "early_focus" | "call_mute" => {
                if let Some(flag) = value.as_bool() {
                    match key.as_str() {
                        "auto_language" => config.auto_language = flag,
                        "live_mode" => config.live_mode = flag,
                        "trailing_space" => config.trailing_space = flag,
                        "submit" => config.submit = flag,
                        "mute_playing" => config.mute_playing = flag,
                        "tap_records" => config.tap_records = flag,
                        "live_type" => config.live_type = flag,
                        "start_hidden" => config.start_hidden = flag,
                        "dictation_enabled" => config.dictation_enabled = flag,
                        "remove_fillers" => config.remove_fillers = flag,
                        "apply_corrections" => config.apply_corrections = flag,
                        "preserve_technical" => config.preserve_technical = flag,
                        "echo_cancel" => config.echo_cancel = flag,
                        "compact_island" => config.compact_island = flag,
                        "writer" => config.writer = flag,
                        "writer_review" => config.writer_review = flag,
                        "writer_actions" => config.writer_actions = flag,
                        "skydive_mode" => config.skydive_mode = flag,
                        "guide_mode" => config.guide_mode = flag,
                        "dry_run" => config.dry_run = flag,
                        "show_tips" => config.show_tips = flag,
                        "ui_sounds" => config.ui_sounds = flag,
                        "silent_actions" => config.silent_actions = flag,
                        "early_focus" => config.early_focus = flag,
                        "call_mute" => config.call_mute = flag,
                        "frontier_consent" => config.frontier_consent = flag,
                        "onboarding_done" => config.onboarding_done = flag,
                        _ => config.manage_memory = flag,
                    }
                }
            }
            "history_days" | "history_keep" | "unload" | "chunk" | "hold_threshold_ms"
            | "annotation_seconds" => {
                if let Some(number) = value.as_u64() {
                    let number = number.min(u32::MAX as u64) as u32;
                    match key.as_str() {
                        "history_days" => config.history_days = number,
                        "history_keep" => config.history_keep = number,
                        "unload" => config.unload = number,
                        "chunk" => config.chunk = number.min(600),
                        "annotation_seconds" => config.annotation_seconds = number.clamp(2, 60),
                        _ => config.hold_threshold_ms = number.min(5_000),
                    }
                }
            }
            "silence_db" => {
                if let Some(number) = value.as_f64() {
                    config.silence_db = (number as f32).clamp(-80.0, 0.0);
                }
            }
            "languages" => {
                if let Some(items) = value.as_array() {
                    let mut codes = Vec::new();
                    for item in items {
                        let Some(text) = item.as_str() else {
                            continue;
                        };
                        let code = text.trim().to_ascii_lowercase();
                        if !crate::config::check_language(&code) {
                            return fail(
                                stream,
                                "400 Bad Request",
                                "every language needs a two letter code",
                            );
                        }
                        if !codes.contains(&code) {
                            codes.push(code);
                        }
                    }
                    config.languages = codes;
                }
            }
            "fillers" => {
                if let Some(items) = value.as_array() {
                    let mut words = Vec::new();
                    for item in items {
                        let Some(text) = item.as_str() else {
                            continue;
                        };
                        if text.trim().is_empty() {
                            continue;
                        }
                        match crate::cleanup::check_filler(text) {
                            Ok(word) => {
                                if !words.contains(&word) {
                                    words.push(word);
                                }
                            }
                            Err(message) => return fail(stream, "400 Bad Request", &message),
                        }
                    }
                    config.fillers = words;
                }
            }
            "intelligence" => {
                let Some(fields) = value.as_object() else {
                    return fail(stream, "400 Bad Request", "intelligence must be an object");
                };
                merge_intelligence(&mut config.intelligence, fields);
                crate::intelligence::forget_status();
                if let Err(message) = crate::intelligence::check(&config.intelligence) {
                    return fail(stream, "400 Bad Request", &message);
                }
            }
            "autostart" => {
                if let Some(flag) = value.as_bool() {
                    autostart_turn = Some(flag);
                }
            }
            _ => {}
        }
    }
    if let Some(provider) = writer_provider_given {
        if !writer_key_given {
            config.writer_api_key = dictate_core::settings::writer_key(&provider);
        }
    }
    config.agent_mode = config.agent_mode().to_string();
    if !config.skydive_mode {
        config.frontier_consent = false;
    }

    let shortcuts = [
        ("Dictate", config.shortcut.as_str()),
        ("Hands-free dictation", config.hands_free.as_str()),
        ("Undo last dictation", config.undo.as_str()),
        ("Copy last dictation", config.copy_shortcut.as_str()),
        ("Murmur command mode", config.command.as_str()),
        ("Emergency stop", config.panic_stop_shortcut.as_str()),
    ];
    if let Some((first, second, shortcut)) = dictate_core::shortcut::conflict(&shortcuts) {
        return fail(
            stream,
            "400 Bad Request",
            &format!(
                "{} is already used by {first}. Pick a different shortcut for {second}.",
                shortcut.text()
            ),
        );
    }
    if let Err(message) = crate::intelligence::check(&config.intelligence) {
        return fail(stream, "400 Bad Request", &message);
    }
    if let Err(message) = crate::writer::provider::check(&config) {
        return fail(stream, "400 Bad Request", &message);
    }
    if config.skydive_mode && crate::writer::provider::normalize(&config.writer_provider) == "local"
    {
        return fail(
            stream,
            "400 Bad Request",
            "Frontier mode needs a cloud AI provider. Pick one on the AI Writer page first.",
        );
    }
    if config.skydive_mode && !config.frontier_consent {
        return fail(
            stream,
            "400 Bad Request",
            "Frontier mode sends your screen and voice to your cloud AI. Confirm that first.",
        );
    }
    if let Err(message) = crate::config::save(&config) {
        return fail(stream, "500 Internal Server Error", &message);
    }
    if let Err(message) = session.set_language(&config.from) {
        return fail(stream, "400 Bad Request", &message);
    }
    let engine_changed = previous.engine != config.engine
        || previous.stt != config.stt
        || previous.inference != config.inference
        || previous.compute != config.compute
        || previous.vad != config.vad;
    let applied = if engine_changed {
        session.configure_engine(&config.engine, &config.stt)
    } else {
        session.set_stt(&config.stt)
    };
    if let Err(message) = applied {
        let _ = crate::config::save(&previous);
        let _ = session.set_language(&previous.from);
        return fail(stream, "400 Bad Request", &message);
    }
    if let Some(on) = autostart_turn {
        if let Err(message) = crate::autostart_cmd::turn(on) {
            return fail(stream, "500 Internal Server Error", &message);
        }
    }
    respond_json(stream, "200 OK", &full_settings().to_string()).map(|()| Flow::Serve)
}

/// Applies only the intelligence keys present in a settings request. Flags and
/// text that the request leaves out keep their saved values.
fn merge_intelligence(
    target: &mut Intelligence,
    fields: &serde_json::Map<String, serde_json::Value>,
) {
    let texts = [
        ("mode", &mut target.mode),
        ("clean", &mut target.clean),
        ("provider", &mut target.provider),
        ("model", &mut target.model),
        ("base_url", &mut target.base_url),
        ("local_url", &mut target.local_url),
        ("local_model", &mut target.local_model),
        ("prompt", &mut target.prompt),
    ];
    for (key, slot) in texts {
        if let Some(text) = fields.get(key).and_then(serde_json::Value::as_str) {
            if !text.is_empty() {
                *slot = text.to_string();
            }
        }
    }
    if let Some(clean) = crate::intelligence::normalize_clean(&target.clean) {
        target.clean = clean.to_string();
    }
    if let Some(flag) = fields
        .get("allow_cloud")
        .and_then(serde_json::Value::as_bool)
    {
        target.allow_cloud = flag;
    }
    if let Some(flag) = fields
        .get("cleanup_llm")
        .and_then(serde_json::Value::as_bool)
    {
        target.cleanup_llm = flag;
    }
}

fn autostart(stream: &mut dyn Stream, body: &[u8]) -> Result<Flow, String> {
    let request: serde_json::Value =
        serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
    let on = request
        .get("on")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    match crate::autostart_cmd::turn(on) {
        Ok(state) => respond_json(stream, "200 OK", &state).map(|()| Flow::Serve),
        Err(message) => fail(stream, "500 Internal Server Error", &message),
    }
}

fn intelligence_state(stream: &mut dyn Stream) -> Result<Flow, String> {
    let config = crate::config::load();
    let status = crate::intelligence::status_cached();
    let body = crate::intelligence::state_json(&config.intelligence, &status);
    respond_json(stream, "200 OK", &body).map(|()| Flow::Serve)
}

fn save_intelligence(stream: &mut dyn Stream, body: &[u8]) -> Result<Flow, String> {
    let request: serde_json::Value = match serde_json::from_slice(body) {
        Ok(request) => request,
        Err(error) => return fail(stream, "400 Bad Request", &error.to_string()),
    };
    let Some(fields) = request.as_object() else {
        return fail(
            stream,
            "400 Bad Request",
            "intelligence must be a JSON object",
        );
    };
    let mut config = crate::config::load();
    let target = &mut config.intelligence;
    if let Some(value) = fields.get("mode").and_then(|value| value.as_str()) {
        target.mode = value.to_string();
    }
    if let Some(value) = fields.get("clean").and_then(|value| value.as_str()) {
        target.clean = crate::intelligence::normalize_clean(value)
            .unwrap_or(value)
            .to_string();
    }
    if let Some(value) = fields.get("allow_cloud").and_then(|value| value.as_bool()) {
        target.allow_cloud = value;
    }
    if let Some(value) = fields.get("provider").and_then(|value| value.as_str()) {
        target.provider = value.to_string();
    }
    if let Some(value) = fields.get("model").and_then(|value| value.as_str()) {
        target.model = value.to_string();
    }
    if let Some(value) = fields.get("base_url").and_then(|value| value.as_str()) {
        target.base_url = value.trim().to_string();
    }
    if let Some(value) = fields.get("local_url").and_then(|value| value.as_str()) {
        target.local_url = value.trim().to_string();
    }
    if let Some(value) = fields.get("local_model").and_then(|value| value.as_str()) {
        target.local_model = value.trim().to_string();
    }
    if let Some(value) = fields.get("prompt").and_then(|value| value.as_str()) {
        target.prompt = value.to_string();
    }
    if let Some(value) = fields.get("cleanup_llm").and_then(|value| value.as_bool()) {
        target.cleanup_llm = value;
    }
    if let Err(message) = crate::intelligence::check(&config.intelligence) {
        return fail(stream, "400 Bad Request", &message);
    }
    if let Err(message) = crate::config::save(&config) {
        return fail(stream, "500 Internal Server Error", &message);
    }
    crate::intelligence::forget_status();
    intelligence_state(stream)
}

fn intelligence_test(stream: &mut dyn Stream) -> Result<Flow, String> {
    match crate::intelligence::run(&serde_json::json!({ "action": "test" })) {
        Ok(reply) => match reply.get("error").and_then(|value| value.as_str()) {
            Some(message) => fail(stream, "400 Bad Request", message),
            None => respond_json(stream, "200 OK", &reply.to_string()).map(|()| Flow::Serve),
        },
        Err(message) => fail(stream, "500 Internal Server Error", &message),
    }
}

fn intelligence_key(stream: &mut dyn Stream, body: &[u8], store: bool) -> Result<Flow, String> {
    let request: serde_json::Value =
        serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
    let provider = text_field(&request, "provider");
    let payload = if store {
        serde_json::json!({
            "action": "store",
            "provider": provider,
            "key": text_field(&request, "key"),
        })
    } else {
        serde_json::json!({ "action": "delete", "provider": provider })
    };
    match crate::intelligence::run(&payload) {
        Ok(reply) => match reply.get("error").and_then(|value| value.as_str()) {
            Some(message) => fail(stream, "400 Bad Request", message),
            None => {
                crate::intelligence::forget_status();
                intelligence_state(stream)
            }
        },
        Err(message) => fail(stream, "500 Internal Server Error", &message),
    }
}

fn huggingface(stream: &mut dyn Stream, body: &[u8]) -> Result<Flow, String> {
    let request: serde_json::Value =
        serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
    let token = text_field(&request, "token");
    if token.chars().count() > 512 || token.chars().any(char::is_control) {
        return fail(stream, "400 Bad Request", "that token cannot be stored");
    }
    let mut config = crate::config::load();
    let token = token.trim().to_string();
    if token.is_empty() {
        if let Err(message) = dictate_core::settings::clear_secret("hf_token") {
            return fail(stream, "500 Internal Server Error", &message);
        }
    }
    config.hf_token = token;
    if let Err(message) = crate::config::save(&config) {
        return fail(stream, "500 Internal Server Error", &message);
    }
    let body = serde_json::json!({ "stored": !config.hf_token.trim().is_empty() }).to_string();
    respond_json(stream, "200 OK", &body).map(|()| Flow::Serve)
}

#[cfg(test)]
mod tests {
    use super::merge_intelligence;
    use dictate_core::settings::Intelligence;

    #[test]
    fn a_partial_intelligence_update_keeps_what_it_leaves_out() {
        let mut target = Intelligence {
            allow_cloud: true,
            cleanup_llm: false,
            provider: "openai".to_string(),
            ..Default::default()
        };
        let patch = serde_json::json!({ "local_model": "qwen", "allow_cloud": false });
        merge_intelligence(&mut target, patch.as_object().unwrap());
        assert!(!target.cleanup_llm);
        assert!(!target.allow_cloud);
        assert_eq!(target.provider, "openai");
        assert_eq!(target.local_model, "qwen");
        let flags = serde_json::json!({ "allow_cloud": true, "cleanup_llm": true });
        merge_intelligence(&mut target, flags.as_object().unwrap());
        assert!(target.allow_cloud);
        assert!(target.cleanup_llm);
    }
}
