// SPDX-License-Identifier: AGPL-3.0-only
use super::super::auth::authorised;
use super::super::http::{error_json, respond_json, Stream};
use super::super::{parameter, respond_named, text_field, Flow};

pub(crate) fn route(
    method: &str,
    path: &str,
    query: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
    body: &[u8],
) -> Option<Result<Flow, String>> {
    let known = matches!(
        (method, path),
        ("GET", "/history" | "/history/export" | "/notes")
            | (
                "POST",
                "/history/clear"
                    | "/history/favourite"
                    | "/history/edit"
                    | "/history/delete"
                    | "/history/restyle"
                    | "/notes"
                    | "/notes/edit"
                    | "/notes/delete"
                    | "/notes/clear"
            )
    );
    if !known {
        return None;
    }
    if method == "POST" && !authorised(headers, token) {
        return Some(
            respond_json(stream, "401 Unauthorized", &error_json("wrong token"))
                .map(|()| Flow::Serve),
        );
    }
    Some(match (method, path) {
        ("GET", "/history") => {
            let limit = parameter(query, "limit")
                .parse::<usize>()
                .unwrap_or(50)
                .clamp(1, 500);
            let items: serde_json::Value =
                serde_json::from_str(&crate::history::as_json(limit)).unwrap_or_default();
            respond_json(stream, "200 OK", &items.to_string()).map(|()| Flow::Serve)
        }
        ("GET", "/notes") => {
            respond_json(stream, "200 OK", &crate::notes::as_json()).map(|()| Flow::Serve)
        }
        ("POST", "/notes") => notes_add(stream, body),
        ("POST", "/notes/edit") => notes_edit(stream, body),
        ("POST", "/notes/delete") => notes_delete(stream, body),
        ("POST", "/notes/clear") => match crate::notes::clear() {
            Ok(()) => respond_json(stream, "200 OK", "{\"cleared\":true}").map(|()| Flow::Serve),
            Err(message) => error(stream, "500 Internal Server Error", &message),
        },
        ("GET", "/history/export") => {
            let days = crate::config::load().history_days;
            let plain = parameter(query, "plain") == "1";
            let exported = if plain {
                crate::history::export(days)
            } else {
                crate::history::export_sealed(days)
            };
            match exported {
                Ok(text) => {
                    let name = if plain {
                        "dictate-dictations.md"
                    } else {
                        "dictate-dictations.sealed.txt"
                    };
                    respond_named(stream, name, text.as_bytes()).map(|()| Flow::Serve)
                }
                Err(message) => error(stream, "500 Internal Server Error", &message),
            }
        }
        ("POST", "/history/clear") => match crate::history::clear() {
            Ok(()) => respond_json(stream, "200 OK", "{\"cleared\":true}").map(|()| Flow::Serve),
            Err(message) => error(stream, "500 Internal Server Error", &message),
        },
        _ => history_action(stream, path, body),
    })
}

fn error(stream: &mut dyn Stream, status: &str, message: &str) -> Result<Flow, String> {
    respond_json(stream, status, &error_json(message)).map(|()| Flow::Serve)
}

fn json_body(body: &[u8]) -> Result<serde_json::Value, String> {
    serde_json::from_slice(body).map_err(|error| error.to_string())
}

fn notes_add(stream: &mut dyn Stream, body: &[u8]) -> Result<Flow, String> {
    let request = match json_body(body) {
        Ok(value) => value,
        Err(message) => return error(stream, "400 Bad Request", &message),
    };
    match crate::notes::add(&text_field(&request, "text")) {
        Ok(note) => respond_json(
            stream,
            "200 OK",
            &serde_json::json!({
                "note": { "id": note.id, "text": note.text, "at": note.at },
                "notes": serde_json::from_str::<serde_json::Value>(&crate::notes::as_json()).unwrap_or_default(),
            })
            .to_string(),
        )
        .map(|()| Flow::Serve),
        Err(message) => error(stream, "400 Bad Request", &message),
    }
}

fn notes_edit(stream: &mut dyn Stream, body: &[u8]) -> Result<Flow, String> {
    let request = match json_body(body) {
        Ok(value) => value,
        Err(message) => return error(stream, "400 Bad Request", &message),
    };
    match crate::notes::update(&text_field(&request, "id"), &text_field(&request, "text")) {
        Ok(note) => respond_json(
            stream,
            "200 OK",
            &serde_json::json!({
                "note": { "id": note.id, "text": note.text, "at": note.at },
                "notes": serde_json::from_str::<serde_json::Value>(&crate::notes::as_json()).unwrap_or_default(),
            })
            .to_string(),
        )
        .map(|()| Flow::Serve),
        Err(message) => error(stream, "400 Bad Request", &message),
    }
}

fn notes_delete(stream: &mut dyn Stream, body: &[u8]) -> Result<Flow, String> {
    let request = match json_body(body) {
        Ok(value) => value,
        Err(message) => return error(stream, "400 Bad Request", &message),
    };
    match crate::notes::remove(&text_field(&request, "id")) {
        Ok(()) => respond_json(stream, "200 OK", &crate::notes::as_json()).map(|()| Flow::Serve),
        Err(message) => error(stream, "404 Not Found", &message),
    }
}

fn history_action(stream: &mut dyn Stream, path: &str, body: &[u8]) -> Result<Flow, String> {
    let request = match json_body(body) {
        Ok(value) => value,
        Err(message) => return error(stream, "400 Bad Request", &message),
    };
    let id = text_field(&request, "id");
    if id.is_empty() {
        return error(stream, "400 Bad Request", "a dictation is named by its id");
    }
    match path {
        "/history/favourite" => {
            let value = request
                .get("value")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            match crate::history::favourite(&id, value) {
                Ok(entry) => respond_json(
                    stream,
                    "200 OK",
                    &serde_json::json!({ "item": serde_json::from_str::<serde_json::Value>(&crate::history::entry_json(&entry)).unwrap_or_default() }).to_string(),
                )
                .map(|()| Flow::Serve),
                Err(message) => error(stream, "404 Not Found", &message),
            }
        }
        "/history/edit" => {
            let text = text_field(&request, "text");
            match crate::history::edit_with_suggestions(&id, &text) {
                Ok((entry, suggestions)) => {
                    let suggestions: Vec<serde_json::Value> = suggestions
                        .into_iter()
                        .map(|(heard, written)| serde_json::json!({ "heard": heard, "written": written }))
                        .collect();
                    respond_json(
                        stream,
                        "200 OK",
                        &serde_json::json!({
                            "item": serde_json::from_str::<serde_json::Value>(&crate::history::entry_json(&entry)).unwrap_or_default(),
                            "suggestions": suggestions,
                        })
                        .to_string(),
                    )
                    .map(|()| Flow::Serve)
                }
                Err(message) => error(stream, "400 Bad Request", &message),
            }
        }
        "/history/delete" => match crate::history::remove(&id) {
            Ok(()) => respond_json(stream, "200 OK", "{\"deleted\":true}").map(|()| Flow::Serve),
            Err(message) => error(stream, "404 Not Found", &message),
        },
        _ => {
            let style = text_field(&request, "style").to_ascii_lowercase();
            if !crate::style::is_known(&style) {
                return error(
                    stream,
                    "400 Bad Request",
                    "style needs formal, casual or excited",
                );
            }
            match crate::history::restyle(&id, &style) {
                Ok(entry) => respond_json(
                    stream,
                    "200 OK",
                    &serde_json::json!({ "item": serde_json::from_str::<serde_json::Value>(&crate::history::entry_json(&entry)).unwrap_or_default() }).to_string(),
                )
                .map(|()| Flow::Serve),
                Err(message) => error(stream, "404 Not Found", &message),
            }
        }
    }
}
