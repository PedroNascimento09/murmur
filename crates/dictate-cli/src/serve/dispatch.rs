// SPDX-License-Identifier: AGPL-3.0-only
use super::http::{host_is_local, origin_allowed};
use super::*;
use std::time::Instant;

fn public_route(method: &str, path: &str) -> bool {
    method == "GET"
        && matches!(
            path,
            "/" | "/index.html"
                | "/app.css"
                | "/app.js"
                | "/boot.js"
                | "/window.js"
                | "/assets/dictate-wordmark.png"
                | "/assets/logo.png"
                | "/assets/murmur-hero.jpg"
                | "/overlay"
                | "/overlay.js"
                | "/island"
                | "/companion"
                | "/health"
        )
        || routes::pages::DOT_IMAGES
            .iter()
            .any(|(route, _)| *route == path)
}

pub(super) fn handle(
    stream: &mut dyn Stream,
    token: &str,
    port: u16,
    session: &Session,
    started: Instant,
) -> Result<Flow, String> {
    let (head, body) = read_http(stream)?;
    let mut lines = head.lines();
    let request = lines.next().unwrap_or_default();
    let mut parts = request.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or_default();
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
        .collect();

    if !host_is_local(&headers) {
        return respond_json(
            stream,
            "400 Bad Request",
            "{\"error\":\"host must be the local address\"}",
        )
        .map(|()| Flow::Serve);
    }
    if !public_route(method, path) {
        if !auth::authorised(&headers, token) {
            if !auth::token_attempt_allowed() {
                return respond_json(
                    stream,
                    "429 Too Many Requests",
                    "{\"error\":\"too many wrong tokens; wait a minute\"}",
                )
                .map(|()| Flow::Serve);
            }
            auth::record_token_failure();
            return respond_json(stream, "401 Unauthorized", "{\"error\":\"wrong token\"}")
                .map(|()| Flow::Serve);
        }
        auth::clear_token_failures();
    }
    if method == "POST" && !origin_allowed(&headers, port) {
        return respond_json(
            stream,
            "403 Forbidden",
            "{\"error\":\"origin is not the local app\"}",
        )
        .map(|()| Flow::Serve);
    }
    power::touch();

    if let Some(answer) = routes::vocabulary::route(method, path, stream, &headers, token, &body) {
        return answer;
    }
    if let Some(answer) =
        routes::command::route(method, path, stream, &headers, token, &body, session)
    {
        return answer;
    }
    if let Some(answer) = routes::style::route(method, path, stream, &headers, token, &body) {
        return answer;
    }
    if let Some(answer) =
        routes::history::route(method, path, query, stream, &headers, token, &body)
    {
        return answer;
    }
    if let Some(answer) =
        routes::settings::route(method, path, stream, &headers, token, &body, session)
    {
        return answer;
    }
    if let Some(answer) =
        routes::models::route(method, path, stream, &headers, token, &body, session)
    {
        return answer;
    }
    if let Some(answer) = routes::update::route(method, path, stream, &headers, token) {
        return answer;
    }
    if let Some(answer) = routes::logs::route(method, path, stream, &headers, token) {
        return answer;
    }
    if let Some(answer) = routes::memory::route(method, path, stream, &headers, token) {
        return answer;
    }
    if let Some(answer) = routes::doctor::route(method, path, stream, &headers, token) {
        return answer;
    }
    if let Some(answer) = routes::demo::route(method, path, stream, &headers, token) {
        return answer;
    }
    if let Some(answer) = routes::computer::route(method, path, stream, &headers, token, &body) {
        return answer;
    }
    if let Some(answer) = routes::api::route(
        method,
        path,
        stream,
        &headers,
        token,
        session,
        started.elapsed().as_secs(),
    ) {
        return answer;
    }
    if let Some(answer) = routes::pages::route(method, path, stream) {
        return answer;
    }
    if let Some(answer) = routes::clipboard::route(method, path, stream, &headers, token, &body) {
        return answer;
    }
    if let Some(answer) = power::route(method, path, stream, &headers, token, &body, session) {
        return answer;
    }
    if let Some(answer) = routes::pick::route(method, path, stream, &headers, token, &body) {
        return answer;
    }
    if let Some(answer) =
        routes::dictate::route(method, path, stream, &headers, token, &body, session)
    {
        return answer;
    }
    if let Some(answer) = routes::agent::route(method, path, stream, &headers, token, &body) {
        return answer;
    }
    if let Some(answer) =
        routes::reflex::route(method, path, stream, &headers, token, &body, session)
    {
        return answer;
    }
    if let Some(answer) =
        routes::write::route(method, path, stream, &headers, token, &body, session)
    {
        return answer;
    }

    respond_json(stream, "404 Not Found", "{\"error\":\"not found\"}").map(|()| Flow::Serve)
}
