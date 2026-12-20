// SPDX-License-Identifier: AGPL-3.0-only
use super::super::auth::authorised;
use super::super::http::{respond_json, Stream};
use super::super::Flow;

pub(crate) fn route(
    method: &str,
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
    body: &[u8],
) -> Option<Result<Flow, String>> {
    if method != "POST" || path != "/pick" {
        return None;
    }
    Some(handle(stream, headers, token, body))
}

fn handle(
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
    body: &[u8],
) -> Result<Flow, String> {
    if !authorised(headers, token) {
        return respond_json(stream, "401 Unauthorized", "{\"error\":\"wrong token\"}")
            .map(|()| Flow::Serve);
    }
    let request: serde_json::Value = match serde_json::from_slice(body) {
        Ok(value) => value,
        Err(error) => {
            return respond_json(
                stream,
                "400 Bad Request",
                &format!("{{\"error\":\"this is not JSON: {error}\"}}"),
            )
            .map(|()| Flow::Serve)
        }
    };
    let answer = serde_json::json!({ "path": pick(&request) });
    respond_json(stream, "200 OK", &answer.to_string()).map(|()| Flow::Serve)
}

fn pick(request: &serde_json::Value) -> Option<String> {
    let request = request.clone();
    std::thread::spawn(move || pick_here(&request))
        .join()
        .ok()
        .flatten()
}

fn pick_here(request: &serde_json::Value) -> Option<String> {
    let text = |name: &str| request.get(name).and_then(|value| value.as_str());
    let mut dialog = rfd::FileDialog::new();
    if let Some(title) = text("title") {
        dialog = dialog.set_title(title);
    }
    for filter in request
        .get("filters")
        .and_then(|value| value.as_array())
        .into_iter()
        .flatten()
    {
        let name = filter
            .get("name")
            .and_then(|value| value.as_str())
            .unwrap_or("Files");
        let extensions: Vec<&str> = filter
            .get("extensions")
            .and_then(|value| value.as_array())
            .into_iter()
            .flatten()
            .filter_map(|value| value.as_str())
            .collect();
        if !extensions.is_empty() {
            dialog = dialog.add_filter(name, &extensions);
        }
    }
    let chosen = if text("kind") == Some("folder") {
        dialog.pick_folder()
    } else {
        dialog.pick_file()
    };
    chosen
        .filter(|path| path.exists())
        .map(|path| path.to_string_lossy().to_string())
}
