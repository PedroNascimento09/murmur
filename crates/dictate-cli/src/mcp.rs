// SPDX-License-Identifier: AGPL-3.0-only
use std::io::{BufRead, Write};

fn tools() -> serde_json::Value {
    serde_json::json!([
        {
            "name": "murmur_observe",
            "description": "Shows the current Murmur task: goal, status and steps. Starts nothing.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "murmur_pause",
            "description": "Pauses the running Murmur task.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "murmur_resume",
            "description": "Resumes a paused Murmur task.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "murmur_stop",
            "description": "Stops the running Murmur task.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "murmur_reflex",
            "description": "Checks whether spoken text is an instant Murmur command, without acting. Returns the command name or none.",
            "inputSchema": {
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"]
            }
        },
        {
            "name": "murmur_run_task",
            "description": "Sends a request to Murmur and waits for the result. Murmur may ask the person to confirm a risky step.",
            "inputSchema": {
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"]
            }
        },
        {
            "name": "murmur_tasks",
            "description": "Lists Murmur task history: goal, status and time. Starts nothing.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "murmur_doctor",
            "description": "Runs the Murmur health check and returns each check with ok or fix in plain words. Changes nothing.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "murmur_egress",
            "description": "Lists what leaves this computer right now and where it goes. Changes nothing.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "murmur_confirm",
            "description": "Answers a pending Murmur confirmation. agree true runs the waiting step, agree false declines it. The person should say yes.",
            "inputSchema": {
                "type": "object",
                "properties": { "agree": { "type": "boolean" } },
                "required": ["agree"]
            }
        },
        {
            "name": "murmur_act",
            "description": "Runs one short desktop action through Murmur. Murmur may ask the person to confirm a risky step.",
            "inputSchema": {
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"]
            }
        },
        {
            "name": "murmur_point",
            "description": "Asks Murmur to point at a control on screen without acting. The person stays in charge of the click.",
            "inputSchema": {
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"]
            }
        },
        {
            "name": "murmur_set_mode",
            "description": "Sets Murmur's agent mode: drive (acts), background (acts quietly), guide (plans only) or dry_run (plans and answers, nothing runs).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mode": {
                        "type": "string",
                        "enum": ["drive", "background", "guide", "dry_run"]
                    }
                },
                "required": ["mode"]
            }
        }
    ])
}

fn address() -> Result<(u16, String), String> {
    let text = std::fs::read_to_string(crate::serve::address_path())
        .map_err(|_| "Murmur is not running. Open Murmur and try again.".to_string())?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|_| "Murmur's address file is unreadable. Restart Murmur.".to_string())?;
    let port = value
        .get("port")
        .and_then(serde_json::Value::as_u64)
        .and_then(|port| u16::try_from(port).ok())
        .ok_or_else(|| "Murmur's address file has no port. Restart Murmur.".to_string())?;
    let token = value
        .get("token")
        .and_then(serde_json::Value::as_str)
        .filter(|token| !token.is_empty())
        .ok_or_else(|| "Murmur's address file has no token. Restart Murmur.".to_string())?
        .to_string();
    Ok((port, token))
}

fn http(
    method: &str,
    path: &str,
    body: Option<&serde_json::Value>,
) -> Result<serde_json::Value, String> {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;
    let (port, token) = address()?;
    let mut stream = TcpStream::connect(("127.0.0.1", port)).map_err(|_| {
        "Murmur is not answering on this computer. Open Murmur and try again.".to_string()
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let payload = body.map(serde_json::Value::to_string).unwrap_or_default();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|error| format!("Murmur did not take the request: {error}"))?;
    let mut answer = String::new();
    stream
        .read_to_string(&mut answer)
        .map_err(|error| format!("Murmur did not answer: {error}"))?;
    let (head, body) = answer
        .split_once("\r\n\r\n")
        .ok_or_else(|| "Murmur sent an unreadable answer.".to_string())?;
    let mut parsed: serde_json::Value =
        serde_json::from_str(body.trim()).unwrap_or(serde_json::Value::Null);
    if parsed.is_null() {
        for line in body.lines() {
            if let Some(data) = line.strip_prefix("data: ") {
                if let Ok(value) = serde_json::from_str::<serde_json::Value>(data) {
                    parsed = value;
                }
            }
        }
    }
    if let Some(error) = parsed.get("error").and_then(serde_json::Value::as_str) {
        return Err(error.to_string());
    }
    if !head.starts_with("HTTP/1.1 200") {
        return Err("Murmur refused the request.".to_string());
    }
    Ok(parsed)
}

fn observe() -> Result<serde_json::Value, String> {
    let state = http("GET", "/agent/state", None)?;
    let steps = state["steps"].as_array();
    let total = steps.map(Vec::len).unwrap_or(0);
    let done = steps
        .map(|list| {
            list.iter()
                .filter(|step| step["status"].as_str() == Some("done"))
                .count()
        })
        .unwrap_or(0);
    Ok(serde_json::json!({
        "goal": state["goal"].as_str().unwrap_or(""),
        "status": state["status"].as_str().unwrap_or("idle"),
        "phase": state["phase"].as_str().unwrap_or(""),
        "steps": total,
        "position": done,
        "busy": state["busy"].as_bool().unwrap_or(false),
        "paused": state["paused"].as_bool().unwrap_or(false),
        "mode": state["mode"].as_str().unwrap_or(""),
    }))
}

fn run_write(text: &str) -> String {
    match http("POST", "/write", Some(&serde_json::json!({ "text": text }))) {
        Ok(answer) => {
            if let Some(error) = answer.get("error").and_then(|value| value.as_str()) {
                format!("Error: {error}")
            } else if let Some(confirm) = answer.get("confirm").and_then(|value| value.as_str()) {
                format!("Waiting for the person to confirm: {confirm}")
            } else {
                answer
                    .get("text")
                    .and_then(|value| value.as_str())
                    .unwrap_or("Done.")
                    .to_string()
            }
        }
        Err(error) => error,
    }
}

fn call_tool(name: &str, args: &serde_json::Value) -> String {
    match name {
        "murmur_observe" => match observe() {
            Ok(state) => state.to_string(),
            Err(error) => error,
        },
        "murmur_pause" => match http("POST", "/agent/pause", None) {
            Ok(_) => "Paused.".to_string(),
            Err(error) => error,
        },
        "murmur_resume" => match http("POST", "/agent/resume", None) {
            Ok(_) => "Resumed.".to_string(),
            Err(error) => error,
        },
        "murmur_stop" => match http("POST", "/agent/stop", None) {
            Ok(_) => "Stopped.".to_string(),
            Err(error) => error,
        },
        "murmur_reflex" => {
            let text = args
                .get("text")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            match crate::reflex::classify(text) {
                Some(crate::reflex::Reflex::Pause) => "pause".to_string(),
                Some(crate::reflex::Reflex::Stop) => "stop".to_string(),
                Some(crate::reflex::Reflex::Resume) => "resume".to_string(),
                Some(crate::reflex::Reflex::Clear) => "clear_annotations".to_string(),
                Some(crate::reflex::Reflex::ResetMemory) => "reset_memory".to_string(),
                Some(crate::reflex::Reflex::UndoTask) => "undo_task".to_string(),
                Some(crate::reflex::Reflex::Key(key)) => format!("key:{}", key.name()),
                Some(crate::reflex::Reflex::Click { right, count }) => match (right, count) {
                    (true, _) => "click:right".to_string(),
                    (false, 2) => "click:double".to_string(),
                    _ => "click".to_string(),
                },
                Some(crate::reflex::Reflex::Type(_)) => "type".to_string(),
                None => "none".to_string(),
            }
        }
        "murmur_run_task" => {
            let text = args
                .get("text")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .trim();
            if text.is_empty() {
                return "murmur_run_task needs text.".to_string();
            }
            run_write(text)
        }
        "murmur_act" => {
            let text = args
                .get("text")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .trim();
            if text.is_empty() {
                return "murmur_act needs text.".to_string();
            }
            run_write(text)
        }
        "murmur_point" => {
            let text = args
                .get("text")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .trim();
            if text.is_empty() {
                return "murmur_point needs text.".to_string();
            }
            run_write(&format!("point at {text} without acting"))
        }
        "murmur_tasks" => match http("GET", "/agent/history", None) {
            Ok(answer) => match answer.get("tasks") {
                Some(tasks) if tasks.is_array() => tasks.to_string(),
                _ => "No task history.".to_string(),
            },
            Err(error) => error,
        },
        "murmur_doctor" => match http("GET", "/doctor", None) {
            Ok(report) => report.to_string(),
            Err(error) => error,
        },
        "murmur_egress" => match http("GET", "/egress", None) {
            Ok(report) => report.to_string(),
            Err(error) => error,
        },
        "murmur_confirm" => {
            let Some(agree) = args.get("agree").and_then(serde_json::Value::as_bool) else {
                return "murmur_confirm needs agree true or false.".to_string();
            };
            let path = if agree {
                "/write/confirm"
            } else {
                "/write/decline"
            };
            match http("POST", path, Some(&serde_json::json!({}))) {
                Ok(answer) => answer
                    .get("text")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(if agree { "Confirmed." } else { "Declined." })
                    .to_string(),
                Err(error) => error,
            }
        }
        "murmur_set_mode" => {
            let mode = args
                .get("mode")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            if !["drive", "background", "guide", "dry_run"].contains(&mode) {
                return "murmur_set_mode needs mode drive, background, guide or dry_run."
                    .to_string();
            }
            match http(
                "POST",
                "/settings",
                Some(&serde_json::json!({ "agent_mode": mode })),
            ) {
                Ok(_) => format!("Mode set to {mode}."),
                Err(error) => error,
            }
        }
        other => format!("unknown tool: {other}"),
    }
}

fn reply(id: &serde_json::Value, result: serde_json::Value) -> serde_json::Value {
    serde_json::json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn handle(request: &serde_json::Value) -> Option<serde_json::Value> {
    let id = request.get("id")?;
    let method = request.get("method").and_then(|value| value.as_str())?;
    let result = match method {
        "initialize" => serde_json::json!({
            "protocolVersion": "2024-11-05",
            "serverInfo": { "name": "murmur", "version": crate::VERSION },
            "capabilities": { "tools": {} },
        }),
        "tools/list" => serde_json::json!({ "tools": tools() }),
        "tools/call" => {
            let params = request
                .get("params")
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            let name = params
                .get("name")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            let text = call_tool(name, &args);
            serde_json::json!({
                "content": [{ "type": "text", "text": text }],
                "isError": name.starts_with("murmur_") && text.starts_with("unknown tool"),
            })
        }
        "ping" => serde_json::json!({}),
        "notifications/initialized" => return None,
        other => {
            return Some(serde_json::json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("method not found: {other}") },
            }));
        }
    };
    Some(reply(id, result))
}

pub(crate) fn command() -> Result<(), String> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let line = line.map_err(|error| error.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let request: serde_json::Value = serde_json::from_str(&line)
            .map_err(|error| format!("the MCP request is not valid JSON: {error}"))?;
        if let Some(answer) = handle(&request) {
            writeln!(out, "{answer}").map_err(|error| error.to_string())?;
            out.flush().map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::handle;
    use serde_json::json;

    #[test]
    fn initialize_and_tools_list_answer_jsonrpc() {
        let init = handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" }))
            .expect("initialize answers");
        assert_eq!(init["id"], 1);
        assert_eq!(init["result"]["serverInfo"]["name"], "murmur");

        let list = handle(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }))
            .expect("tools list answers");
        let names: Vec<_> = list["result"]["tools"]
            .as_array()
            .expect("tools array")
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        assert!(names.contains(&"murmur_observe"));
        assert!(names.contains(&"murmur_stop"));
        assert!(names.contains(&"murmur_run_task"));
        assert!(names.contains(&"murmur_tasks"));
        assert!(names.contains(&"murmur_set_mode"));
        assert_eq!(names.len(), 13);
        assert!(names.contains(&"murmur_act"));
        assert!(names.contains(&"murmur_point"));
        assert!(names.contains(&"murmur_doctor"));
        assert!(names.contains(&"murmur_egress"));
        assert!(names.contains(&"murmur_confirm"));
    }

    #[test]
    fn run_task_and_set_mode_check_their_arguments_before_calling_murmur() {
        let empty = handle(&json!({
            "jsonrpc": "2.0", "id": 6, "method": "tools/call",
            "params": { "name": "murmur_run_task", "arguments": { "text": "  " } }
        }))
        .expect("call answers");
        assert_eq!(
            empty["result"]["content"][0]["text"],
            "murmur_run_task needs text."
        );
        let mode = handle(&json!({
            "jsonrpc": "2.0", "id": 7, "method": "tools/call",
            "params": { "name": "murmur_set_mode", "arguments": { "mode": "turbo" } }
        }))
        .expect("call answers");
        assert_eq!(
            mode["result"]["content"][0]["text"],
            "murmur_set_mode needs mode drive, background, guide or dry_run."
        );
    }

    #[test]
    fn confirm_tool_checks_its_argument_before_calling_murmur() {
        let missing = handle(&json!({
            "jsonrpc": "2.0", "id": 8, "method": "tools/call",
            "params": { "name": "murmur_confirm", "arguments": {} }
        }))
        .expect("call answers");
        assert_eq!(
            missing["result"]["content"][0]["text"],
            "murmur_confirm needs agree true or false."
        );
    }

    #[test]
    fn reflex_tool_classifies_without_acting() {
        let answer = handle(&json!({
            "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": { "name": "murmur_reflex", "arguments": { "text": "next tab" } }
        }))
        .expect("call answers");
        assert_eq!(answer["result"]["content"][0]["text"], "key:next tab");

        let none = handle(&json!({
            "jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": { "name": "murmur_reflex", "arguments": { "text": "write a poem" } }
        }))
        .expect("call answers");
        assert_eq!(none["result"]["content"][0]["text"], "none");
    }

    #[test]
    fn notifications_stay_silent_and_unknown_methods_fail() {
        assert!(
            handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none()
        );
        let unknown = handle(&json!({ "jsonrpc": "2.0", "id": 5, "method": "nope" }))
            .expect("unknown method answers with an error");
        assert_eq!(unknown["error"]["code"], -32601);
    }
}
