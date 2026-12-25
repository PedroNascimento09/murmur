// SPDX-License-Identifier: AGPL-3.0-only
use super::super::auth::authorised;
use super::super::http::{respond_json, Stream};
use super::super::session::Session;
use super::super::Flow;
use crate::reflex::{classify, Reflex};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const LATENCY_WINDOW: usize = 500;
static LATENCIES: Mutex<Vec<u64>> = Mutex::new(Vec::new());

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
        ("POST", "/reflex") | ("GET", "/reflex/stats") | ("POST", "/decide")
    ) {
        return None;
    }
    Some(handle(path, stream, headers, token, body, session))
}

fn json(stream: &mut dyn Stream, status: &str, value: &serde_json::Value) -> Result<Flow, String> {
    respond_json(stream, status, &value.to_string()).map(|()| Flow::Serve)
}

const TASK_RUNNING: &str = "Murmur is working on a task. Pause or stop it first.";

fn task_running() -> bool {
    crate::task::current().is_some_and(|state| state.status == crate::task::Status::Running)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn percentile(sorted: &[u64], percent: usize) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let rank = (percent * sorted.len()).div_ceil(100);
    sorted[rank.saturating_sub(1).min(sorted.len() - 1)]
}

fn record(latency: u64) -> (u64, u64, usize) {
    let mut kept = LATENCIES.lock().unwrap_or_else(|error| error.into_inner());
    kept.push(latency);
    if kept.len() > LATENCY_WINDOW {
        let extra = kept.len() - LATENCY_WINDOW;
        kept.drain(..extra);
    }
    let mut sorted = kept.clone();
    sorted.sort_unstable();
    (
        percentile(&sorted, 50),
        percentile(&sorted, 95),
        sorted.len(),
    )
}

fn stats_json() -> serde_json::Value {
    let kept = LATENCIES.lock().unwrap_or_else(|error| error.into_inner());
    let mut sorted = kept.clone();
    sorted.sort_unstable();
    serde_json::json!({
        "samples": sorted.len(),
        "p50_ms": percentile(&sorted, 50),
        "p95_ms": percentile(&sorted, 95),
        "last_ms": kept.last().copied().unwrap_or(0),
    })
}

fn detected_at(asked: &serde_json::Value) -> Option<u64> {
    let value = asked.get("detected_ms").and_then(|value| {
        value
            .as_u64()
            .or_else(|| value.as_f64().map(|number| number as u64))
    })?;
    let now = now_ms();
    if value > 1_000_000_000_000
        && value <= now.saturating_add(500)
        && now.saturating_sub(value) <= 60_000
    {
        Some(value)
    } else {
        None
    }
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
        return json(
            stream,
            "401 Unauthorized",
            &serde_json::json!({ "error": "wrong token" }),
        );
    }
    if path == "/reflex/stats" {
        return json(stream, "200 OK", &stats_json());
    }
    if path == "/decide" {
        let asked: serde_json::Value =
            serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
        let text = asked
            .get("text")
            .and_then(|value| value.as_str())
            .map(str::trim)
            .unwrap_or("");
        if text.is_empty() {
            return json(
                stream,
                "400 Bad Request",
                &serde_json::json!({ "error": "a decision needs some text" }),
            );
        }
        let kind = crate::early_intent::classify_speech(text);
        return json(
            stream,
            "200 OK",
            &serde_json::json!({
                "kind": kind.name(),
                "in_call_blocked": crate::early_intent::call_blocked(),
            }),
        );
    }
    let asked: serde_json::Value = serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
    let text = asked
        .get("text")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .unwrap_or("");
    if text.is_empty() {
        return json(
            stream,
            "400 Bad Request",
            &serde_json::json!({ "error": "a reflex command needs some text" }),
        );
    }
    let commit = asked
        .get("commit")
        .and_then(|value| value.as_bool())
        .unwrap_or(true);
    let classified = classify(text);
    if classified.is_none() && !commit {
        return json(
            stream,
            "200 OK",
            &serde_json::json!({ "ok": true, "action": "none" }),
        );
    }
    if crate::early_intent::call_blocked()
        && !matches!(
            classified,
            None | Some(
                Reflex::Pause
                    | Reflex::Stop
                    | Reflex::Clear
                    | Reflex::ResetMemory
                    | Reflex::UndoTask
            )
        )
    {
        return json(
            stream,
            "409 Conflict",
            &serde_json::json!({
                "ok": false,
                "action": "blocked",
                "error": "A call app is in front, so Murmur refuses voice orders until the call ends. Say stop or pause at any time."
            }),
        );
    }
    let detected = detected_at(&asked);
    let started = Instant::now();
    let (status, action, mut answer) = match classified {
        Some(Reflex::Pause) => (
            "200 OK",
            "pause",
            serde_json::json!({ "ok": true, "state": super::write::pause() }),
        ),
        Some(Reflex::Stop) => (
            "200 OK",
            "stop",
            serde_json::json!({ "ok": true, "state": super::write::stop() }),
        ),
        Some(Reflex::Resume) => {
            let current = crate::task::current();
            let was_paused = current
                .as_ref()
                .is_some_and(|state| state.status == crate::task::Status::Paused);
            let active = current.as_ref().is_some_and(|state| state.is_active());
            let resumed = active && super::write::resume().unwrap_or(false);
            if resumed {
                (
                    "200 OK",
                    "resume",
                    serde_json::json!({
                        "ok": true,
                        "resumed": true,
                        "continue": was_paused,
                        "state": super::write::agent_state(),
                    }),
                )
            } else {
                (
                    "409 Conflict",
                    "resume",
                    serde_json::json!({
                        "ok": false,
                        "error": "there is no paused task to resume",
                        "state": super::write::agent_state(),
                    }),
                )
            }
        }
        Some(Reflex::Clear) => {
            super::write::clear_annotations();
            (
                "200 OK",
                "clear_annotations",
                serde_json::json!({ "ok": true, "state": super::write::agent_state() }),
            )
        }
        Some(Reflex::ResetMemory) => {
            super::write::clear_annotations();
            match crate::memory::forget_all() {
                Ok(()) => (
                    "200 OK",
                    "reset_memory",
                    serde_json::json!({ "ok": true, "text": "Memory cleared." }),
                ),
                Err(error) => (
                    "500 Internal Server Error",
                    "reset_memory",
                    serde_json::json!({ "ok": false, "error": error }),
                ),
            }
        }
        Some(Reflex::UndoTask) => match crate::coordinator::undo_task() {
            Ok(done) => {
                crate::activity::record("undo_task", "", &done, true);
                (
                    "200 OK",
                    "undo_task",
                    serde_json::json!({ "ok": true, "text": done }),
                )
            }
            Err(error) => (
                "409 Conflict",
                "undo_task",
                serde_json::json!({ "ok": false, "error": error }),
            ),
        },
        Some(Reflex::Key(key)) => {
            let window = dictate_core::focus::foreground().or_else(|| session.captured_window());
            match window {
                Some(window) => match crate::coordinator::reflex_key(window, key) {
                    Ok(done) => (
                        "200 OK",
                        "key",
                        serde_json::json!({
                            "ok": true,
                            "key": key.name(),
                            "text": done,
                        }),
                    ),
                    Err(error) => (
                        "409 Conflict",
                        "key",
                        serde_json::json!({
                            "ok": false,
                            "key": key.name(),
                            "error": error,
                        }),
                    ),
                },
                None => (
                    "409 Conflict",
                    "key",
                    serde_json::json!({
                        "ok": false,
                        "key": key.name(),
                        "error": "There is no window in front to send the key to.",
                    }),
                ),
            }
        }
        Some(Reflex::Click { right, count }) => {
            if !crate::screen::allowed() {
                (
                    "409 Conflict",
                    "click",
                    serde_json::json!({ "ok": false, "error": crate::screen::OFF }),
                )
            } else if task_running() {
                (
                    "409 Conflict",
                    "click",
                    serde_json::json!({ "ok": false, "error": TASK_RUNNING }),
                )
            } else {
                let window =
                    dictate_core::focus::foreground().or_else(|| session.captured_window());
                match window {
                    Some(window) => match crate::screen::cursor_position() {
                        Some((x, y)) => {
                            match crate::screen::click_now(window, x, y, right, count) {
                                Ok(done) => (
                                    "200 OK",
                                    "click",
                                    serde_json::json!({ "ok": true, "text": done }),
                                ),
                                Err(error) => (
                                    "409 Conflict",
                                    "click",
                                    serde_json::json!({ "ok": false, "error": error }),
                                ),
                            }
                        }
                        None => (
                            "409 Conflict",
                            "click",
                            serde_json::json!({
                                "ok": false,
                                "error": "Murmur could not read where the pointer is.",
                            }),
                        ),
                    },
                    None => (
                        "409 Conflict",
                        "click",
                        serde_json::json!({
                            "ok": false,
                            "error": "There is no window in front to click in.",
                        }),
                    ),
                }
            }
        }
        Some(Reflex::Type(text)) => {
            if !crate::screen::allowed() {
                (
                    "409 Conflict",
                    "type",
                    serde_json::json!({ "ok": false, "error": crate::screen::OFF }),
                )
            } else if task_running() {
                (
                    "409 Conflict",
                    "type",
                    serde_json::json!({ "ok": false, "error": TASK_RUNNING }),
                )
            } else {
                let window =
                    dictate_core::focus::foreground().or_else(|| session.captured_window());
                match window {
                    Some(window) => match crate::screen::ask_sensitive_type(window, &text) {
                        Ok(Some(_)) => {
                            crate::screen::forget();
                            (
                                "409 Conflict",
                                "type",
                                serde_json::json!({
                                    "ok": false,
                                    "error": "That field is for signing in, verification or payment. Murmur does not type there from an instant voice command.",
                                }),
                            )
                        }
                        Ok(None) => match crate::screen::type_text(window, &text) {
                            Ok(_) => {
                                crate::activity::record("type", "", "Typed the text.", true);
                                (
                                    "200 OK",
                                    "type",
                                    serde_json::json!({ "ok": true, "text": "Typed." }),
                                )
                            }
                            Err(error) => {
                                crate::activity::record(
                                    "type",
                                    "",
                                    "Could not type the text.",
                                    false,
                                );
                                (
                                    "409 Conflict",
                                    "type",
                                    serde_json::json!({ "ok": false, "error": error }),
                                )
                            }
                        },
                        Err(error) => (
                            "409 Conflict",
                            "type",
                            serde_json::json!({ "ok": false, "error": error }),
                        ),
                    },
                    None => (
                        "409 Conflict",
                        "type",
                        serde_json::json!({
                            "ok": false,
                            "error": "There is no window in front to type in.",
                        }),
                    ),
                }
            }
        }
        None => {
            let current = crate::task::current();
            let has_task = current.is_some();
            if let Some(task) = current.filter(|state| state.is_active()) {
                let was_paused = task.status == crate::task::Status::Paused;
                let outcome = crate::coordinator::add_rule(text);
                if outcome.has_task {
                    let resumed = super::write::resume().unwrap_or(false);
                    (
                        "200 OK",
                        "rule",
                        serde_json::json!({
                            "ok": true,
                            "added": outcome.added,
                            "resumed": resumed,
                            "continue": (was_paused || outcome.interrupted) && resumed,
                            "state": super::write::agent_state(),
                        }),
                    )
                } else {
                    (
                        "409 Conflict",
                        "rule",
                        serde_json::json!({ "ok": false, "error": "there is no task yet" }),
                    )
                }
            } else {
                let message = if has_task {
                    "there is no active task for that rule"
                } else {
                    "there is no task yet"
                };
                (
                    "409 Conflict",
                    "rule",
                    serde_json::json!({ "ok": false, "error": message }),
                )
            }
        }
    };
    let server_ms = started.elapsed().as_millis() as u64;
    crate::perf::record("reflex_ms", server_ms);
    let latency = match detected {
        Some(stamp) => now_ms().saturating_sub(stamp),
        None => server_ms,
    };
    let (p50, p95, samples) = record(latency);
    if action != "rule" {
        crate::coordinator::speech_command(action);
    }
    answer["action"] = serde_json::json!(action);
    answer["latency_ms"] = serde_json::json!(latency);
    answer["server_ms"] = serde_json::json!(server_ms);
    answer["p50_ms"] = serde_json::json!(p50);
    answer["p95_ms"] = serde_json::json!(p95);
    answer["samples"] = serde_json::json!(samples);
    println!("reflex {action} in {latency} ms (p50 {p50} ms, p95 {p95} ms, n={samples})");
    json(stream, status, &answer)
}

#[cfg(test)]
mod tests {
    use super::{detected_at, percentile};

    #[test]
    fn latency_percentiles_use_nearest_rank() {
        let values = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100];
        assert_eq!(percentile(&values, 50), 50);
        assert_eq!(percentile(&values, 95), 100);
        assert_eq!(percentile(&[], 95), 0);
    }

    #[test]
    fn detection_timestamps_accept_only_recent_local_times() {
        let now = super::now_ms();
        assert_eq!(detected_at(&serde_json::json!({})), None);
        assert_eq!(
            detected_at(&serde_json::json!({ "detected_ms": now - 50 })),
            Some(now - 50)
        );
        assert_eq!(
            detected_at(&serde_json::json!({ "detected_ms": now + 60_000 })),
            None
        );
        assert_eq!(
            detected_at(&serde_json::json!({ "detected_ms": 123 })),
            None
        );
    }
}
