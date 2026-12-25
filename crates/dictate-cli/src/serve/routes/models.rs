// SPDX-License-Identifier: AGPL-3.0-only
use super::super::auth::authorised;
use super::super::http::{error_json, respond_json, Stream};
use super::super::session::Session;
use super::super::{text_field, Flow};
use crate::models;

pub(crate) fn route(
    method: &str,
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
    body: &[u8],
    session: &Session,
) -> Option<Result<Flow, String>> {
    if method == "GET" && path == "/models" {
        return Some(list(stream));
    }
    if method == "GET" && path == "/v1/models" {
        return Some(openai_list(stream));
    }
    if method != "POST"
        || !matches!(
            path,
            "/models/download" | "/models/use" | "/models/remove" | "/models/cancel"
        )
    {
        return None;
    }
    if !authorised(headers, token) {
        return Some(
            respond_json(stream, "401 Unauthorized", &error_json("wrong token"))
                .map(|()| Flow::Serve),
        );
    }
    let request: serde_json::Value =
        serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
    Some(match path {
        "/models/download" => download(stream, &text_field(&request, "id")),
        "/models/use" => use_model(stream, &text_field(&request, "id"), session),
        "/models/remove" => remove(stream, &text_field(&request, "id")),
        _ => cancel(stream),
    })
}

fn status_value() -> serde_json::Value {
    let writer = crate::generate::state();
    let rows: Vec<serde_json::Value> = models::status()
        .into_iter()
        .map(|model| {
            let is_writer = crate::generate::model(model.id).is_some();
            let mut row = serde_json::json!({
                "id": model.id,
                "name": model.name,
                "kind": model.kind,
                "feature": model.feature,
                "licence": model.licence,
                "bytes": model.bytes,
                "installed": model.installed,
            });
            if is_writer {
                row["size"] = serde_json::json!(crate::generate::size(model.id));
                row["recommended"] = serde_json::json!(model.id == crate::generate::recommended());
                row["progress"] = serde_json::json!(crate::generate::progress(model.id));
                row["download"] = serde_json::json!(crate::generate::downloading(model.id));
                if let Some(entry) = crate::generate::model(model.id) {
                    row["tag"] = serde_json::json!(entry.tag);
                    row["ram_gb"] = serde_json::json!(entry.ram_gb);
                    row["note"] = serde_json::json!(entry.note);
                    row["vision"] = serde_json::json!(entry.projector.is_some());
                }
            } else {
                row["size"] =
                    serde_json::json!(models::spec(model.id).map(|spec| spec.bytes).unwrap_or(0));
                row["download"] =
                    serde_json::json!(models::installing().as_deref() == Some(model.id));
                row["progress"] = serde_json::json!(0.0);
            }
            row
        })
        .collect();
    serde_json::json!({
        "models": rows,
        "installing": models::installing(),
        "install_error": models::install_error(),
        "dictation_ready": models::dictation_ready(),
        "ready": models::ready(),
        "writer": writer,
    })
}

fn list(stream: &mut dyn Stream) -> Result<Flow, String> {
    let mut value = status_value();
    value["cascade_dir"] = serde_json::json!(models::cascade_dir().display().to_string());
    value["models_dir"] = serde_json::json!(models::models_root().display().to_string());
    value["python"] = serde_json::json!(models::python());
    respond_json(stream, "200 OK", &value.to_string()).map(|()| Flow::Serve)
}

fn openai_list(stream: &mut dyn Stream) -> Result<Flow, String> {
    let data: Vec<serde_json::Value> = models::status()
        .into_iter()
        .map(|model| {
            serde_json::json!({
                "id": model.id,
                "object": "model",
                "owned_by": "dictate",
                "kind": model.kind,
                "feature": model.feature,
                "installed": model.installed,
                "licence": model.licence,
            })
        })
        .collect();
    let body = serde_json::json!({ "object": "list", "data": data }).to_string();
    respond_json(stream, "200 OK", &body).map(|()| Flow::Serve)
}

fn download(stream: &mut dyn Stream, id: &str) -> Result<Flow, String> {
    if id.is_empty() {
        return respond_json(
            stream,
            "400 Bad Request",
            &error_json("name a model to download"),
        )
        .map(|()| Flow::Serve);
    }
    if let Some(entry) = crate::generate::model(id) {
        if crate::generate::installed(entry.id).0 {
            return respond_json(
                stream,
                "409 Conflict",
                &error_json("that model is already installed"),
            )
            .map(|()| Flow::Serve);
        }
        if crate::models::installing().is_some() {
            return respond_json(
                stream,
                "409 Conflict",
                &error_json("another download is already running"),
            )
            .map(|()| Flow::Serve);
        }
        let target = entry.id;
        match crate::generate::reserve_download(target) {
            Ok(true) => {
                std::thread::spawn(move || {
                    let _ = crate::generate::download_reserved(target);
                });
            }
            Ok(false) => {}
            Err(error) => {
                return respond_json(stream, "409 Conflict", &error_json(&error))
                    .map(|()| Flow::Serve);
            }
        }
        return respond_json(
            stream,
            "202 Accepted",
            &serde_json::json!({ "started": true, "id": id }).to_string(),
        )
        .map(|()| Flow::Serve);
    }
    if models::spec(id).is_none() {
        return respond_json(
            stream,
            "404 Not Found",
            &error_json(&format!("there is no model called {id}")),
        )
        .map(|()| Flow::Serve);
    }
    match models::install(id) {
        Ok(()) => respond_json(
            stream,
            "202 Accepted",
            &serde_json::json!({ "started": true, "id": id }).to_string(),
        )
        .map(|()| Flow::Serve),
        Err(error) => {
            respond_json(stream, "409 Conflict", &error_json(&error)).map(|()| Flow::Serve)
        }
    }
}

fn use_model(stream: &mut dyn Stream, id: &str, session: &Session) -> Result<Flow, String> {
    if crate::generate::model(id).is_some() {
        return match crate::generate::set_active(id) {
            Ok(()) => {
                std::thread::spawn(|| {
                    let _ = crate::generate::ensure();
                });
                respond_json(
                    stream,
                    "200 OK",
                    &serde_json::json!({ "active": crate::generate::active().id, "kind": "writer" })
                        .to_string(),
                )
                .map(|()| Flow::Serve)
            }
            Err(error) => {
                respond_json(stream, "409 Conflict", &error_json(&error)).map(|()| Flow::Serve)
            }
        };
    }
    if models::spec(id).is_none() {
        return respond_json(
            stream,
            "404 Not Found",
            &error_json(&format!("there is no model called {id}")),
        )
        .map(|()| Flow::Serve);
    }
    let mut config = crate::config::load();
    config.stt = id.to_string();
    if let Err(error) = crate::config::save(&config) {
        return respond_json(stream, "500 Internal Server Error", &error_json(&error))
            .map(|()| Flow::Serve);
    }
    if let Err(error) = session.set_stt(id) {
        return respond_json(stream, "409 Conflict", &error_json(&error)).map(|()| Flow::Serve);
    }
    crate::perf::reset("stt_ms");
    respond_json(
        stream,
        "200 OK",
        &serde_json::json!({ "stt": id, "kind": "stt" }).to_string(),
    )
    .map(|()| Flow::Serve)
}

fn remove(stream: &mut dyn Stream, id: &str) -> Result<Flow, String> {
    match models::remove(id) {
        Ok(()) => respond_json(
            stream,
            "200 OK",
            &serde_json::json!({ "removed": id }).to_string(),
        )
        .map(|()| Flow::Serve),
        Err(error) => {
            respond_json(stream, "409 Conflict", &error_json(&error)).map(|()| Flow::Serve)
        }
    }
}

fn cancel(stream: &mut dyn Stream) -> Result<Flow, String> {
    if models::cancel() {
        respond_json(stream, "200 OK", "{\"cancelled\":true}").map(|()| Flow::Serve)
    } else {
        respond_json(
            stream,
            "409 Conflict",
            &error_json("no download is running"),
        )
        .map(|()| Flow::Serve)
    }
}
