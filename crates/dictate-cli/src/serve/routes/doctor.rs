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
) -> Option<Result<Flow, String>> {
    if method != "GET" || path != "/doctor" {
        return None;
    }
    if !authorised(headers, token) {
        return Some(
            respond_json(stream, "401 Unauthorized", "{\"error\":\"wrong token\"}")
                .map(|()| Flow::Serve),
        );
    }
    let _ = crate::doctor::publish();
    Some(respond_json(stream, "200 OK", &crate::doctor::json().to_string()).map(|()| Flow::Serve))
}
