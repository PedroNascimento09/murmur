// SPDX-License-Identifier: AGPL-3.0-only
use super::super::auth::authorised;
use super::super::http::{error_json, respond_json, Stream};
use super::super::power;
use super::super::session::Session;
use super::super::{sse, Flow, VERSION};

pub(crate) fn route(
    method: &str,
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
    session: &Session,
    uptime: u64,
) -> Option<Result<Flow, String>> {
    match (method, path) {
        ("GET", "/health") => Some(health(stream, session, uptime)),
        ("GET", "/health/perf") => {
            if !authorised(headers, token) {
                return Some(
                    respond_json(stream, "401 Unauthorized", &error_json("wrong token"))
                        .map(|()| Flow::Serve),
                );
            }
            Some(
                respond_json(stream, "200 OK", &crate::perf::snapshot().to_string())
                    .map(|()| Flow::Serve),
            )
        }
        ("GET", "/egress") => {
            if !authorised(headers, token) {
                return Some(
                    respond_json(stream, "401 Unauthorized", &error_json("wrong token"))
                        .map(|()| Flow::Serve),
                );
            }
            let config = crate::config::load();
            Some(
                respond_json(
                    stream,
                    "200 OK",
                    &crate::doctor::egress_json(&config).to_string(),
                )
                .map(|()| Flow::Serve),
            )
        }
        ("GET", "/eyes") => {
            if !authorised(headers, token) {
                return Some(
                    respond_json(stream, "401 Unauthorized", &error_json("wrong token"))
                        .map(|()| Flow::Serve),
                );
            }
            Some(
                respond_json(stream, "200 OK", &crate::eyes::status().to_string())
                    .map(|()| Flow::Serve),
            )
        }
        ("GET", "/eyes/events") => {
            if !authorised(headers, token) {
                return Some(
                    respond_json(stream, "401 Unauthorized", &error_json("wrong token"))
                        .map(|()| Flow::Serve),
                );
            }
            Some(
                sse::stream(stream, crate::eyes::subscribe_tips(), |offer| {
                    (
                        serde_json::json!({
                            "observation": {
                                "kind": offer.reason.name(),
                                "window": offer.window,
                                "message": offer.message,
                            }
                        })
                        .to_string(),
                        false,
                    )
                })
                .map(|_| Flow::Serve),
            )
        }
        ("POST", "/eyes/clear") => {
            if !authorised(headers, token) {
                return Some(
                    respond_json(stream, "401 Unauthorized", &error_json("wrong token"))
                        .map(|()| Flow::Serve),
                );
            }
            crate::eyes::forget();
            Some(respond_json(stream, "200 OK", "{\"ok\":true}").map(|()| Flow::Serve))
        }
        ("GET", "/eyes/vision") => {
            if !authorised(headers, token) {
                return Some(
                    respond_json(stream, "401 Unauthorized", &error_json("wrong token"))
                        .map(|()| Flow::Serve),
                );
            }
            Some(
                respond_json(
                    stream,
                    "200 OK",
                    &crate::generate::vision::state().to_string(),
                )
                .map(|()| Flow::Serve),
            )
        }
        ("GET", "/session") | ("GET", "/api/diagnostics") => {
            if !authorised(headers, token) {
                return Some(
                    respond_json(stream, "401 Unauthorized", &error_json("wrong token"))
                        .map(|()| Flow::Serve),
                );
            }
            if path == "/session" {
                return Some(
                    respond_json(stream, "200 OK", &session.as_json().to_string())
                        .map(|()| Flow::Serve),
                );
            }
            Some(diagnostics(stream, session, uptime))
        }
        _ => None,
    }
}

fn health(stream: &mut dyn Stream, session: &Session, uptime: u64) -> Result<Flow, String> {
    let models = crate::models::status();
    let installed = models.iter().filter(|model| model.installed).count();
    let body = serde_json::json!({
        "ok": true,
        "version": VERSION,
        "uptime_seconds": uptime,
        "ready": session.ready(),
        "dictation_ready": crate::models::dictation_ready(),
        "models_installed": installed,
        "writer_ready": crate::writer::provider::ready(),
    });
    respond_json(stream, "200 OK", &body.to_string()).map(|()| Flow::Serve)
}

fn diagnostics(stream: &mut dyn Stream, session: &Session, uptime: u64) -> Result<Flow, String> {
    let chosen = session.chosen();
    let models = crate::models::status();
    let installed = models.iter().filter(|model| model.installed).count();
    let loaded = session.lifecycle_snapshot().units;
    let loaded: Vec<serde_json::Value> = loaded
        .into_iter()
        .filter(|unit| unit.loaded)
        .map(|unit| serde_json::json!({ "unit": unit.unit, "idle_seconds": unit.idle_seconds }))
        .collect();
    let last_dictation = crate::history::recent(1).into_iter().next().map(|entry| {
        serde_json::json!({
            "text": entry.text.chars().take(160).collect::<String>(),
            "at": entry.at,
            "app": entry.app,
        })
    });
    let body = serde_json::json!({
        "version": VERSION,
        "microphone": crate::config::load().microphone,
        "last_dictation": last_dictation,
        "uptime_seconds": uptime,
        "data_dir": crate::config::data_root().display().to_string(),
        "models_dir": crate::models::models_root().display().to_string(),
        "engine": chosen.engine,
        "stt": chosen.stt,
        "language": chosen.from,
        "ready": session.ready(),
        "models_installed": installed,
        "models_total": models.len(),
        "writer": crate::writer::provider::state(),
        "loaded": loaded,
        "idle_seconds": power::idle_seconds(),
    });
    respond_json(stream, "200 OK", &body.to_string()).map(|()| Flow::Serve)
}
