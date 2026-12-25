// SPDX-License-Identifier: AGPL-3.0-only
use super::super::auth::authorised;
use super::super::http::{respond_json, Stream};
use super::super::Flow;
use std::time::Duration;

pub(crate) fn route(
    method: &str,
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
    body: &[u8],
) -> Option<Result<Flow, String>> {
    if !matches!(
        (method, path),
        ("GET", "/agent/state")
            | ("GET", "/agent/history")
            | ("GET", "/agent/cursor")
            | ("POST", "/agent/pause")
            | ("POST", "/agent/resume")
            | ("POST", "/agent/stop")
            | ("POST", "/agent/panic")
            | ("POST", "/agent/rules")
            | ("POST", "/agent/clicked")
    ) {
        return None;
    }
    Some(handle(path, stream, headers, token, body))
}

fn json(stream: &mut dyn Stream, status: &str, value: &serde_json::Value) -> Result<Flow, String> {
    respond_json(stream, status, &value.to_string()).map(|()| Flow::Serve)
}

fn handle(
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
    body: &[u8],
) -> Result<Flow, String> {
    if !authorised(headers, token) {
        return json(
            stream,
            "401 Unauthorized",
            &serde_json::json!({ "error": "wrong token" }),
        );
    }
    let asked: serde_json::Value = serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
    match path {
        "/agent/state" => json(stream, "200 OK", &super::write::agent_state()),
        "/agent/history" => json(
            stream,
            "200 OK",
            &serde_json::json!({ "tasks": crate::task::history() }),
        ),
        "/agent/cursor" => json(stream, "200 OK", &crate::pointer::snapshot()),
        "/agent/pause" => {
            crate::ui_sounds::play_if_enabled(crate::ui_sounds::Tone::Pause);
            json(stream, "200 OK", &super::write::pause())
        }
        "/agent/stop" => json(stream, "200 OK", &super::write::stop()),
        "/agent/panic" => json(stream, "200 OK", &super::write::panic_stop()),
        "/agent/resume" => {
            if !super::write::wait_idle(Duration::from_millis(1200)) {
                return json(
                    stream,
                    "409 Conflict",
                    &serde_json::json!({ "error": "the writer is still stopping" }),
                );
            }
            let Some(state) = crate::task::current() else {
                return json(
                    stream,
                    "409 Conflict",
                    &serde_json::json!({ "error": "there is no task to resume" }),
                );
            };
            if !state.is_active() {
                return json(
                    stream,
                    "409 Conflict",
                    &serde_json::json!({ "error": "there is no paused task to resume" }),
                );
            }
            let text = asked
                .get("rule")
                .or_else(|| asked.get("text"))
                .or_else(|| asked.get("request"))
                .and_then(|value| value.as_str())
                .unwrap_or("");
            if !text.trim().is_empty() {
                if let Some(rule) = crate::task::rule_from_request(text) {
                    let _ = crate::coordinator::add_rule(&rule);
                } else if !crate::task::wants_resume(text) {
                    let _ = crate::coordinator::add_rule(text);
                }
            }
            let resumed = super::write::resume().unwrap_or(false);
            let mut answer = super::write::agent_state();
            answer["resumed"] = serde_json::json!(resumed);
            json(stream, "200 OK", &answer)
        }
        "/agent/clicked" => {
            crate::coordinator::clicked();
            json(stream, "200 OK", &super::write::agent_state())
        }
        "/agent/rules" => {
            let text = asked
                .get("rule")
                .or_else(|| asked.get("text"))
                .and_then(|value| value.as_str())
                .map(str::trim)
                .unwrap_or("");
            if text.is_empty() {
                return json(
                    stream,
                    "400 Bad Request",
                    &serde_json::json!({ "error": "a rule needs some text" }),
                );
            }
            if crate::task::current().is_none() {
                return json(
                    stream,
                    "409 Conflict",
                    &serde_json::json!({ "error": "there is no task yet" }),
                );
            }
            let outcome = crate::coordinator::add_rule(text);
            if !outcome.has_task {
                return json(
                    stream,
                    "409 Conflict",
                    &serde_json::json!({ "error": "there is no task yet" }),
                );
            }
            let mut answer = super::write::agent_state();
            answer["added"] = serde_json::json!(outcome.added);
            json(stream, "200 OK", &answer)
        }
        _ => json(
            stream,
            "404 Not Found",
            &serde_json::json!({ "error": "not found" }),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::route;
    use std::io::{Read, Write};

    fn isolate(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("murmur-agent-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        crate::task::test_path(Some(dir.join("task.json")));
        dir
    }

    struct Capture {
        bytes: Vec<u8>,
    }

    impl Capture {
        fn new() -> Self {
            Self { bytes: Vec::new() }
        }

        fn split(&self) -> (String, serde_json::Value) {
            let text = String::from_utf8_lossy(&self.bytes).to_string();
            let (head, body) = text.split_once("\r\n\r\n").unwrap_or(("", text.as_str()));
            let status = head.lines().next().unwrap_or("").to_string();
            let parsed = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);
            (status, parsed)
        }
    }

    impl Read for Capture {
        fn read(&mut self, _buffer: &mut [u8]) -> std::io::Result<usize> {
            Ok(0)
        }
    }

    impl Write for Capture {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.bytes.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn call(
        method: &str,
        path: &str,
        token: &str,
        body: &str,
    ) -> Option<(String, serde_json::Value)> {
        let mut stream = Capture::new();
        let headers = vec![("x-dictate-token".to_string(), token.to_string())];
        let _ = route(
            method,
            path,
            &mut stream,
            &headers,
            "secret",
            body.as_bytes(),
        )?;
        Some(stream.split())
    }

    #[test]
    fn agent_routes_check_the_token_and_reject_unknown_paths() {
        let mut stream = Capture::new();
        assert!(route("GET", "/agent/other", &mut stream, &[], "secret", b"").is_none());
        let (status, body) = call("GET", "/agent/state", "wrong", "").expect("route");
        assert!(status.contains("401"));
        assert_eq!(body["error"], "wrong token");
    }

    #[test]
    fn state_pause_and_stop_are_reported() {
        let _guard = crate::task::TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let dir = isolate("state");
        crate::task::replace(crate::task::TaskState::new("test task"));
        let (status, body) = call("GET", "/agent/state", "secret", "").expect("state");
        assert!(status.contains("200"));
        assert!(body.get("busy").is_some());
        let (_, paused) = call("POST", "/agent/pause", "secret", "").expect("pause");
        assert_eq!(paused["paused"].as_bool(), Some(true));
        assert_eq!(paused["status"], "paused");
        let (_, stopped) = call("POST", "/agent/stop", "secret", "").expect("stop");
        assert_eq!(stopped["stopped"].as_bool(), Some(true));
        assert_eq!(stopped["status"], "stopped");
        let (status, panic) = call("POST", "/agent/panic", "secret", "").expect("panic");
        assert!(status.contains("200"));
        assert_eq!(panic["status"], "stopped");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn finished_tasks_show_up_in_the_history() {
        let _guard = crate::task::TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let dir = isolate("history");
        crate::task::replace(crate::task::TaskState::new("open notepad and type hello"));
        let (_, stopped) = call("POST", "/agent/stop", "secret", "").expect("stop");
        assert_eq!(stopped["status"], "stopped");
        let (status, body) = call("GET", "/agent/history", "secret", "").expect("history");
        assert!(status.contains("200"));
        let tasks = body["tasks"].as_array().expect("tasks");
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0]["goal"], "open notepad and type hello");
        assert_eq!(tasks[0]["status"], "stopped");
        assert!(tasks[0]["finished_at"].as_u64().is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rules_and_resume_update_the_task() {
        let _guard = crate::task::TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let dir = isolate("rules");
        crate::task::replace(crate::task::TaskState::new("set the background"));
        let (_, paused) = call("POST", "/agent/pause", "secret", "").expect("pause");
        assert_eq!(paused["status"], "paused");
        let (_, ruled) = call(
            "POST",
            "/agent/rules",
            "secret",
            r#"{"rule":"use grey instead of blue"}"#,
        )
        .expect("rules");
        assert_eq!(ruled["added"].as_bool(), Some(true));
        assert_eq!(
            ruled["session_rules"][0]["text"],
            "use grey instead of blue"
        );
        let (_, resumed) =
            call("POST", "/agent/resume", "secret", r#"{"text":"Continue."}"#).expect("resume");
        assert_eq!(resumed["resumed"].as_bool(), Some(true));
        assert_eq!(resumed["status"], "running");
        assert_eq!(resumed["session_rules"].as_array().map(Vec::len), Some(1));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
