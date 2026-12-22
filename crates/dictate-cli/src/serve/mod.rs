// SPDX-License-Identifier: AGPL-3.0-only
pub(crate) mod auth;
mod dispatch;
pub(crate) mod events;
use dispatch::handle;
pub(crate) mod http;
mod listener;
mod power;
mod routes;
mod session;
pub(crate) mod sse;
pub use auth::new_token;
use http::{content_type, percent_decode, respond_json, Stream};
pub use listener::{address_path, run};
pub(crate) use session::Session;

#[derive(PartialEq, Eq)]
pub(crate) enum Flow {
    Serve,
    Stop,
}

const MAX_HEAD: usize = 16 * 1024;
const MAX_AUDIO_BODY: usize = 64 * 1024 * 1024;
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

pub(crate) fn respond_named(
    stream: &mut dyn Stream,
    name: &str,
    body: &[u8],
) -> Result<(), String> {
    let disposition = format!("attachment; filename=\"{name}\"");
    http::respond_marked(
        stream,
        "200 OK",
        content_type(name),
        body,
        &[("Content-Disposition", &disposition)],
    )
}

pub(crate) fn parameter(query: &str, name: &str) -> String {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| percent_decode(value))
        .unwrap_or_default()
}

pub(crate) fn text_field(request: &serde_json::Value, name: &str) -> String {
    request
        .get(name)
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

pub(crate) fn json_string(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\u{08}' => escaped.push_str("\\b"),
            '\u{0c}' => escaped.push_str("\\f"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            control if control < '\u{20}' => {
                escaped.push_str(&format!("\\u{:04x}", control as u32));
            }
            plain => escaped.push(plain),
        }
    }
    escaped
}

fn read_http(stream: &mut dyn Stream) -> Result<(String, Vec<u8>), String> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        let read = stream.read(&mut chunk).map_err(|error| error.to_string())?;
        if read == 0 {
            return Err("connection closed before headers".to_string());
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(position) = find(&buffer, b"\r\n\r\n") {
            if position + 4 > MAX_HEAD {
                return Err("headers too large".to_string());
            }
            break position + 4;
        }
        if buffer.len() > MAX_HEAD {
            return Err("headers too large".to_string());
        }
    };

    let head = String::from_utf8_lossy(&buffer[..head_end]).into_owned();
    if head
        .lines()
        .filter_map(|line| line.split_once(':'))
        .any(|(name, _)| name.trim().eq_ignore_ascii_case("transfer-encoding"))
    {
        return Err("chunked bodies are not supported".to_string());
    }
    let length = head
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
        .unwrap_or(0);
    if length > MAX_AUDIO_BODY {
        return Err("body too large".to_string());
    }

    let mut body = buffer[head_end..].to_vec();
    while body.len() < length {
        let read = stream.read(&mut chunk).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(length);
    Ok((head, body))
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(text: &str) -> std::io::Cursor<Vec<u8>> {
        std::io::Cursor::new(text.as_bytes().to_vec())
    }

    #[test]
    fn reads_a_request_with_a_body() {
        let mut stream = request("POST /dictate HTTP/1.1\r\nContent-Length: 5\r\n\r\nhello");
        let (head, body) = read_http(&mut stream).unwrap();
        assert!(head.starts_with("POST /dictate"));
        assert_eq!(body, b"hello");
    }

    #[test]
    fn refuses_a_chunked_body() {
        let mut stream =
            request("POST /dictate HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n");
        assert_eq!(
            read_http(&mut stream).unwrap_err(),
            "chunked bodies are not supported"
        );
    }

    #[test]
    fn refuses_a_body_over_the_limit() {
        let mut stream = request(&format!(
            "POST /dictate HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
            MAX_AUDIO_BODY + 1
        ));
        assert_eq!(read_http(&mut stream).unwrap_err(), "body too large");
    }

    #[test]
    fn refuses_oversized_headers() {
        let mut stream = request(&format!("GET / {}\r\n\r\n", "a".repeat(MAX_HEAD + 1)));
        assert_eq!(read_http(&mut stream).unwrap_err(), "headers too large");
    }

    #[test]
    fn escapes_json_text() {
        assert_eq!(json_string("a\"b\n\u{1}"), "a\\\"b\\n\\u0001");
    }
}
