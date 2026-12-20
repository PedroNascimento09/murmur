// SPDX-License-Identifier: AGPL-3.0-only
use super::super::auth::authorised;
use super::super::http::{error_json, respond_json, Stream};
use super::super::Flow;

pub(crate) const LIMIT: usize = 200;

pub(crate) fn route(
    method: &str,
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
) -> Option<Result<Flow, String>> {
    if path != "/logs" {
        return None;
    }
    Some(handle(method, stream, headers, token))
}

fn handle(
    method: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
) -> Result<Flow, String> {
    if !authorised(headers, token) {
        return respond_json(stream, "401 Unauthorized", &error_json("wrong token"))
            .map(|()| Flow::Serve);
    }
    if method != "GET" {
        return respond_json(stream, "405 Method Not Allowed", &error_json("read only"))
            .map(|()| Flow::Serve);
    }
    let entries = dictate_core::sessions::Log::default_log().recent(LIMIT);
    let body = serde_json::json!({
        "limit": LIMIT,
        "entries": entries,
    })
    .to_string();
    respond_json(stream, "200 OK", &body).map(|()| Flow::Serve)
}
