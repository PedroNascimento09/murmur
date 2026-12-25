// SPDX-License-Identifier: AGPL-3.0-only
use std::io::Read;
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::{gemini_endpoint, CONNECT_TIMEOUT, READ_TIMEOUT};

static AGENTS: Mutex<Vec<(String, ureq::Agent)>> = Mutex::new(Vec::new());
static LAST_WARM: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());
const WARM_GAP: Duration = Duration::from_secs(15);

pub(super) fn origin(url: &str) -> String {
    let Some(scheme) = url.find("://") else {
        return String::new();
    };
    let rest = &url[scheme + 3..];
    let host = rest.split('/').next().unwrap_or("");
    let host = host.split(['?', '#']).next().unwrap_or("");
    if host.is_empty() {
        String::new()
    } else {
        url[..scheme + 3 + host.len()].to_string()
    }
}

fn agent_for(url: &str) -> ureq::Agent {
    let key = origin(url);
    if let Ok(list) = AGENTS.lock() {
        if let Some((_, agent)) = list.iter().find(|(kept, _)| *kept == key) {
            return agent.clone();
        }
    }
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .no_delay(true)
            .max_idle_age(Duration::from_secs(120))
            .max_idle_connections(4)
            .max_idle_connections_per_host(2)
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_recv_response(Some(READ_TIMEOUT))
            .timeout_per_read(Some(READ_TIMEOUT))
            .build(),
    );
    if let Ok(mut list) = AGENTS.lock() {
        if let Some((_, kept)) = list.iter().find(|(kept, _)| *kept == key) {
            return kept.clone();
        }
        if list.len() >= 16 {
            list.remove(0);
        }
        list.push((key, agent.clone()));
    }
    agent
}

/// Opens the TLS connection and keeps it idle for the next real request. No
/// prompt, audio or screen content is sent.
pub(in crate::writer::provider) fn prewarm(url: &str) {
    let base = origin(url);
    let Some(host) = base.split("://").nth(1) else {
        return;
    };
    if host.is_empty() {
        return;
    }
    if let Ok(mut list) = LAST_WARM.lock() {
        if list
            .iter()
            .any(|(kept, at)| *kept == base && at.elapsed() < WARM_GAP)
        {
            return;
        }
        list.retain(|(kept, _)| *kept != base);
        if list.len() >= 8 {
            list.remove(0);
        }
        list.push((base.clone(), Instant::now()));
    }
    let agent = agent_for(&base);
    let target = format!("{base}/");
    let _ = std::thread::Builder::new()
        .name("murmur-http-warm".to_string())
        .spawn(move || {
            let _ = agent.head(&target).call();
        });
}

pub(super) fn messages(system: &str, turns: &[(&str, &str)]) -> Vec<serde_json::Value> {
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
        return (!text.is_empty()).then_some(text.to_string());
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

pub(super) fn event_content(raw: &str) -> Option<String> {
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

pub(super) fn retryable_status(status: u16) -> bool {
    matches!(status, 429 | 503)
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
pub(super) fn run_openai_messages(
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
pub(super) fn run_openai_request(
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
    let agent = agent_for(url);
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
    let mut response = request.send(payload.to_string()).map_err(|error| {
        format!(
            "the writer server could not be reached: {}",
            crate::secure::redact(&error.to_string())
        )
    })?;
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
        &event_content,
        &openai_fallback,
    )
}

fn response_error(status: u16, detail: &str) -> String {
    let detail = detail.trim();
    let reason = crate::secure::redact(
        &server_error(detail).unwrap_or_else(|| detail.chars().take(300).collect()),
    );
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
                failure = Some(format!(
                    "the writer connection stopped early: {}",
                    crate::secure::redact(&error)
                ));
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
            return Err(format!(
                "the writer server answered with an error: {}",
                crate::secure::redact(&error)
            ));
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
    (!text.is_empty()).then_some(text.to_string())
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
pub(super) fn run_anthropic(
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
    let agent = agent_for(url);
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
pub(super) fn run_gemini(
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
    let agent = agent_for(&url);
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
