// SPDX-License-Identifier: AGPL-3.0-only
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use dictate_core::settings::Config;

const DEFAULT_LOCAL_WINDOW: usize = 4096;
const DEFAULT_EXTERNAL_WINDOW: usize = 8192;
const MAX_WINDOW: usize = 1_000_000;
const MAX_OUTPUT: usize = 1536;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const CLI_OUTPUT_LIMIT: usize = 4 * 1024 * 1024;

pub const PROVIDERS: [&str; 18] = [
    "local",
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
    "ollama",
    "lmstudio",
    "localai",
    "custom",
    "cli",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProviderCapabilities {
    pub supports_vision: bool,
    pub supports_streaming: bool,
    pub supports_native_tools: bool,
    pub context_window: usize,
    pub max_output_tokens: usize,
}

/// The single contract between Murmur's reasoning loop and every inference
/// backend: built-in llama-server, local servers, CLIs or remote APIs.
pub trait AgentProvider: Send + Sync {
    fn id(&self) -> String;
    fn capabilities(&self) -> ProviderCapabilities;
    fn chat(
        &self,
        system: &str,
        turns: &[(&str, &str)],
        keep: &dyn Fn() -> bool,
        emit: &mut dyn FnMut(&str),
    ) -> Result<String, String>;
    fn look(
        &self,
        capture: &crate::vision::Capture,
        system: &str,
        prompt: &str,
        keep: &dyn Fn() -> bool,
    ) -> Result<String, String>;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Budget {
    pub context_window: usize,
    pub max_tokens: usize,
    pub prompt_chars: usize,
    pub memory_chars: usize,
    pub turn_budget: usize,
    pub keep_turns: usize,
    pub result_limit: usize,
}

pub fn normalize(value: &str) -> String {
    let value = value.trim().to_ascii_lowercase();
    if value.is_empty() {
        "local".to_string()
    } else {
        value
    }
}

pub fn active_name() -> String {
    normalize(&crate::config::load().writer_provider)
}

pub fn is_local() -> bool {
    active_name() == "local"
}

fn label(name: &str) -> &'static str {
    match name {
        "local" => "Local llama-server",
        "openai" => "OpenAI",
        "openrouter" => "OpenRouter",
        "groq" => "Groq",
        "together" => "Together AI",
        "deepseek" => "DeepSeek",
        "mistral" => "Mistral",
        "xai" => "xAI Grok",
        "moonshot" => "Moonshot Kimi",
        "cerebras" => "Cerebras",
        "fireworks" => "Fireworks AI",
        "anthropic" => "Anthropic",
        "gemini" => "Google Gemini",
        "ollama" => "Ollama",
        "lmstudio" => "LM Studio",
        "localai" => "LocalAI",
        "custom" => "OpenAI-compatible",
        "cli" => "CLI agent",
        _ => "Murmur",
    }
}

fn default_base(name: &str) -> &'static str {
    match name {
        "openai" => "https://api.openai.com/v1",
        "openrouter" => "https://openrouter.ai/api/v1",
        "groq" => "https://api.groq.com/openai/v1",
        "together" => "https://api.together.xyz/v1",
        "deepseek" => "https://api.deepseek.com/v1",
        "mistral" => "https://api.mistral.ai/v1",
        "xai" => "https://api.x.ai/v1",
        "moonshot" => "https://api.moonshot.ai/v1",
        "cerebras" => "https://api.cerebras.ai/v1",
        "fireworks" => "https://api.fireworks.ai/inference/v1",
        "anthropic" => "https://api.anthropic.com",
        "gemini" => "https://generativelanguage.googleapis.com/v1beta",
        "ollama" => "http://127.0.0.1:11434/v1",
        "lmstudio" => "http://127.0.0.1:1234/v1",
        "localai" => "http://127.0.0.1:8080/v1",
        _ => "",
    }
}

fn kind(name: &str) -> &'static str {
    match name {
        "local" => "builtin",
        "cli" => "cli",
        "ollama" | "lmstudio" | "localai" | "custom" => "server",
        _ => "api",
    }
}

fn suggestions(name: &str) -> &'static [&'static str] {
    match name {
        "openai" => &["gpt-4o-mini", "gpt-4o", "gpt-4.1-mini", "o4-mini"],
        "openrouter" => &[
            "openai/gpt-4o-mini",
            "anthropic/claude-sonnet-4",
            "google/gemini-2.5-flash",
            "meta-llama/llama-3.3-70b-instruct",
        ],
        "groq" => &[
            "llama-3.3-70b-versatile",
            "llama-3.1-8b-instant",
            "qwen/qwen3-32b",
        ],
        "together" => &[
            "meta-llama/Llama-3.3-70B-Instruct-Turbo",
            "Qwen/Qwen2.5-7B-Instruct-Turbo",
        ],
        "deepseek" => &["deepseek-chat", "deepseek-reasoner"],
        "mistral" => &[
            "mistral-small-latest",
            "mistral-medium-latest",
            "open-mistral-nemo",
        ],
        "xai" => &["grok-3-mini", "grok-3", "grok-2-vision-1212"],
        "moonshot" => &["kimi-k2-turbo-preview", "moonshot-v1-8k"],
        "cerebras" => &["llama-3.3-70b", "qwen-3-32b", "llama3.1-8b"],
        "fireworks" => &[
            "accounts/fireworks/models/llama-v3p1-8b-instruct",
            "accounts/fireworks/models/qwen3-8b",
        ],
        "anthropic" => &["claude-sonnet-4-5", "claude-haiku-4-5", "claude-opus-4-1"],
        "gemini" => &[
            "gemini-2.5-flash",
            "gemini-2.5-pro",
            "gemini-2.5-flash-lite",
        ],
        _ => &[],
    }
}

pub fn catalog() -> serde_json::Value {
    serde_json::json!(PROVIDERS
        .iter()
        .map(|name| serde_json::json!({
            "name": name,
            "label": label(name),
            "kind": kind(name),
            "base": default_base(name),
            "models": suggestions(name),
        }))
        .collect::<Vec<_>>())
}

fn anthropic_endpoint(base: &str) -> String {
    let trimmed = base.trim_end_matches('/');
    if trimmed.ends_with("/messages") {
        trimmed.to_string()
    } else if trimmed.ends_with("/v1") {
        format!("{trimmed}/messages")
    } else {
        format!("{trimmed}/v1/messages")
    }
}

fn gemini_endpoint(base: &str, model: &str, stream: bool) -> String {
    let trimmed = base.trim_end_matches('/');
    let root = if trimmed.ends_with("/v1beta") || trimmed.ends_with("/v1") {
        trimmed.to_string()
    } else {
        format!("{trimmed}/v1beta")
    };
    let model = model.trim().trim_start_matches("models/");
    if stream {
        format!("{root}/models/{model}:streamGenerateContent?alt=sse")
    } else {
        format!("{root}/models/{model}:generateContent")
    }
}

fn base_url(config: &Config, name: &str) -> String {
    let trimmed = config.writer_base_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        default_base(name).to_string()
    } else {
        trimmed.to_string()
    }
}

fn endpoint(base: &str) -> String {
    let trimmed = base.trim_end_matches('/');
    if trimmed.ends_with("/chat/completions") {
        trimmed.to_string()
    } else if trimmed.ends_with("/v1") || trimmed.ends_with("/api/v1") {
        format!("{trimmed}/chat/completions")
    } else {
        format!("{trimmed}/v1/chat/completions")
    }
}

fn check_model(model: &str) -> Result<(), String> {
    if model.chars().count() > 120 {
        return Err("the writer model name is too long".to_string());
    }
    let allowed =
        |character: char| character.is_ascii_alphanumeric() || "._:/-@".contains(character);
    if !model.chars().all(allowed) {
        return Err(
            "the writer model name can only carry letters, digits, dots, dashes, colons, slashes and @"
                .to_string(),
        );
    }
    Ok(())
}

fn check_key(key: &str) -> Result<(), String> {
    if key.chars().count() > 512 {
        return Err("the writer API key is too long".to_string());
    }
    if key.chars().any(char::is_control) {
        return Err("the writer API key can only carry text".to_string());
    }
    Ok(())
}

pub fn parse_command(raw: &str) -> Result<(String, Vec<String>), String> {
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for character in raw.trim().chars() {
        if let Some(mark) = quote {
            if character == mark {
                quote = None;
            } else {
                current.push(character);
            }
        } else if character == '"' || character == '\'' {
            quote = Some(character);
        } else if character.is_whitespace() {
            if !current.is_empty() {
                parts.push(std::mem::take(&mut current));
            }
        } else {
            current.push(character);
        }
    }
    if quote.is_some() {
        return Err("the writer command has an open quote".to_string());
    }
    if !current.is_empty() {
        parts.push(current);
    }
    if parts.is_empty() {
        return Err("the writer command is empty".to_string());
    }
    Ok((parts.remove(0), parts))
}

pub fn check(config: &Config) -> Result<(), String> {
    let name = normalize(&config.writer_provider);
    if !PROVIDERS.contains(&name.as_str()) {
        return Err(format!(
            "unknown writer provider {}, expected one of {}",
            name,
            PROVIDERS.join(", ")
        ));
    }
    if config.writer_context_window != 0
        && !(DEFAULT_LOCAL_WINDOW as u32..=MAX_WINDOW as u32)
            .contains(&config.writer_context_window)
    {
        return Err(format!(
            "the writer context window must be 0 for auto, or between {DEFAULT_LOCAL_WINDOW} and {MAX_WINDOW} tokens"
        ));
    }
    check_key(&config.writer_api_key)?;
    let vision = config.writer_vision.trim().to_ascii_lowercase();
    if !matches!(vision.as_str(), "" | "auto" | "on" | "off") {
        return Err("the Murmur vision setting needs auto, on or off".to_string());
    }
    match name.as_str() {
        "local" => Ok(()),
        "cli" => {
            let command = config.writer_command.trim();
            if command.is_empty() {
                return Err("choose the CLI command the writer runs".to_string());
            }
            if command.chars().count() > 400 {
                return Err("the writer command is too long".to_string());
            }
            if command.chars().any(char::is_control) {
                return Err("the writer command can only carry text".to_string());
            }
            let model = config.writer_model.trim();
            if !model.is_empty()
                && (model.chars().count() > 120
                    || model.starts_with('-')
                    || model
                        .chars()
                        .any(|ch| ch.is_control() || ch.is_whitespace()))
            {
                return Err("the CLI model name must be one name without spaces".to_string());
            }
            parse_command(command).map(|_| ())
        }
        _ => {
            let base = base_url(config, &name);
            if name == "custom" && base.is_empty() {
                return Err("the custom writer provider needs a server address".to_string());
            }
            crate::intelligence::check_url("the writer server address", &base)?;
            let model = config.writer_model.trim();
            if model.is_empty() {
                return Err("the writer provider needs a model name".to_string());
            }
            check_model(model)
        }
    }
}

pub fn local_context_window() -> usize {
    let configured = crate::config::load().writer_context_window as usize;
    if configured == 0 {
        DEFAULT_LOCAL_WINDOW
    } else {
        configured.clamp(DEFAULT_LOCAL_WINDOW, MAX_WINDOW)
    }
}

fn context_window_for(config: &Config) -> usize {
    let configured = config.writer_context_window as usize;
    if configured > 0 {
        return configured.clamp(DEFAULT_LOCAL_WINDOW, MAX_WINDOW);
    }
    if normalize(&config.writer_provider) == "local" {
        DEFAULT_LOCAL_WINDOW
    } else {
        DEFAULT_EXTERNAL_WINDOW
    }
}

pub fn context_window() -> usize {
    context_window_for(&crate::config::load())
}

pub fn model_looks_vision(model: &str) -> bool {
    let folded = model.trim().to_ascii_lowercase();
    if folded.is_empty() {
        return false;
    }
    if folded.contains("-vl") || folded.contains("_vl") {
        return true;
    }
    for mark in [
        "gpt-4o",
        "gpt-4.1",
        "gpt-4.5",
        "gpt-5",
        "chatgpt-4o",
        "claude-3",
        "claude-4",
        "claude-sonnet",
        "claude-opus",
        "claude-haiku",
        "gemini",
        "vision",
        "llava",
        "pixtral",
        "internvl",
        "minicpm-v",
        "gemma-3",
        "gemma-4",
        "llama-4",
        "llama-3.2",
        "glm-4v",
        "kimi-vl",
        "molmo",
        "phi-3.5",
        "phi-4-multimodal",
        "mistral-small-3.1",
        "mistral-medium-3",
    ] {
        if folded.contains(mark) {
            return true;
        }
    }
    folded
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .any(|part| matches!(part, "o3" | "o4"))
}

fn vision_for(config: &Config) -> bool {
    match config.writer_vision.trim().to_ascii_lowercase().as_str() {
        "on" => true,
        "off" => false,
        _ => match normalize(&config.writer_provider).as_str() {
            "local" => crate::generate::has_vision_projector(),
            "cli" => parse_command(&config.writer_command)
                .ok()
                .and_then(|(program, _)| known_basename(&program))
                .is_some(),
            _ => model_looks_vision(config.writer_model.trim()),
        },
    }
}

pub fn capabilities_for(config: &Config) -> ProviderCapabilities {
    let name = normalize(&config.writer_provider);
    let context_window = context_window_for(config);
    let budget = budget_for(context_window);
    ProviderCapabilities {
        supports_vision: vision_for(config),
        supports_streaming: true,
        supports_native_tools: name != "local" && name != "cli",
        context_window,
        max_output_tokens: budget.max_tokens,
    }
}

pub fn capabilities() -> ProviderCapabilities {
    let config = crate::config::load();
    active_provider(&config)
        .map(|provider| provider.capabilities())
        .unwrap_or_else(|_| capabilities_for(&config))
}

pub fn budget_for(window: usize) -> Budget {
    let context_window = if window == 0 {
        DEFAULT_LOCAL_WINDOW
    } else {
        window.clamp(DEFAULT_LOCAL_WINDOW, MAX_WINDOW)
    };
    let max_tokens = MAX_OUTPUT.min((context_window / 2).max(512));
    let usable = context_window.saturating_sub(max_tokens).max(512);
    let total_chars = usable * 3;
    if context_window <= DEFAULT_LOCAL_WINDOW {
        let prompt_chars = (total_chars * 7 / 10).clamp(2048, 5000);
        let turn_budget = total_chars.saturating_sub(prompt_chars).clamp(400, 1600);
        return Budget {
            context_window,
            max_tokens,
            prompt_chars,
            memory_chars: 1000,
            turn_budget,
            keep_turns: 4,
            result_limit: 1800.min(turn_budget).max(600),
        };
    }
    let prompt_chars = ((total_chars * 3) / 5).max(5200);
    let turn_budget = (total_chars / 4).max(1600);
    Budget {
        context_window,
        max_tokens,
        prompt_chars,
        memory_chars: (prompt_chars / 4).clamp(1000, 12_000),
        turn_budget,
        keep_turns: (4 + context_window / 8192).clamp(4, 24),
        result_limit: (1800 + context_window / 16).clamp(1800, 12_000),
    }
}

pub fn missing() -> Option<String> {
    let config = crate::config::load();
    let name = normalize(&config.writer_provider);
    if name == "local" {
        return crate::generate::missing();
    }
    if let Err(reason) = check(&config) {
        return Some(reason);
    }
    if name == "cli" {
        return cli_missing(&config);
    }
    None
}

fn cli_missing(config: &Config) -> Option<String> {
    let (program, _) = parse_command(&config.writer_command).ok()?;
    if program_path(&program).is_some() {
        return None;
    }
    Some(format!(
        "{program} was not found on this computer. Install it, or type its full path in the CLI command."
    ))
}

pub fn ready() -> bool {
    let config = crate::config::load();
    if normalize(&config.writer_provider) == "local" {
        return crate::generate::ready();
    }
    missing().is_none()
}

pub fn prepare() -> Result<(), String> {
    let config = crate::config::load();
    if normalize(&config.writer_provider) == "local" {
        return crate::generate::ensure();
    }
    missing().map_or(Ok(()), Err)
}

fn is_loopback(base: &str) -> bool {
    let Some(rest) = base.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_and_port = authority.rsplit('@').next().unwrap_or("");
    let host = match host_and_port.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or(""),
        None => host_and_port.split(':').next().unwrap_or(""),
    };
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

const LOCAL_SERVERS: [(&str, &str, &str); 3] = [
    ("ollama", "Ollama", "http://127.0.0.1:11434"),
    ("lmstudio", "LM Studio", "http://127.0.0.1:1234"),
    ("localai", "LocalAI", "http://127.0.0.1:8080"),
];
pub const CLI_TOOLS: [&str; 5] = ["claude", "codex", "opencode", "kilocode", "gemini"];

fn probe_agent() -> ureq::Agent {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_millis(300)))
            .timeout_recv_response(Some(Duration::from_millis(800)))
            .timeout_per_read(Some(Duration::from_millis(800)))
            .build(),
    )
}

fn server_base(base: &str) -> &str {
    let base = base.trim().trim_end_matches('/');
    base.strip_suffix("/v1").unwrap_or(base)
}

fn model_ids(body: &str) -> Vec<String> {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(body) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = json
        .get("data")
        .and_then(|value| value.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|row| row.get("id").and_then(|id| id.as_str()))
                .filter(|id| !id.trim().is_empty() && id.len() <= 120)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    ids.dedup();
    ids.truncate(80);
    ids
}

fn probe_server(
    provider: &str,
    label: &str,
    base: &str,
    agent: &ureq::Agent,
) -> Option<serde_json::Value> {
    let root = server_base(base);
    let mut response = agent.get(&format!("{root}/v1/models")).call().ok()?;
    if response.status().as_u16() != 200 {
        return None;
    }
    let body = response
        .body_mut()
        .with_config()
        .limit(256 * 1024)
        .read_to_string()
        .ok()?;
    Some(serde_json::json!({
        "provider": provider,
        "label": label,
        "base": format!("{root}/v1"),
        "models": model_ids(&body),
    }))
}

/// The AI servers and agent tools that answer on this computer right now.
pub fn discover() -> serde_json::Value {
    let config = crate::config::load();
    let agent = probe_agent();
    let mut targets: Vec<(String, String, String)> = LOCAL_SERVERS
        .iter()
        .map(|(provider, label, base)| {
            (
                (*provider).to_string(),
                (*label).to_string(),
                (*base).to_string(),
            )
        })
        .collect();
    let configured = config.writer_base_url.trim().to_string();
    if !configured.is_empty() && is_loopback(&configured) {
        let root = server_base(&configured).to_string();
        if !targets.iter().any(|(_, _, base)| *base == root) {
            let current = normalize(&config.writer_provider);
            let provider = if kind(&current) == "server" {
                current
            } else {
                "custom".to_string()
            };
            targets.push((provider, "Your server".to_string(), root));
        }
    }
    let handles: Vec<_> = targets
        .into_iter()
        .map(|(provider, label, base)| {
            let agent = agent.clone();
            std::thread::spawn(move || probe_server(&provider, &label, &base, &agent))
        })
        .collect();
    let servers: Vec<serde_json::Value> = handles
        .into_iter()
        .filter_map(|handle| handle.join().ok().flatten())
        .collect();
    let tools: Vec<serde_json::Value> = CLI_TOOLS
        .iter()
        .map(|name| serde_json::json!({ "name": name, "found": program_path(name).is_some() }))
        .collect();
    serde_json::json!({ "servers": servers, "tools": tools })
}

pub fn state() -> serde_json::Value {
    let config = crate::config::load();
    let name = normalize(&config.writer_provider);
    let window = context_window_for(&config);
    let caps = capabilities_for(&config);
    let cap_json = serde_json::json!({
        "supports_vision": caps.supports_vision,
        "supports_streaming": caps.supports_streaming,
        "supports_native_tools": caps.supports_native_tools,
        "context_window": caps.context_window,
        "max_output_tokens": caps.max_output_tokens,
    });
    if name == "local" {
        let mut state = crate::generate::state();
        state["provider"] = serde_json::json!("local");
        state["provider_label"] = serde_json::json!(label("local"));
        state["context_window"] = serde_json::json!(window);
        state["remote"] = serde_json::json!(false);
        state["vision"] = serde_json::json!(caps.supports_vision);
        state["capabilities"] = cap_json;
        state["providers"] = catalog();
        return state;
    }
    let checked = check(&config);
    let base = base_url(&config, &name);
    let is_cli = name == "cli";
    let provider_label = if is_cli {
        cli_label(&config.writer_command)
    } else {
        label(&name)
    };
    let model = if is_cli {
        config.writer_model.trim().to_string()
    } else if config.writer_model.trim().is_empty() {
        config.writer_command.trim().to_string()
    } else {
        config.writer_model.trim().to_string()
    };
    let error = checked
        .err()
        .or_else(|| if is_cli { cli_missing(&config) } else { None });
    serde_json::json!({
        "ready": error.is_none(),
        "provider": name,
        "driver": active_provider(&config)
            .map(|provider| provider.id())
            .unwrap_or_else(|_| name.clone()),
        "provider_label": provider_label,
        "remote": name != "cli" && !is_loopback(&base),
        "runtime": true,
        "active": "external",
        "model": model,
        "context_window": window,
        "vision": caps.supports_vision,
        "capabilities": cap_json,
        "providers": catalog(),
        "api_key_set": !config.writer_api_key.trim().is_empty(),
        "devices": [],
        "download": false,
        "progress": 0,
        "models": [],
        "error": error,
    })
}

pub fn active_provider(config: &Config) -> Result<Box<dyn AgentProvider>, String> {
    let name = normalize(&config.writer_provider);
    if name == "local" {
        return Ok(Box::new(LocalDriver));
    }
    check(config)?;
    let window = context_window_for(config);
    let max_tokens = budget_for(window).max_tokens;
    let api_key = config.writer_api_key.trim().to_string();
    let model = config.writer_model.trim().to_string();
    match name.as_str() {
        "cli" => Ok(Box::new(CliDriver {
            command: config.writer_command.clone(),
        })),
        "anthropic" => {
            let base = base_url(config, &name);
            Ok(Box::new(AnthropicDriver {
                url: anthropic_endpoint(&base),
                model,
                api_key,
                max_tokens,
            }))
        }
        "gemini" => {
            let base = base_url(config, &name);
            Ok(Box::new(GeminiDriver {
                base,
                model,
                api_key,
                max_tokens,
            }))
        }
        _ => {
            let base = base_url(config, &name);
            Ok(Box::new(OpenAiDriver {
                name,
                url: endpoint(&base),
                model,
                api_key,
                max_tokens,
            }))
        }
    }
}

pub fn chat(
    system: &str,
    turns: &[(&str, &str)],
    keep: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(&str),
) -> Result<String, String> {
    let config = crate::config::load();
    active_provider(&config)?.chat(system, turns, keep, emit)
}

pub fn look(
    capture: &crate::vision::Capture,
    system: &str,
    prompt: &str,
    keep: &dyn Fn() -> bool,
) -> Result<String, String> {
    let config = crate::config::load();
    active_provider(&config)?.look(capture, system, prompt, keep)
}

fn messages(system: &str, turns: &[(&str, &str)]) -> Vec<serde_json::Value> {
    let mut messages = vec![serde_json::json!({ "role": "system", "content": system })];
    for (role, content) in turns {
        messages.push(serde_json::json!({ "role": role, "content": content }));
    }
    messages
}

fn request_messages(
    system: &str,
    turns: &[(&str, &str)],
    image: Option<&str>,
) -> Vec<serde_json::Value> {
    let mut out = vec![serde_json::json!({ "role": "system", "content": system })];
    for (role, content) in turns {
        if let Some(image) = image {
            if *role == "user" {
                out.push(serde_json::json!({
                    "role": role,
                    "content": [
                        { "type": "text", "text": content },
                        { "type": "image_url", "image_url": { "url": image } },
                    ]
                }));
                continue;
            }
        }
        out.push(serde_json::json!({ "role": role, "content": content }));
    }
    out
}

fn text_content(value: &serde_json::Value) -> Option<String> {
    if let Some(text) = value.as_str() {
        return (!text.is_empty()).then(|| text.to_string());
    }
    let parts = value.as_array()?;
    let mut out = String::new();
    for part in parts {
        if let Some(text) = part.get("text").and_then(|text| text.as_str()) {
            out.push_str(text);
        }
    }
    (!out.is_empty()).then_some(out)
}

fn event_content(raw: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(raw).ok()?;
    if let Some(choices) = json.get("choices").and_then(|value| value.as_array()) {
        if let Some(first) = choices.first() {
            for key in ["delta", "message"] {
                if let Some(text) = first.get(key).and_then(|value| value.get("content")) {
                    if let Some(text) = text_content(text) {
                        return Some(text);
                    }
                }
            }
            if let Some(text) = first.get("text").and_then(text_content) {
                return Some(text);
            }
        }
    }
    if let Some(text) = json
        .get("message")
        .and_then(|value| value.get("content"))
        .and_then(text_content)
    {
        return Some(text);
    }
    json.get("response").and_then(text_content)
}

fn server_error(raw: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(raw).ok()?;
    let error = json.get("error")?;
    if let Some(text) = error.as_str() {
        return Some(text.to_string());
    }
    error
        .get("message")
        .and_then(|value| value.as_str())
        .map(str::to_string)
}

#[allow(clippy::too_many_arguments)]
fn run_openai_messages(
    url: &str,
    model: &str,
    api_key: &str,
    max_tokens: usize,
    system: &str,
    turns: &[(&str, &str)],
    keep: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(&str),
) -> Result<String, String> {
    run_openai_request(
        url, model, api_key, max_tokens, system, turns, keep, emit, None,
    )
}

#[allow(clippy::too_many_arguments)]
fn run_openai_request(
    url: &str,
    model: &str,
    api_key: &str,
    max_tokens: usize,
    system: &str,
    turns: &[(&str, &str)],
    keep: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(&str),
    image: Option<&str>,
) -> Result<String, String> {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_recv_response(Some(READ_TIMEOUT))
            .timeout_per_read(Some(READ_TIMEOUT))
            .build(),
    );
    let payload = serde_json::json!({
        "model": model,
        "messages": request_messages(system, turns, image),
        "stream": true,
        "temperature": 0.3,
        "max_tokens": max_tokens,
    });
    let mut request = agent
        .post(url)
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream");
    if !api_key.trim().is_empty() {
        request = request.header("Authorization", format!("Bearer {}", api_key.trim()));
    }
    let mut response = request
        .send(payload.to_string())
        .map_err(|error| format!("the writer server could not be reached: {error}"))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        let detail = response
            .body_mut()
            .with_config()
            .limit(4096)
            .read_to_string()
            .unwrap_or_default();
        let detail = detail.trim();
        let reason = server_error(detail).unwrap_or_else(|| detail.chars().take(300).collect());
        return Err(if reason.is_empty() {
            format!("the writer server answered {status}")
        } else {
            format!("the writer server answered {status}: {reason}")
        });
    }
    let body = response.into_body();
    read_stream(
        body.into_reader(),
        keep,
        emit,
        &event_content,
        &openai_fallback,
    )
}

fn http_agent() -> ureq::Agent {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_recv_response(Some(READ_TIMEOUT))
            .timeout_per_read(Some(READ_TIMEOUT))
            .build(),
    )
}

fn response_error(status: u16, detail: &str) -> String {
    let detail = detail.trim();
    let reason = server_error(detail).unwrap_or_else(|| detail.chars().take(300).collect());
    if reason.is_empty() {
        format!("the writer server answered {status}")
    } else {
        format!("the writer server answered {status}: {reason}")
    }
}

fn read_stream<R: Read + Send + 'static>(
    reader: R,
    keep: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(&str),
    parse: &dyn Fn(&str) -> Option<String>,
    fallback: &dyn Fn(&str) -> Option<String>,
) -> Result<String, String> {
    let (sender, receiver) = mpsc::sync_channel::<Result<Vec<u8>, String>>(32);
    std::thread::spawn(move || {
        let mut reader = std::io::BufReader::new(reader);
        let mut buffer = [0u8; 1024];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => {
                    if sender.send(Ok(buffer[..count].to_vec())).is_err() {
                        break;
                    }
                }
                Err(error) => {
                    let _ = sender.send(Err(error.to_string()));
                    break;
                }
            }
        }
    });
    let mut raw: Vec<u8> = Vec::new();
    let mut pending: Vec<u8> = Vec::new();
    let mut full = String::new();
    let mut failure: Option<String> = None;
    let mut done = false;
    while !done {
        if !keep() {
            return Err("The writer stopped.".to_string());
        }
        let chunk = match receiver.recv_timeout(Duration::from_millis(25)) {
            Ok(Ok(chunk)) => chunk,
            Ok(Err(error)) => {
                failure = Some(format!("the writer connection stopped early: {error}"));
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if raw.len() < 16 * 1024 * 1024 {
            raw.extend_from_slice(&chunk);
        }
        pending.extend_from_slice(&chunk);
        while let Some(index) = pending.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = pending.drain(..=index).collect();
            let text = String::from_utf8_lossy(&line);
            let text = text.trim();
            let Some(data) = text.strip_prefix("data:") else {
                continue;
            };
            let data = data.trim();
            if data == "[DONE]" {
                done = true;
                break;
            }
            if let Some(token) = parse(data) {
                full.push_str(&token);
                emit(&token);
            }
        }
    }
    if let Some(error) = failure {
        return Err(error);
    }
    if full.is_empty() {
        let raw_text = String::from_utf8_lossy(&raw);
        let trimmed = raw_text.trim();
        if let Some(error) = server_error(trimmed) {
            return Err(format!("the writer server answered with an error: {error}"));
        }
        if let Some(content) = fallback(trimmed) {
            emit(&content);
            return Ok(content);
        }
        return Err("the writer server gave no words back.".to_string());
    }
    Ok(full)
}

fn openai_fallback(raw: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(raw).ok()?;
    if let Some(choices) = json.get("choices").and_then(|value| value.as_array()) {
        if let Some(first) = choices.first() {
            for key in ["message", "delta"] {
                if let Some(text) = first
                    .get(key)
                    .and_then(|value| value.get("content"))
                    .and_then(text_content)
                {
                    return Some(text);
                }
            }
            if let Some(text) = first.get("text").and_then(text_content) {
                return Some(text);
            }
        }
    }
    if let Some(text) = json
        .get("message")
        .and_then(|value| value.get("content"))
        .and_then(text_content)
    {
        return Some(text);
    }
    json.get("response").and_then(text_content)
}

fn strip_data_url(image: &str) -> (&str, &str) {
    let Some(rest) = image.strip_prefix("data:") else {
        return ("image/jpeg", image);
    };
    let Some((meta, data)) = rest.split_once(',') else {
        return ("image/jpeg", image);
    };
    let media = meta.strip_suffix(";base64").unwrap_or(meta);
    (media, data)
}

fn anthropic_body(
    model: &str,
    max_tokens: usize,
    system: &str,
    turns: &[(&str, &str)],
    image: Option<&str>,
) -> String {
    let mut messages: Vec<serde_json::Value> = Vec::new();
    for (role, content) in turns {
        let role = if *role == "assistant" {
            "assistant"
        } else {
            "user"
        };
        if let Some(image) = image {
            if role == "user" {
                let (media, data) = strip_data_url(image);
                messages.push(serde_json::json!({
                    "role": role,
                    "content": [
                        { "type": "text", "text": content },
                        { "type": "image", "source": { "type": "base64", "media_type": media, "data": data } }
                    ]
                }));
                continue;
            }
        }
        messages.push(serde_json::json!({ "role": role, "content": content }));
    }
    serde_json::json!({
        "model": model,
        "max_tokens": max_tokens,
        "system": system,
        "messages": messages,
        "stream": true,
        "temperature": 0.3,
    })
    .to_string()
}

fn anthropic_event(raw: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(raw).ok()?;
    if json.get("type").and_then(|value| value.as_str()) != Some("content_block_delta") {
        return None;
    }
    let delta = json.get("delta")?;
    if delta.get("type").and_then(|value| value.as_str()) != Some("text_delta") {
        return None;
    }
    let text = delta.get("text").and_then(|value| value.as_str())?;
    (!text.is_empty()).then(|| text.to_string())
}

fn anthropic_full(raw: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(raw).ok()?;
    let blocks = json.get("content")?.as_array()?;
    let mut out = String::new();
    for block in blocks {
        if block.get("type").and_then(|value| value.as_str()) == Some("text") {
            if let Some(text) = block.get("text").and_then(|value| value.as_str()) {
                out.push_str(text);
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

fn gemini_body(
    max_tokens: usize,
    system: &str,
    turns: &[(&str, &str)],
    image: Option<&str>,
) -> String {
    let contents: Vec<serde_json::Value> = turns
        .iter()
        .map(|(role, content)| {
            let role = if *role == "assistant" {
                "model"
            } else {
                "user"
            };
            let mut parts: Vec<serde_json::Value> = Vec::new();
            if let Some(image) = image {
                if role == "user" {
                    let (mime, data) = strip_data_url(image);
                    parts.push(
                        serde_json::json!({ "inlineData": { "mimeType": mime, "data": data } }),
                    );
                }
            }
            parts.push(serde_json::json!({ "text": content }));
            serde_json::json!({ "role": role, "parts": parts })
        })
        .collect();
    serde_json::json!({
        "systemInstruction": { "parts": [{ "text": system }] },
        "contents": contents,
        "generationConfig": { "temperature": 0.3, "maxOutputTokens": max_tokens },
    })
    .to_string()
}

fn gemini_event(raw: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(raw).ok()?;
    let parts = json
        .get("candidates")?
        .as_array()?
        .first()?
        .get("content")?
        .get("parts")?
        .as_array()?;
    let mut out = String::new();
    for part in parts {
        if let Some(text) = part.get("text").and_then(|value| value.as_str()) {
            out.push_str(text);
        }
    }
    (!out.is_empty()).then_some(out)
}

#[allow(clippy::too_many_arguments)]
fn run_anthropic(
    url: &str,
    model: &str,
    api_key: &str,
    max_tokens: usize,
    system: &str,
    turns: &[(&str, &str)],
    image: Option<&str>,
    keep: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(&str),
) -> Result<String, String> {
    let agent = http_agent();
    let payload = anthropic_body(model, max_tokens, system, turns, image);
    let mut request = agent
        .post(url)
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream")
        .header("anthropic-version", "2023-06-01");
    if !api_key.trim().is_empty() {
        request = request.header("x-api-key", api_key.trim());
    }
    let mut response = request
        .send(payload)
        .map_err(|error| format!("the writer server could not be reached: {error}"))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        let detail = response
            .body_mut()
            .with_config()
            .limit(4096)
            .read_to_string()
            .unwrap_or_default();
        return Err(response_error(status, &detail));
    }
    let body = response.into_body();
    read_stream(
        body.into_reader(),
        keep,
        emit,
        &anthropic_event,
        &anthropic_full,
    )
}

#[allow(clippy::too_many_arguments)]
fn run_gemini(
    base: &str,
    model: &str,
    api_key: &str,
    max_tokens: usize,
    system: &str,
    turns: &[(&str, &str)],
    image: Option<&str>,
    keep: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(&str),
) -> Result<String, String> {
    let url = gemini_endpoint(base, model, true);
    let agent = http_agent();
    let payload = gemini_body(max_tokens, system, turns, image);
    let mut request = agent
        .post(&url)
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream");
    if !api_key.trim().is_empty() {
        request = request.header("x-goog-api-key", api_key.trim());
    }
    let mut response = request
        .send(payload)
        .map_err(|error| format!("the writer server could not be reached: {error}"))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        let detail = response
            .body_mut()
            .with_config()
            .limit(4096)
            .read_to_string()
            .unwrap_or_default();
        return Err(response_error(status, &detail));
    }
    let body = response.into_body();
    read_stream(body.into_reader(), keep, emit, &gemini_event, &gemini_event)
}

mod drivers;
use drivers::{AnthropicDriver, CliDriver, GeminiDriver, LocalDriver, OpenAiDriver};
fn known_basename(program: &str) -> Option<&'static str> {
    let stem = Path::new(program)
        .file_stem()
        .and_then(|value| value.to_str())?
        .to_ascii_lowercase();
    match stem.as_str() {
        "claude" => Some("claude"),
        "codex" => Some("codex"),
        "opencode" => Some("opencode"),
        "kilocode" => Some("kilocode"),
        "gemini" => Some("gemini"),
        _ => None,
    }
}

fn cli_label(command: &str) -> &'static str {
    match parse_command(command)
        .ok()
        .and_then(|(program, _)| known_basename(&program))
    {
        Some("claude") => "Claude Code",
        Some("codex") => "Codex",
        Some("opencode") => "opencode",
        Some("kilocode") => "Kilo Code",
        Some("gemini") => "Gemini CLI",
        _ => "CLI agent",
    }
}

fn preset_args(name: &str, model: &str) -> Vec<String> {
    let base: &[&str] = match name {
        "claude" => &["-p", "--output-format", "text"],
        "codex" => &["exec", "--skip-git-repo-check"],
        "opencode" => &["run"],
        "kilocode" => &["run"],
        _ => &[],
    };
    let mut args: Vec<String> = base.iter().map(|value| (*value).to_string()).collect();
    if !model.is_empty()
        && matches!(
            name,
            "claude" | "codex" | "opencode" | "kilocode" | "gemini"
        )
    {
        args.push("--model".to_string());
        args.push(model.to_string());
    }
    if name == "codex" {
        args.push("-".to_string());
    }
    args
}

/// Models that a CLI tool reports for itself. Empty when the tool cannot list them.
pub fn cli_models(tool: &str) -> Vec<String> {
    if !matches!(tool, "opencode" | "kilocode") {
        return Vec::new();
    }
    type Cache =
        std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, Vec<String>>>>;
    static CACHE: Cache = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Some(found) = cache.lock().ok().and_then(|map| map.get(tool).cloned()) {
        return found;
    }
    let listed = list_tool_models(tool);
    if !listed.is_empty() {
        if let Ok(mut map) = cache.lock() {
            map.insert(tool.to_string(), listed.clone());
        }
    }
    listed
}

fn list_tool_models(tool: &str) -> Vec<String> {
    let Some(path) = program_path(tool) else {
        return Vec::new();
    };
    let Ok(mut command) = build_command(&path.to_string_lossy(), &["models".to_string()]) else {
        return Vec::new();
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let Ok(mut child) = command.spawn() else {
        return Vec::new();
    };
    let guard = ChildGuard::attach(&child);
    let mut stdout = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        if let Some(pipe) = stdout.take() {
            let _ = pipe.take(1024 * 1024).read_to_string(&mut out);
        }
        out
    });
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(40));
            }
            _ => {
                stop_child(&mut child, &guard);
                return Vec::new();
            }
        }
    }
    let out = reader.join().unwrap_or_default();
    let mut ids: Vec<String> = out
        .lines()
        .map(str::trim)
        .filter(|line| {
            !line.is_empty()
                && line.chars().count() <= 120
                && !line.chars().any(|ch| ch.is_control() || ch.is_whitespace())
        })
        .map(str::to_string)
        .collect();
    ids.sort();
    ids.dedup();
    ids.truncate(600);
    ids
}

fn transcript(system: &str, turns: &[(&str, &str)]) -> String {
    let mut out = String::from(system);
    out.push_str("\n\nConversation so far:\n");
    for (role, content) in turns {
        out.push_str(&format!("\n[{role}]\n{content}\n"));
    }
    out.push_str("\nReply with the assistant message only.\n");
    out
}

fn json_envelope(system: &str, turns: &[(&str, &str)], image_path: Option<&Path>) -> String {
    let mut body = serde_json::json!({
        "system": system,
        "messages": messages(system, turns)
            .into_iter()
            .skip(1)
            .collect::<Vec<_>>(),
        "tool_protocol": "Reply with one JSON object {\"tool\":\"name\",...} at a time when an action is needed; Murmur executes tools locally.",
    });
    if let Some(path) = image_path {
        body["image_path"] = serde_json::json!(path.to_string_lossy());
    }
    body.to_string()
}

#[cfg(windows)]
fn program_path(program: &str) -> Option<std::path::PathBuf> {
    let direct = Path::new(program);
    if program.contains('/') || program.contains('\\') {
        return direct.is_file().then(|| direct.to_path_buf());
    }
    let paths = std::env::var_os("PATH")?;
    let extensions = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
    for folder in std::env::split_paths(&paths) {
        if direct.extension().is_some() {
            let candidate = folder.join(program);
            if candidate.is_file() {
                return Some(candidate);
            }
            continue;
        }
        for extension in extensions.split(';') {
            if extension.is_empty() {
                continue;
            }
            let candidate = folder.join(format!("{program}{extension}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn program_path(program: &str) -> Option<std::path::PathBuf> {
    let direct = Path::new(program);
    if program.contains('/') {
        return direct.is_file().then(|| direct.to_path_buf());
    }
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths)
        .map(|folder| folder.join(program))
        .find(|candidate| candidate.is_file())
}

fn locate_program(program: &str) -> String {
    program_path(program)
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| program.to_string())
}

#[cfg(windows)]
fn quote_windows_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.chars().any(|ch| " \t\"".contains(ch)) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut slashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            slashes += 1;
        } else if ch == '"' {
            out.push_str(&"\\".repeat(slashes * 2 + 1));
            out.push('"');
            slashes = 0;
        } else {
            out.push_str(&"\\".repeat(slashes));
            slashes = 0;
            out.push(ch);
        }
    }
    out.push_str(&"\\".repeat(slashes * 2));
    out.push('"');
    out
}

fn build_command(program: &str, args: &[String]) -> Result<std::process::Command, String> {
    let program = locate_program(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let lower = program.to_ascii_lowercase();
        if lower.ends_with(".cmd") || lower.ends_with(".bat") {
            let mut line = quote_windows_arg(&program);
            for arg in args {
                line.push(' ');
                line.push_str(&quote_windows_arg(arg));
            }
            let mut command = crate::quiet::command("cmd.exe");
            command.arg("/C").raw_arg(line);
            return Ok(command);
        }
    }
    let mut command = crate::quiet::command(&program);
    command.args(args);
    Ok(command)
}

#[cfg(windows)]
mod job {
    use std::ffi::c_void;

    type Handle = *mut c_void;
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: i32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;

    #[repr(C)]
    struct BasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    struct IoCounters {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }

    #[repr(C)]
    struct ExtendedLimitInformation {
        basic: BasicLimitInformation,
        io: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(attributes: *mut c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(
            job: Handle,
            class: i32,
            info: *const c_void,
            length: u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
        fn TerminateJobObject(job: Handle, exit_code: u32) -> i32;
        fn CloseHandle(object: Handle) -> i32;
    }

    pub(super) struct Job {
        handle: Handle,
    }

    unsafe impl Send for Job {}

    impl Job {
        pub(super) fn new() -> Option<Job> {
            let handle = unsafe { CreateJobObjectW(std::ptr::null_mut(), std::ptr::null()) };
            if handle.is_null() {
                return None;
            }
            let info = ExtendedLimitInformation {
                basic: BasicLimitInformation {
                    per_process_user_time_limit: 0,
                    per_job_user_time_limit: 0,
                    limit_flags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                    minimum_working_set_size: 0,
                    maximum_working_set_size: 0,
                    active_process_limit: 0,
                    affinity: 0,
                    priority_class: 0,
                    scheduling_class: 0,
                },
                io: IoCounters {
                    read_operation_count: 0,
                    write_operation_count: 0,
                    other_operation_count: 0,
                    read_transfer_count: 0,
                    write_transfer_count: 0,
                    other_transfer_count: 0,
                },
                process_memory_limit: 0,
                job_memory_limit: 0,
                peak_process_memory_used: 0,
                peak_job_memory_used: 0,
            };
            let set = unsafe {
                SetInformationJobObject(
                    handle,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                    (&raw const info).cast(),
                    std::mem::size_of::<ExtendedLimitInformation>() as u32,
                )
            };
            if set == 0 {
                unsafe {
                    CloseHandle(handle);
                }
                return None;
            }
            Some(Job { handle })
        }

        pub(super) fn assign(&self, process: Handle) -> bool {
            unsafe { AssignProcessToJobObject(self.handle, process) != 0 }
        }

        pub(super) fn terminate(&self) {
            unsafe {
                TerminateJobObject(self.handle, 1);
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

struct ChildGuard {
    #[cfg(windows)]
    job: Option<job::Job>,
}

impl ChildGuard {
    fn attach(child: &Child) -> Self {
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            let job = job::Job::new().filter(|job| job.assign(child.as_raw_handle().cast()));
            Self { job }
        }
        #[cfg(not(windows))]
        {
            let _ = child;
            Self {}
        }
    }
}

fn stop_child(child: &mut Child, guard: &ChildGuard) {
    #[cfg(windows)]
    if let Some(job) = guard.job.as_ref() {
        job.terminate();
        let _ = child.wait();
        return;
    }
    #[cfg(windows)]
    {
        let pid = child.id().to_string();
        let _ = crate::quiet::command("taskkill")
            .args(["/F", "/T", "/PID", &pid])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(windows))]
    let _ = guard;
    let _ = child.kill();
    let _ = child.wait();
}

fn run_cli(
    raw_command: &str,
    system: &str,
    turns: &[(&str, &str)],
    keep: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(&str),
) -> Result<String, String> {
    run_cli_with_image(raw_command, system, turns, None, keep, emit)
}

fn run_cli_vision(
    raw_command: &str,
    system: &str,
    prompt: &str,
    jpeg: &[u8],
    keep: &dyn Fn() -> bool,
) -> Result<String, String> {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or(0);
    let path =
        std::env::temp_dir().join(format!("murmur-screen-{}-{nonce}.jpg", std::process::id()));
    std::fs::write(&path, jpeg)
        .map_err(|error| format!("the screenshot could not be saved for the CLI: {error}"))?;
    let joined = format!(
        "{prompt}\n\nA screenshot of the screen is saved at this image file: {}\nOpen and look at that image to answer the question.",
        path.display()
    );
    let result = run_cli_with_image(
        raw_command,
        system,
        &[("user", joined.as_str())],
        Some(path.as_path()),
        keep,
        &mut |_| {},
    );
    let _ = std::fs::remove_file(&path);
    result
}

fn run_cli_with_image(
    raw_command: &str,
    system: &str,
    turns: &[(&str, &str)],
    image_path: Option<&Path>,
    keep: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(&str),
) -> Result<String, String> {
    let (program, args) = parse_command(raw_command)?;
    let known = known_basename(&program);
    let args = if args.is_empty() {
        let chosen = crate::config::load().writer_model.trim().to_string();
        match known {
            Some(name) => preset_args(name, &chosen),
            None => Vec::new(),
        }
    } else {
        args
    };
    let custom = known.is_none();
    let mut command = build_command(&program, &args)?;
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| format!("cannot start the writer command {program}: {error}"))?;
    let guard = ChildGuard::attach(&child);
    let input = if custom {
        json_envelope(system, turns, image_path)
    } else {
        transcript(system, turns)
    };
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (sender, receiver) = mpsc::sync_channel::<Vec<u8>>(1);
    let out_reader = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(mut stdout) = stdout {
            let _ = stdout.read_to_end(&mut buffer);
        }
        let _ = sender.send(buffer);
    });
    let err_reader = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(mut stderr) = stderr {
            let _ = stderr.read_to_end(&mut buffer);
        }
        buffer
    });
    let write_result = match child.stdin.take() {
        Some(mut stdin) => stdin.write_all(input.as_bytes()),
        None => Err(std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            "the command closed its input",
        )),
    };
    if let Err(error) = write_result {
        stop_child(&mut child, &guard);
        let _ = out_reader.join();
        let _ = err_reader.join();
        return Err(format!("cannot send the prompt to {program}: {error}"));
    }
    let output = loop {
        if !keep() {
            stop_child(&mut child, &guard);
            let _ = out_reader.join();
            let _ = err_reader.join();
            return Err("The writer stopped.".to_string());
        }
        match receiver.recv_timeout(Duration::from_millis(25)) {
            Ok(buffer) => break buffer,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break Vec::new(),
        }
    };
    let _ = out_reader.join();
    let errors = err_reader.join().unwrap_or_default();
    let status = child
        .wait()
        .map_err(|error| format!("the writer command did not finish: {error}"))?;
    if !status.success() {
        let detail = String::from_utf8_lossy(&errors);
        let detail = detail.trim();
        let tail: String = detail
            .chars()
            .rev()
            .take(400)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        return Err(if tail.is_empty() {
            format!("the writer command failed with {status}")
        } else {
            format!("the writer command failed with {status}: {tail}")
        });
    }
    if output.len() > CLI_OUTPUT_LIMIT {
        return Err("the writer command returned too much text".to_string());
    }
    let text = String::from_utf8_lossy(&output).into_owned();
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("the writer command gave no words back.".to_string());
    }
    let value = if trimmed.starts_with('{') {
        serde_json::from_str::<serde_json::Value>(trimmed).ok()
    } else {
        None
    };
    let text = value
        .as_ref()
        .and_then(|json| json.get("text").and_then(|value| value.as_str()))
        .map(str::to_string)
        .unwrap_or(text);
    emit(&text);
    Ok(text)
}

#[cfg(test)]
mod tests;
