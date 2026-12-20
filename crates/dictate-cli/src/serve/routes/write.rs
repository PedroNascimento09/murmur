// SPDX-License-Identifier: AGPL-3.0-only
use super::super::auth::authorised;
use super::super::events::{self, AgentEvent};
use super::super::http::{error_json, respond_json, Stream};
use super::super::session::Session;
use super::super::{sse, Flow};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Landing {
    Skip,
    Insert,
    Draft,
}

fn landing_plan(lands: bool, has_text: bool, review: bool, same_window: bool) -> Landing {
    if !lands || !has_text {
        return Landing::Skip;
    }
    if review || !same_window {
        return Landing::Draft;
    }
    Landing::Insert
}

pub(super) fn busy() -> bool {
    crate::coordinator::busy()
}

pub(super) fn agent_state() -> serde_json::Value {
    let task = crate::task::current();
    let mut body = task
        .as_ref()
        .map(|state| serde_json::to_value(state).unwrap_or(serde_json::json!({})))
        .unwrap_or_else(|| serde_json::json!({ "status": "idle" }));
    if task.is_none() {
        body["status"] = serde_json::json!("idle");
    }
    let status = crate::coordinator::status();
    body["busy"] = serde_json::json!(status.busy);
    body["paused"] = serde_json::json!(
        status.paused
            || task
                .as_ref()
                .is_some_and(|state| state.status == crate::task::Status::Paused)
    );
    body["stopped"] = serde_json::json!(
        status.stopped
            || task
                .as_ref()
                .is_some_and(|state| state.status == crate::task::Status::Stopped)
    );
    body["phase"] = serde_json::json!(status.phase);
    if let Some(speech) = status.speech {
        body["speech"] = speech;
    }
    body
}

pub(super) fn pause() -> serde_json::Value {
    crate::coordinator::pause();
    agent_state()
}

pub(super) fn stop() -> serde_json::Value {
    crate::coordinator::stop();
    crate::pointer::hide();
    agent_state()
}

pub(super) fn resume() -> Option<bool> {
    crate::coordinator::resume()
}

pub(super) fn clear_annotations() {
    crate::coordinator::clear_annotations();
}

pub(super) fn wait_idle(timeout: std::time::Duration) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    while busy() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    !busy()
}

pub(crate) fn route(
    method: &str,
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
    body: &[u8],
    session: &Session,
) -> Option<Result<Flow, String>> {
    if !matches!(
        (method, path),
        ("POST", "/write")
            | ("POST", "/write/prepare")
            | ("POST", "/write/tool-models")
            | ("POST", "/write/install")
            | ("POST", "/write/use")
            | ("POST", "/write/cancel")
            | ("POST", "/write/confirm")
            | ("POST", "/write/decline")
            | ("GET", "/screen/rect")
            | ("GET", "/write/state")
            | ("GET", "/write/discover")
    ) {
        return None;
    }
    Some(handle(path, stream, headers, token, body, session))
}

fn handle(
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
    body: &[u8],
    session: &Session,
) -> Result<Flow, String> {
    if !authorised(headers, token) {
        return respond_json(stream, "401 Unauthorized", "{\"error\":\"wrong token\"}")
            .map(|()| Flow::Serve);
    }
    if path == "/write/state" {
        return respond_json(
            stream,
            "200 OK",
            &crate::writer::provider::state().to_string(),
        )
        .map(|()| Flow::Serve);
    }
    if path == "/write/discover" {
        return respond_json(
            stream,
            "200 OK",
            &crate::writer::provider::discover().to_string(),
        )
        .map(|()| Flow::Serve);
    }
    if path == "/write/tool-models" {
        let asked: serde_json::Value =
            serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
        let tool = asked
            .get("tool")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        let models = crate::writer::provider::cli_models(tool);
        return respond_json(
            stream,
            "200 OK",
            &serde_json::json!({ "tool": tool, "models": models }).to_string(),
        )
        .map(|()| Flow::Serve);
    }
    if path == "/write/prepare" {
        if !crate::writer::provider::is_local() {
            return match crate::writer::provider::prepare() {
                Ok(()) => respond_json(stream, "200 OK", "{\"ready\":true}").map(|()| Flow::Serve),
                Err(reason) => {
                    respond_json(stream, "409 Conflict", &error_json(&reason)).map(|()| Flow::Serve)
                }
            };
        }
        let asked: serde_json::Value =
            serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
        let target = asked
            .get("id")
            .and_then(|value| value.as_str())
            .and_then(|value| crate::generate::model(value))
            .map(|entry| entry.id)
            .unwrap_or(crate::generate::active().id);
        if crate::generate::state()["ready"].as_bool().unwrap_or(false) {
            return respond_json(stream, "200 OK", "{\"ready\":true}").map(|()| Flow::Serve);
        }
        if let Some(reason) = crate::generate::missing() {
            return respond_json(stream, "409 Conflict", &error_json(&reason))
                .map(|()| Flow::Serve);
        }
        crate::generate::mark_starting();
        std::thread::spawn(move || {
            let _ = crate::generate::ensure_for(target);
        });
        return respond_json(stream, "202 Accepted", "{\"started\":true}").map(|()| Flow::Serve);
    }
    if path == "/write/install" {
        let asked: serde_json::Value =
            serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
        let id = asked
            .get("id")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        let Some(entry) = crate::generate::model(id) else {
            return respond_json(
                stream,
                "404 Not Found",
                &serde_json::json!({ "error": "there is no writer model called that" }).to_string(),
            )
            .map(|()| Flow::Serve);
        };
        if crate::generate::download_active() || crate::models::installing().is_some() {
            return respond_json(
                stream,
                "409 Conflict",
                &serde_json::json!({ "error": "another download is already running" }).to_string(),
            )
            .map(|()| Flow::Serve);
        }
        let target = entry.id;
        std::thread::spawn(move || {
            let _ = crate::generate::download_model(target);
        });
        return respond_json(
            stream,
            "202 Accepted",
            &serde_json::json!({ "started": true, "id": id }).to_string(),
        )
        .map(|()| Flow::Serve);
    }
    if path == "/write/use" {
        let asked: serde_json::Value =
            serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
        let id = asked
            .get("id")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        match crate::generate::set_active(id) {
            Ok(()) => {
                std::thread::spawn(|| {
                    let _ = crate::generate::ensure();
                });
                return respond_json(
                    stream,
                    "200 OK",
                    &serde_json::json!({ "active": crate::generate::active().id }).to_string(),
                )
                .map(|()| Flow::Serve);
            }
            Err(error) => {
                return respond_json(
                    stream,
                    "409 Conflict",
                    &serde_json::json!({ "error": error }).to_string(),
                )
                .map(|()| Flow::Serve);
            }
        }
    }
    if path == "/screen/rect" {
        let asked = crate::screen::pending_rect();
        return match asked {
            Ok(rect) => respond_json(
                stream,
                "200 OK",
                &serde_json::json!({
                    "x": rect.x,
                    "y": rect.y,
                    "width": rect.width,
                    "height": rect.height,
                })
                .to_string(),
            )
            .map(|()| Flow::Serve),
            Err(error) => {
                respond_json(stream, "409 Conflict", &error_json(&error)).map(|()| Flow::Serve)
            }
        };
    }
    if path == "/write/confirm" {
        let confirmed = crate::coordinator::confirm();
        return match confirmed {
            Ok(done) => respond_json(
                stream,
                "200 OK",
                &serde_json::json!({ "text": done }).to_string(),
            )
            .map(|()| Flow::Serve),
            Err(error) => {
                respond_json(stream, "409 Conflict", &error_json(&error)).map(|()| Flow::Serve)
            }
        };
    }
    if path == "/write/decline" {
        let text = crate::coordinator::decline();
        return respond_json(
            stream,
            "200 OK",
            &serde_json::json!({ "text": text }).to_string(),
        )
        .map(|()| Flow::Serve);
    }
    if path == "/write/cancel" {
        if crate::generate::cancel_download() {
            return respond_json(stream, "200 OK", "{\"cancelled\":true}").map(|()| Flow::Serve);
        }
        return respond_json(
            stream,
            "409 Conflict",
            "{\"error\":\"no download is running\"}",
        )
        .map(|()| Flow::Serve);
    }
    let asked: serde_json::Value = serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
    let at_cursor = asked
        .get("at_cursor")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    let text = asked
        .get("text")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();
    if text.trim().is_empty() {
        return respond_json(
            stream,
            "400 Bad Request",
            "{\"error\":\"nothing to write\"}",
        )
        .map(|()| Flow::Serve);
    }
    if let Some(reason) = crate::writer::provider::missing() {
        return respond_json(stream, "409 Conflict", &error_json(&reason)).map(|()| Flow::Serve);
    }
    let lands = at_cursor && crate::writer::writes_at_cursor(&text);
    let review = crate::config::load().writer_review;
    let target_window = session.captured_window();
    let (sender, receiver) = events::channel();
    let keep = Arc::new(AtomicBool::new(true));
    let turn = crate::coordinator::StartTurn {
        text,
        app: session.target_app().unwrap_or_default(),
        window: session.captured_window(),
        events: sender,
        keep: Arc::clone(&keep),
    };
    if !crate::coordinator::start(turn) {
        return respond_json(
            stream,
            "409 Conflict",
            "{\"error\":\"the writer is already writing\"}",
        )
        .map(|()| Flow::Serve);
    }
    let outcome = sse::stream(stream, receiver, |event| match event {
        AgentEvent::Preparing(message) => (
            serde_json::json!({ "preparing": message }).to_string(),
            false,
        ),
        AgentEvent::Step(step) => (serde_json::json!({ "step": step }).to_string(), false),
        AgentEvent::Token(token) => (serde_json::json!({ "token": token }).to_string(), false),
        AgentEvent::State(state) => (
            serde_json::json!({ "state": state, "done": false }).to_string(),
            false,
        ),
        AgentEvent::Annotation(scene) => (
            serde_json::json!({ "annotation": scene, "done": false }).to_string(),
            false,
        ),
        AgentEvent::ClearAnnotations => (
            serde_json::json!({ "clear_annotations": true }).to_string(),
            false,
        ),
        AgentEvent::Paused(state) => (
            serde_json::json!({ "paused": true, "state": state, "done": true }).to_string(),
            true,
        ),
        AgentEvent::Stopped(state) => (
            serde_json::json!({ "stopped": true, "state": state, "done": true }).to_string(),
            true,
        ),
        AgentEvent::Done(full, action) => {
            let mut answer = serde_json::json!({ "text": full, "done": true });
            if !action.is_empty() {
                answer["action"] = serde_json::json!(action);
            } else {
                let same_window = target_window.is_some()
                    && crate::insert::foreground()
                        .ok()
                        .is_some_and(|(window, _)| Some(window) == target_window);
                match landing_plan(lands, !full.trim().is_empty(), review, same_window) {
                    Landing::Insert => match session.insert_text(full.trim(), "", 0) {
                        Ok(()) => answer["inserted"] = serde_json::json!(true),
                        Err(error) => {
                            answer["draft"] = serde_json::json!(true);
                            answer["insert_note"] = serde_json::json!(error);
                        }
                    },
                    Landing::Draft => answer["draft"] = serde_json::json!(true),
                    Landing::Skip => {}
                }
            }
            (answer.to_string(), true)
        }
        AgentEvent::Confirm(text) => (
            serde_json::json!({ "confirm": text, "done": true }).to_string(),
            true,
        ),
        AgentEvent::Error(message) => (
            serde_json::json!({ "error": message, "done": true }).to_string(),
            true,
        ),
    });
    keep.store(false, Ordering::Relaxed);
    if !matches!(&outcome, Ok(true)) {
        crate::coordinator::stop();
    }
    outcome.map(|_| Flow::Serve)
}

#[cfg(test)]
mod tests {
    use super::{landing_plan, Landing};

    #[test]
    fn ai_writer_lands_only_for_voice_writing_requests() {
        assert_eq!(landing_plan(true, true, false, true), Landing::Insert);
        assert_eq!(landing_plan(true, true, true, true), Landing::Draft);
        assert_eq!(landing_plan(true, true, false, false), Landing::Draft);
        assert_eq!(landing_plan(false, true, false, true), Landing::Skip);
        assert_eq!(landing_plan(true, false, false, true), Landing::Skip);
    }
}
