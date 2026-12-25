// SPDX-License-Identifier: AGPL-3.0-only
use super::super::auth::authorised;
use super::super::events::{self, AgentEvent};
use super::super::http::{error_json, respond_json, Stream};
use super::super::session::Session;
use super::super::{sse, Flow};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Landing {
    Skip,
    Insert,
    Draft,
}

fn install_vision_if_allowed() {
    if crate::writer::provider::screen_vision_allowed() {
        let _ = crate::generate::vision::auto_install();
    }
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

struct CursorStream {
    window: usize,
    enabled: bool,
    tick: u64,
    pending: String,
    typed: String,
    stopped: bool,
    note: String,
}

impl CursorStream {
    fn new(window: Option<usize>, enabled: bool) -> Self {
        Self {
            window: window.unwrap_or(0),
            enabled: enabled && window.is_some(),
            tick: crate::screen::last_input_tick(),
            pending: String::new(),
            typed: String::new(),
            stopped: false,
            note: String::new(),
        }
    }

    fn front(&self) -> bool {
        crate::insert::foreground().is_ok_and(|(window, _)| window == self.window)
    }

    fn write(&mut self, text: &str) -> bool {
        if self.stopped || text.is_empty() {
            return false;
        }
        if !self.front() {
            self.stopped = true;
            self.note = "Typing stopped because the window changed.".to_string();
            return false;
        }
        if crate::screen::last_input_tick() != self.tick {
            self.stopped = true;
            self.note = "Typing stopped because you used the keyboard or mouse.".to_string();
            return false;
        }
        if let Err(error) = crate::insert::type_chunk(self.window, text) {
            self.stopped = true;
            self.note = error;
            return false;
        }
        self.typed.push_str(text);
        std::thread::sleep(std::time::Duration::from_millis(2));
        self.tick = crate::screen::last_input_tick();
        true
    }

    /// Types complete words as tokens arrive. The unfinished last word waits
    /// for the next token, or for the final flush when the reply ends.
    fn push(&mut self, token: &str) {
        if !self.enabled || self.stopped {
            return;
        }
        self.pending.push_str(token);
        loop {
            let trimmed = self.pending.trim_end();
            let cut = match trimmed.rfind(char::is_whitespace) {
                Some(at) if !trimmed[..at].is_empty() => {
                    Some(at + self.pending[at..].chars().next().map_or(1, char::len_utf8))
                }
                Some(_) => None,
                None if self.pending.chars().count() >= 40 => Some(self.pending.len()),
                None => None,
            };
            let Some(cut) = cut else { break };
            let chunk: String = self.pending.drain(..cut).collect();
            if !self.write(&chunk) {
                break;
            }
        }
    }

    fn finish(&mut self) {
        if !self.enabled || self.stopped {
            return;
        }
        let tail = std::mem::take(&mut self.pending);
        if !tail.is_empty() {
            self.write(&tail);
        }
    }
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
    body["mode"] = serde_json::json!(crate::config::load().agent_mode());
    if let Some(detail) = status.detail {
        body["detail"] = serde_json::json!(detail);
    }
    if let Some(speech) = status.speech {
        body["speech"] = speech;
    }
    let confirm_in = crate::screen::confirm_remaining()
        .or_else(crate::desktop::confirm_remaining)
        .or_else(crate::pc::confirm_remaining);
    if let Some(seconds) = confirm_in {
        body["confirm_in"] = serde_json::json!(seconds);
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

pub(super) fn panic_stop() -> serde_json::Value {
    crate::coordinator::stop();
    crate::early_intent::clear_staged();
    crate::eyes::clear_ring();
    crate::coordinator::clear_annotations();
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
            | ("POST", "/write/setup")
            | ("POST", "/write/use")
            | ("POST", "/write/cancel")
            | ("POST", "/write/confirm")
            | ("POST", "/write/decline")
            | ("POST", "/eyes/vision/install")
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
                Ok(()) => {
                    std::thread::spawn(install_vision_if_allowed);
                    respond_json(stream, "200 OK", "{\"ready\":true}").map(|()| Flow::Serve)
                }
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
            std::thread::spawn(|| {
                let _ = crate::generate::warm_prefix(&crate::writer::warm_prompt());
                install_vision_if_allowed();
            });
            return respond_json(stream, "200 OK", "{\"ready\":true}").map(|()| Flow::Serve);
        }
        if let Some(reason) = crate::generate::missing() {
            return respond_json(stream, "409 Conflict", &error_json(&reason))
                .map(|()| Flow::Serve);
        }
        crate::generate::mark_starting();
        std::thread::spawn(move || {
            if crate::generate::ensure_for(target).is_ok() {
                let _ = crate::generate::warm_prefix(&crate::writer::warm_prompt());
                install_vision_if_allowed();
            }
        });
        return respond_json(stream, "202 Accepted", "{\"started\":true}").map(|()| Flow::Serve);
    }
    if path == "/write/setup" {
        let entry = crate::generate::model(crate::generate::recommended())
            .ok_or_else(|| "the recommended writer model is missing".to_string())?;
        if crate::generate::installed(entry.id).0 {
            if let Err(error) = crate::generate::set_active(entry.id) {
                return respond_json(stream, "409 Conflict", &error_json(&error))
                    .map(|()| Flow::Serve);
            }
            let id = entry.id;
            std::thread::spawn(move || {
                if crate::generate::ensure_for(id).is_ok() {
                    let _ = crate::generate::warm_prefix(&crate::writer::warm_prompt());
                    install_vision_if_allowed();
                }
            });
            return respond_json(
                stream,
                "200 OK",
                &serde_json::json!({
                    "id": entry.id,
                    "name": entry.name,
                    "installing": false,
                })
                .to_string(),
            )
            .map(|()| Flow::Serve);
        }
        if crate::models::installing().is_some() {
            return respond_json(
                stream,
                "409 Conflict",
                &serde_json::json!({ "error": "another download is already running" }).to_string(),
            )
            .map(|()| Flow::Serve);
        }
        let target = entry.id;
        match crate::generate::reserve_download(target) {
            Ok(true) => {
                std::thread::spawn(move || {
                    if crate::generate::download_reserved(target).is_ok() {
                        let _ = crate::generate::set_active(target);
                        if crate::generate::ensure_for(target).is_ok() {
                            let _ = crate::generate::warm_prefix(&crate::writer::warm_prompt());
                        }
                        install_vision_if_allowed();
                    }
                });
            }
            Ok(false) => {}
            Err(reason) => {
                return respond_json(
                    stream,
                    "409 Conflict",
                    &serde_json::json!({ "error": reason }).to_string(),
                )
                .map(|()| Flow::Serve);
            }
        }
        return respond_json(
            stream,
            "202 Accepted",
            &serde_json::json!({
                "id": entry.id,
                "name": entry.name,
                "installing": true,
            })
            .to_string(),
        )
        .map(|()| Flow::Serve);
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
        if crate::generate::installed(entry.id).0 {
            return respond_json(
                stream,
                "200 OK",
                &serde_json::json!({ "installed": true, "id": id }).to_string(),
            )
            .map(|()| Flow::Serve);
        }
        if crate::models::installing().is_some() {
            return respond_json(
                stream,
                "409 Conflict",
                &serde_json::json!({ "error": "another download is already running" }).to_string(),
            )
            .map(|()| Flow::Serve);
        }
        let target = entry.id;
        match crate::generate::reserve_download(target) {
            Ok(true) => {
                std::thread::spawn(move || {
                    if crate::generate::download_reserved(target).is_ok() {
                        install_vision_if_allowed();
                    }
                });
            }
            Ok(false) => {}
            Err(reason) => {
                return respond_json(
                    stream,
                    "409 Conflict",
                    &serde_json::json!({ "error": reason }).to_string(),
                )
                .map(|()| Flow::Serve);
            }
        }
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
                    if crate::generate::ensure().is_ok() {
                        install_vision_if_allowed();
                    }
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
    if path == "/eyes/vision/install" {
        let asked: serde_json::Value =
            serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
        let wanted = asked
            .get("id")
            .and_then(|value| value.as_str())
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_string)
            .or_else(|| crate::generate::vision::recommended().map(str::to_string));
        let Some(id) = wanted else {
            return respond_json(
                stream,
                "409 Conflict",
                &error_json(
                    "This computer does not have enough memory for a screen vision model. Windows OCR and the accessibility tree still work.",
                ),
            )
            .map(|()| Flow::Serve);
        };
        let Some(entry) = crate::generate::vision::profile(&id) else {
            return respond_json(
                stream,
                "404 Not Found",
                &serde_json::json!({ "error": "there is no screen vision model called that" })
                    .to_string(),
            )
            .map(|()| Flow::Serve);
        };
        if crate::models::installing().is_some() {
            return respond_json(
                stream,
                "409 Conflict",
                &serde_json::json!({ "error": "another download is already running" }).to_string(),
            )
            .map(|()| Flow::Serve);
        }
        let target = entry.id;
        match crate::generate::reserve_download(target) {
            Ok(true) => {
                std::thread::spawn(move || {
                    let _ = crate::generate::vision::install_reserved(target);
                });
            }
            Ok(false) => {}
            Err(reason) => {
                return respond_json(
                    stream,
                    "409 Conflict",
                    &serde_json::json!({ "error": reason }).to_string(),
                )
                .map(|()| Flow::Serve);
            }
        }
        return respond_json(
            stream,
            "202 Accepted",
            &serde_json::json!({ "started": true, "id": target }).to_string(),
        )
        .map(|()| Flow::Serve);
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
            Ok(done) => {
                let resume = crate::task::current().is_some_and(|state| {
                    state.status == crate::task::Status::Paused && state.pending_steps() > 0
                });
                respond_json(
                    stream,
                    "200 OK",
                    &serde_json::json!({ "text": done, "resume": resume }).to_string(),
                )
                .map(|()| Flow::Serve)
            }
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
    let lands = at_cursor;
    let review = crate::config::load().writer_review;
    let target_window = session.captured_window();
    let mode = crate::config::load().insert_mode;
    let same_front = target_window
        .is_some_and(|window| crate::insert::foreground().is_ok_and(|(front, _)| front == window));
    let can_stream = lands && !review && mode == "type" && same_front;
    let cursor = RefCell::new(CursorStream::new(target_window, can_stream));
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
        AgentEvent::Token(token) => {
            cursor.borrow_mut().push(token);
            (serde_json::json!({ "token": token }).to_string(), false)
        }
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
            }
            if action == "write" {
                let mut live = cursor.borrow_mut();
                live.finish();
                let enabled = live.enabled;
                let typed = live.typed.clone();
                let stopped = live.stopped;
                let note = live.note.clone();
                let window = live.window;
                drop(live);
                if enabled && !typed.is_empty() && stopped {
                    crate::insert::record_stream(window, &typed);
                    answer["streamed"] = serde_json::json!(true);
                    answer["draft"] = serde_json::json!(true);
                    answer["insert_note"] = serde_json::json!(note);
                } else if enabled && !typed.is_empty() {
                    crate::insert::record_stream(window, full.trim());
                    answer["streamed"] = serde_json::json!(true);
                    if typed.trim_end() == full.trim_end() {
                        answer["inserted"] = serde_json::json!(true);
                    } else {
                        answer["draft"] = serde_json::json!(true);
                        answer["insert_note"] =
                            serde_json::json!("The typed draft and the final text differ.");
                    }
                } else if enabled && stopped {
                    answer["draft"] = serde_json::json!(true);
                    answer["insert_note"] = serde_json::json!(note);
                } else {
                    let same_window = target_window.is_some()
                        && crate::insert::foreground()
                            .is_ok_and(|(window, _)| Some(window) == target_window);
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
