// SPDX-License-Identifier: AGPL-3.0-only
use super::super::auth::authorised;
use super::super::http::{error_json, respond_json};
use super::super::Flow;
use crate::serve::http::Stream;

#[derive(serde::Deserialize)]
struct CopyRequest {
    text: String,
    #[serde(default)]
    keep: bool,
}

pub(crate) fn route(
    method: &str,
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
    body: &[u8],
) -> Option<Result<Flow, String>> {
    if path != "/clipboard" {
        return None;
    }
    if method != "POST" {
        return Some(
            respond_json(
                stream,
                "405 Method Not Allowed",
                &error_json("the clipboard accepts POST"),
            )
            .map(|()| Flow::Serve),
        );
    }
    if !authorised(headers, token) {
        return Some(
            respond_json(stream, "401 Unauthorized", &error_json("wrong token"))
                .map(|()| Flow::Serve),
        );
    }
    let request: CopyRequest = match serde_json::from_slice(body) {
        Ok(request) => request,
        Err(error) => {
            return Some(
                respond_json(
                    stream,
                    "400 Bad Request",
                    &error_json(&format!("this is not a clipboard request: {error}")),
                )
                .map(|()| Flow::Serve),
            )
        }
    };
    let text = request.text.trim();
    if text.is_empty() {
        return Some(
            respond_json(
                stream,
                "400 Bad Request",
                &error_json("The clipboard has nothing for Dictate. Copy a sentence first."),
            )
            .map(|()| Flow::Serve),
        );
    }
    if !request.keep && text.chars().count() > 20_000 {
        return Some(
            respond_json(
                stream,
                "400 Bad Request",
                &error_json(
                    "The clipboard holds more text than Dictate reads at once. Copy a shorter piece.",
                ),
            )
            .map(|()| Flow::Serve),
        );
    }
    let copied = if request.keep {
        crate::clipboard::keep(text).map(|()| serde_json::json!({"copied": true, "kept": true}))
    } else {
        crate::clipboard::copy(text).map(|generation| {
            serde_json::json!({
                "copied": true,
                "generation": generation,
                "lease_seconds": crate::clipboard::LEASE_SECONDS,
            })
        })
    };
    match copied {
        Ok(answer) => {
            Some(respond_json(stream, "200 OK", &answer.to_string()).map(|()| Flow::Serve))
        }
        Err(error) => Some(
            respond_json(stream, "503 Service Unavailable", &error_json(&error))
                .map(|()| Flow::Serve),
        ),
    }
}
