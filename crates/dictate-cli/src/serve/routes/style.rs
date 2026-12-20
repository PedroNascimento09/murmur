// SPDX-License-Identifier: AGPL-3.0-only
use super::super::auth::authorised;
use super::super::http::{error_json, respond_json, Stream};
use super::super::{json_string, Flow};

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
        ("GET" | "POST", "/style") | ("GET" | "POST", "/snippets")
    ) {
        return None;
    }
    Some(handle(method, path, stream, headers, token, body))
}

fn handle(
    method: &str,
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
    body: &[u8],
) -> Result<Flow, String> {
    if method == "POST" && !authorised(headers, token) {
        return respond_json(stream, "401 Unauthorized", &error_json("wrong token"))
            .map(|()| Flow::Serve);
    }
    if path == "/snippets" {
        let mut config = crate::config::load();
        if method == "POST" {
            let request: serde_json::Value = match serde_json::from_slice(body) {
                Ok(request) => request,
                Err(error) => {
                    return respond_json(stream, "400 Bad Request", &error_json(&error.to_string()))
                        .map(|()| Flow::Serve)
                }
            };
            let saved = request.get("snippets").cloned().unwrap_or(request);
            let map =
                match serde_json::from_value::<std::collections::BTreeMap<String, String>>(saved) {
                    Ok(map) => map,
                    Err(error) => {
                        return respond_json(
                            stream,
                            "400 Bad Request",
                            &error_json(&error.to_string()),
                        )
                        .map(|()| Flow::Serve)
                    }
                };
            if map.len() > 200 {
                return respond_json(
                    stream,
                    "400 Bad Request",
                    &error_json(
                        "this computer keeps 200 saved phrases. Delete one to add another.",
                    ),
                )
                .map(|()| Flow::Serve);
            }
            let mut cleaned = std::collections::BTreeMap::new();
            for (cue, value) in map {
                let cue = crate::snippets::normalise(&cue);
                let value = value.trim().to_string();
                if cue.is_empty() || value.is_empty() {
                    continue;
                }
                if cue.chars().count() > 60 {
                    return respond_json(
                        stream,
                        "400 Bad Request",
                        &error_json("a saved phrase name is at most 60 characters"),
                    )
                    .map(|()| Flow::Serve);
                }
                if value.chars().count() > 2000 {
                    return respond_json(
                        stream,
                        "400 Bad Request",
                        &error_json("the text it types needs between 1 and 2000 characters"),
                    )
                    .map(|()| Flow::Serve);
                }
                cleaned.insert(cue, value);
            }
            config.snippets = cleaned;
            if let Err(error) = crate::config::save(&config) {
                return respond_json(stream, "500 Internal Server Error", &error_json(&error))
                    .map(|()| Flow::Serve);
            }
        }
        let body = serde_json::json!({ "snippets": config.snippets }).to_string();
        return respond_json(stream, "200 OK", &body).map(|()| Flow::Serve);
    }

    if method == "GET" {
        let style = crate::config::load().style;
        let body = format!("{{\"style\":\"{}\"}}", json_string(&style));
        return respond_json(stream, "200 OK", &body).map(|()| Flow::Serve);
    }
    let request: serde_json::Value = match serde_json::from_slice(body) {
        Ok(request) => request,
        Err(error) => {
            return respond_json(stream, "400 Bad Request", &error_json(&error.to_string()))
                .map(|()| Flow::Serve)
        }
    };
    let style = request
        .get("style")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !style.is_empty() && !crate::style::is_known(&style) {
        return respond_json(
            stream,
            "400 Bad Request",
            "{\"error\":\"style needs formal, casual or excited\"}",
        )
        .map(|()| Flow::Serve);
    }
    let mut config = crate::config::load();
    config.style = style;
    if let Err(error) = crate::config::save(&config) {
        return respond_json(stream, "500 Internal Server Error", &error_json(&error))
            .map(|()| Flow::Serve);
    }
    let body = format!("{{\"style\":\"{}\"}}", json_string(&config.style));
    respond_json(stream, "200 OK", &body).map(|()| Flow::Serve)
}
