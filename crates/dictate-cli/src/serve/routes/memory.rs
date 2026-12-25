// SPDX-License-Identifier: AGPL-3.0-only
use super::super::auth::authorised;
use super::super::http::{error_json, respond_json, Stream};
use super::super::Flow;

pub(crate) fn route(
    method: &str,
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
) -> Option<Result<Flow, String>> {
    if !matches!((method, path), ("POST", "/memory/clear")) {
        return None;
    }
    if !authorised(headers, token) {
        return Some(
            respond_json(stream, "401 Unauthorized", &error_json("wrong token"))
                .map(|()| Flow::Serve),
        );
    }
    Some(match crate::memory::forget_all() {
        Ok(()) => respond_json(
            stream,
            "200 OK",
            &serde_json::json!({ "ok": true, "cleared": true, "text": "Memory cleared." })
                .to_string(),
        )
        .map(|()| Flow::Serve),
        Err(message) => respond_json(stream, "500 Internal Server Error", &error_json(&message))
            .map(|()| Flow::Serve),
    })
}
