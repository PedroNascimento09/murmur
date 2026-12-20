// SPDX-License-Identifier: AGPL-3.0-only
use super::super::auth::authorised;
use super::super::http::{error_json, respond_json, Stream};
use super::super::{json_string, Flow, VERSION};
use crate::update;

pub(crate) fn route(
    method: &str,
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
) -> Option<Result<Flow, String>> {
    if !matches!(
        (method, path),
        ("GET", "/update/progress")
            | ("POST", "/update/restart")
            | ("POST", "/update/seen")
            | ("POST", "/update/rollback")
            | ("GET" | "POST", "/update")
    ) {
        return None;
    }
    Some(handle(method, path, stream, headers, token))
}

fn handle(
    method: &str,
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
) -> Result<Flow, String> {
    if !authorised(headers, token) {
        return respond_json(stream, "401 Unauthorized", "{\"error\":\"wrong token\"}")
            .map(|()| Flow::Serve);
    }
    if method == "GET" && path == "/update/progress" {
        return respond_json(stream, "200 OK", &update::progress_json()).map(|()| Flow::Serve);
    }

    if method == "POST" && path == "/update/restart" {
        if !authorised(headers, token) {
            return respond_json(stream, "401 Unauthorized", "{\"error\":\"wrong token\"}")
                .map(|()| Flow::Serve);
        }
        if let Err(error) = update::restart() {
            return respond_json(stream, "500 Internal Server Error", &error_json(&error))
                .map(|()| Flow::Serve);
        }
        respond_json(stream, "200 OK", "{\"restarting\":true}").map(|()| Flow::Serve)?;
        return Ok(Flow::Stop);
    }

    if method == "POST" && path == "/update/rollback" {
        if let Err(error) = update::rollback() {
            return respond_json(stream, "500 Internal Server Error", &error_json(&error))
                .map(|()| Flow::Serve);
        }
        respond_json(stream, "200 OK", "{\"restarting\":true}").map(|()| Flow::Serve)?;
        return Ok(Flow::Stop);
    }

    if method == "GET" && path == "/update" {
        let latest = match update::latest() {
            Ok(latest) => latest,
            Err(error) => {
                return respond_json(
                    stream,
                    "502 Bad Gateway",
                    &format!("{{\"error\":\"{}\"}}", json_string(&error)),
                )
                .map(|()| Flow::Serve)
            }
        };
        let available = update::is_newer(VERSION, &latest.version);
        let build = latest.archive_url.is_some();
        let seen = crate::config::load().whats_new_seen;
        let unseen = update::whats_new(VERSION, &latest, &seen);
        let body = format!(
            "{{\"current\":\"{VERSION}\",\"latest\":\"{}\",\"available\":{available},\"build\":{build},\"notes\":\"{}\",\"notes_url\":\"{}\",\"release_notes\":\"{}\",\"unseen\":{unseen}}}",
            json_string(&latest.version),
            json_string(&latest.notes_url),
            json_string(&latest.notes_url),
            json_string(&latest.notes)
        );
        return respond_json(stream, "200 OK", &body).map(|()| Flow::Serve);
    }

    if method == "POST" && path == "/update/seen" {
        if !authorised(headers, token) {
            return respond_json(stream, "401 Unauthorized", "{\"error\":\"wrong token\"}")
                .map(|()| Flow::Serve);
        }
        let mut config = crate::config::load();
        config.whats_new_seen = VERSION.to_string();
        if let Err(error) = crate::config::save(&config) {
            return respond_json(stream, "500 Internal Server Error", &error_json(&error))
                .map(|()| Flow::Serve);
        }
        return respond_json(stream, "200 OK", &format!("{{\"seen\":\"{VERSION}\"}}"))
            .map(|()| Flow::Serve);
    }

    if method == "POST" && path == "/update" {
        if !authorised(headers, token) {
            return respond_json(stream, "401 Unauthorized", "{\"error\":\"wrong token\"}")
                .map(|()| Flow::Serve);
        }
        let latest = match update::latest() {
            Ok(latest) => latest,
            Err(error) => {
                return respond_json(
                    stream,
                    "502 Bad Gateway",
                    &format!("{{\"error\":\"{}\"}}", json_string(&error)),
                )
                .map(|()| Flow::Serve)
            }
        };
        if !update::is_newer(VERSION, &latest.version) {
            return respond_json(stream, "409 Conflict", "{\"error\":\"already up to date\"}")
                .map(|()| Flow::Serve);
        }
        if update::progress_json().contains("\"running\":true") {
            return respond_json(
                stream,
                "409 Conflict",
                "{\"error\":\"an update is already being prepared\"}",
            )
            .map(|()| Flow::Serve);
        }
        let version = latest.version.clone();
        update::report(true, "downloading", 0, &version);
        let thread_version = version.clone();
        std::thread::spawn(move || {
            let version = thread_version;
            if let Err(error) = update::install(&latest) {
                update::report(false, "error", 0, &version);
                eprintln!("update: {error}");
            }
        });
        let body = format!(
            "{{\"updating\":true,\"version\":\"{}\"}}",
            json_string(&version)
        );
        return respond_json(stream, "200 OK", &body).map(|()| Flow::Serve);
    }

    respond_json(stream, "404 Not Found", &error_json("unknown update route")).map(|()| Flow::Serve)
}
