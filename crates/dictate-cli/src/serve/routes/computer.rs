// SPDX-License-Identifier: AGPL-3.0-only
use super::super::auth::authorised;
use super::super::http::{error_json, respond_json, Stream};
use super::super::{text_field, Flow};
use base64::Engine as _;

pub(crate) fn route(
    method: &str,
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
    body: &[u8],
) -> Option<Result<Flow, String>> {
    let known = matches!(
        (method, path),
        ("GET", "/reminders" | "/activity")
            | (
                "POST",
                "/reminders/cancel" | "/activity/undo" | "/computer/listen"
            )
    );
    if !known {
        return None;
    }
    if !authorised(headers, token) {
        return Some(
            respond_json(stream, "401 Unauthorized", &error_json("wrong token"))
                .map(|()| Flow::Serve),
        );
    }
    Some(match (method, path) {
        ("GET", "/reminders") => {
            respond_json(stream, "200 OK", &crate::reminders::as_json()).map(|()| Flow::Serve)
        }
        ("GET", "/activity") => {
            respond_json(stream, "200 OK", &crate::activity::as_json()).map(|()| Flow::Serve)
        }
        ("POST", "/reminders/cancel") => reminders_cancel(stream, body),
        ("POST", "/computer/listen") => computer_listen(stream, body),
        _ => activity_undo(stream),
    })
}

fn computer_listen(stream: &mut dyn Stream, body: &[u8]) -> Result<Flow, String> {
    let max_ms = serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|value| value.get("max_ms").and_then(|item| item.as_u64()))
        .unwrap_or(12_000)
        .clamp(2_000, 15_000) as u32;
    match crate::computer_audio::listen(max_ms) {
        Ok(Some(capture)) => {
            let audio = base64::engine::general_purpose::STANDARD.encode(&capture.wav);
            let reply = serde_json::json!({
                "heard": true,
                "audio": audio,
                "ms": capture.ms,
                "peak": capture.peak,
            });
            respond_json(stream, "200 OK", &reply.to_string()).map(|()| Flow::Serve)
        }
        Ok(None) => respond_json(stream, "200 OK", "{\"heard\":false}").map(|()| Flow::Serve),
        Err(message) => respond_json(stream, "500 Internal Server Error", &error_json(&message))
            .map(|()| Flow::Serve),
    }
}

fn reminders_cancel(stream: &mut dyn Stream, body: &[u8]) -> Result<Flow, String> {
    let request: serde_json::Value = match serde_json::from_slice(body) {
        Ok(value) => value,
        Err(error) => {
            return respond_json(stream, "400 Bad Request", &error_json(&error.to_string()))
                .map(|()| Flow::Serve);
        }
    };
    let id = text_field(&request, "id");
    if id.is_empty() {
        return respond_json(
            stream,
            "400 Bad Request",
            &error_json("a reminder is named by its id"),
        )
        .map(|()| Flow::Serve);
    }
    match crate::reminders::cancel(&id) {
        Ok(()) => {
            respond_json(stream, "200 OK", &crate::reminders::as_json()).map(|()| Flow::Serve)
        }
        Err(message) => {
            respond_json(stream, "404 Not Found", &error_json(&message)).map(|()| Flow::Serve)
        }
    }
}

fn activity_undo(stream: &mut dyn Stream) -> Result<Flow, String> {
    match crate::pc::undo_last() {
        Ok(done) => {
            crate::activity::record("undo", "", &done, true);
            let activity: serde_json::Value =
                serde_json::from_str(&crate::activity::as_json()).unwrap_or_default();
            respond_json(
                stream,
                "200 OK",
                &serde_json::json!({ "text": done, "activity": activity }).to_string(),
            )
            .map(|()| Flow::Serve)
        }
        Err(message) => {
            respond_json(stream, "409 Conflict", &error_json(&message)).map(|()| Flow::Serve)
        }
    }
}
