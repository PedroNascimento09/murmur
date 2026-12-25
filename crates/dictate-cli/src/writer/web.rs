// SPDX-License-Identifier: AGPL-3.0-only
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use std::time::Duration;

const MAX_BODY: usize = 2 * 1024 * 1024;
const MAX_TEXT: usize = 8000;
const MAX_RESULTS: usize = 8;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const READ_TIMEOUT: Duration = Duration::from_secs(20);
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Murmur/0.1";
const SEARCH_URL: &str = "https://html.duckduckgo.com/html/?q=";
const LITE_URL: &str = "https://lite.duckduckgo.com/lite/?q=";
const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
const IMAGE_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";
const BING_IMAGES_URL: &str = "https://www.bing.com/images/search?q=";
const DDG_IMAGES_URL: &str = "https://duckduckgo.com/?q=";
const DDG_IMAGES_API: &str = "https://duckduckgo.com/i.js?l=us-en&o=json&q=";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub title: String,
    pub url: String,
    pub text: String,
}

pub fn search(query: &str, limit: usize, keep: &dyn Fn() -> bool) -> Result<Vec<Hit>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("web_search needs a query.".to_string());
    }
    if query.chars().count() > 200 {
        return Err("the web search query is longer than 200 characters.".to_string());
    }
    let limit = limit.clamp(1, MAX_RESULTS);
    let (_, html) = fetch(&format!("{SEARCH_URL}{}", percent_encode(query)), keep)?;
    let mut hits = parse_search(&html);
    if hits.is_empty() {
        let (_, lite) = fetch(&format!("{LITE_URL}{}", percent_encode(query)), keep)?;
        hits = parse_search(&lite);
    }
    if hits.is_empty() {
        return Err("the web search gave no results; try different words.".to_string());
    }
    hits.truncate(limit);
    Ok(hits)
}

pub fn read(url: &str, query: Option<&str>, keep: &dyn Fn() -> bool) -> Result<Page, String> {
    let (url, body) = fetch(url, keep)?;
    let (title, text) = html_to_text(&body);
    let text = match query.map(str::trim).filter(|query| !query.is_empty()) {
        Some(query) => matching_passages(&text, query, 4),
        None => clip_text(&text, MAX_TEXT),
    };
    if text.trim().is_empty() {
        return Err("the page had no readable text.".to_string());
    }
    Ok(Page { title, url, text })
}

fn fetch(url: &str, keep: &dyn Fn() -> bool) -> Result<(String, String), String> {
    fetch_as(
        url,
        USER_AGENT,
        "text/html, text/plain;q=0.9, */*;q=0.5",
        keep,
    )
}

fn agent() -> ureq::Agent {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_recv_response(Some(READ_TIMEOUT))
            .timeout_per_read(Some(READ_TIMEOUT))
            .build(),
    )
}

fn fetch_as(
    url: &str,
    user_agent: &str,
    accept: &str,
    keep: &dyn Fn() -> bool,
) -> Result<(String, String), String> {
    let agent = agent();
    let mut current = check_fetch_url(url)?;
    for _ in 0..5 {
        if !keep() {
            return Err("The writer stopped.".to_string());
        }
        let mut response = agent
            .get(&current)
            .header("User-Agent", user_agent)
            .header("Accept", accept)
            .call()
            .map_err(|error| format!("the page could not be reached: {error}"))?;
        let status = response.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let location = response
                .headers()
                .get("location")
                .and_then(|value| value.to_str().ok())
                .map(str::to_string)
                .ok_or_else(|| format!("the page answered {status} without a location"))?;
            current = check_fetch_url(&resolve_url(&current, location.trim()))?;
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(format!("the page answered {status}."));
        }
        let kind = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        let readable = kind.is_empty()
            || kind.contains("text/html")
            || kind.contains("text/plain")
            || kind.contains("application/xhtml")
            || kind.contains("application/json")
            || kind.contains("application/xml")
            || kind.contains("text/xml");
        if !readable {
            return Err(format!("the address is not a text page ({kind})."));
        }
        let body = response
            .body_mut()
            .with_config()
            .limit(MAX_BODY as u64)
            .lossy_utf8(true)
            .read_to_string()
            .map_err(|error| format!("the page could not be read: {error}"))?;
        return Ok((current, body));
    }
    Err("the page redirected too many times.".to_string())
}

/// Returns public image URLs for a query, best results first.
pub fn image_candidates(query: &str, keep: &dyn Fn() -> bool) -> Result<Vec<String>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("find_image needs a description of the image.".to_string());
    }
    if query.chars().count() > 200 {
        return Err("the image search is longer than 200 characters.".to_string());
    }
    let encoded = percent_encode(query);
    let mut urls = fetch_as(
        &format!("{BING_IMAGES_URL}{encoded}&form=HSC&first=1"),
        IMAGE_UA,
        "text/html, application/xhtml+xml;q=0.9, */*;q=0.5",
        keep,
    )
    .map(|(_, html)| parse_bing_images(&html))
    .unwrap_or_default();
    if urls.is_empty() {
        urls = duckduckgo_images(&encoded, keep).unwrap_or_default();
    }
    let mut unique: Vec<String> = Vec::new();
    for url in urls {
        if !unique.iter().any(|seen| seen == &url) {
            unique.push(url);
        }
        if unique.len() >= 12 {
            break;
        }
    }
    if unique.is_empty() {
        return Err("the image search gave no results; try different words.".to_string());
    }
    Ok(unique)
}

fn duckduckgo_images(encoded: &str, keep: &dyn Fn() -> bool) -> Option<Vec<String>> {
    let (_, html) = fetch_as(
        &format!("{DDG_IMAGES_URL}{encoded}&iax=images&ia=images"),
        IMAGE_UA,
        "text/html, application/xhtml+xml;q=0.9, */*;q=0.5",
        keep,
    )
    .ok()?;
    let vqd = parse_vqd(&html)?;
    let (_, json) = fetch_as(
        &format!("{DDG_IMAGES_API}{encoded}&vqd={vqd}"),
        IMAGE_UA,
        "application/json, */*;q=0.5",
        keep,
    )
    .ok()?;
    Some(parse_ddg_images(&json))
}

/// Downloads one public image with a strict size limit.
pub fn download_image(url: &str, keep: &dyn Fn() -> bool) -> Result<Vec<u8>, String> {
    let agent = agent();
    let mut current = check_fetch_url(url)?;
    for _ in 0..5 {
        if !keep() {
            return Err("The writer stopped.".to_string());
        }
        let mut response = agent
            .get(&current)
            .header("User-Agent", IMAGE_UA)
            .header(
                "Accept",
                "image/avif,image/webp,image/png,image/jpeg,image/*;q=0.8,*/*;q=0.5",
            )
            .call()
            .map_err(|error| format!("the image could not be reached: {error}"))?;
        let status = response.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let location = response
                .headers()
                .get("location")
                .and_then(|value| value.to_str().ok())
                .map(str::to_string)
                .ok_or_else(|| format!("the image answered {status} without a location"))?;
            current = check_fetch_url(&resolve_url(&current, location.trim()))?;
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(format!("the image answered {status}."));
        }
        let kind = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !kind.is_empty() && !kind.contains("image/") && !kind.contains("octet-stream") {
            return Err(format!("the address is not an image ({kind})."));
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(MAX_IMAGE_BYTES as u64)
            .read_to_vec()
            .map_err(|error| format!("the image could not be read: {error}"))?;
        if bytes.is_empty() {
            return Err("the image was empty.".to_string());
        }
        return Ok(bytes);
    }
    Err("the image redirected too many times.".to_string())
}

fn parse_bing_images(html: &str) -> Vec<String> {
    let decoded = html.replace("&quot;", "\"").replace("&amp;", "&");
    let mut out: Vec<String> = Vec::new();
    for marker in ["\"murl\":\"", "\"murl\": \""] {
        for (index, _) in decoded.match_indices(marker) {
            let rest = &decoded[index + marker.len()..];
            let Some(end) = rest.find('"') else {
                continue;
            };
            let url = rest[..end]
                .replace("\\/", "/")
                .replace("\\u002f", "/")
                .replace("\\u002F", "/");
            if (url.starts_with("https://") || url.starts_with("http://"))
                && !out.iter().any(|seen| seen == &url)
            {
                out.push(url);
            }
        }
    }
    out
}

fn parse_vqd(html: &str) -> Option<String> {
    for (index, _) in html.match_indices("vqd=") {
        let rest = html[index + 4..].trim_start_matches(['"', '\'']);
        let token: String = rest
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_')
            .collect();
        if token.len() >= 4 {
            return Some(token);
        }
    }
    None
}

fn parse_ddg_images(json: &str) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    if let Some(results) = value.get("results").and_then(|value| value.as_array()) {
        for item in results {
            if let Some(url) = item.get("image").and_then(|value| value.as_str()) {
                if (url.starts_with("https://") || url.starts_with("http://"))
                    && !out.iter().any(|seen| seen == url)
                {
                    out.push(url.to_string());
                }
            }
        }
    }
    out
}

fn check_fetch_url(raw: &str) -> Result<String, String> {
    let url = raw.trim();
    if url.is_empty() {
        return Err("a web address is needed.".to_string());
    }
    if url.chars().count() > 2000 {
        return Err("the web address is too long.".to_string());
    }
    if url.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return Err("a web address cannot contain spaces or line breaks.".to_string());
    }
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or_else(|| "the web address must start with https:// or http://.".to_string())?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err("that web address is not valid.".to_string());
    }
    let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
        let end = bracketed
            .find(']')
            .ok_or_else(|| "that web address is not valid.".to_string())?;
        let host = &bracketed[..end];
        let after = &bracketed[end + 1..];
        let port = match after.strip_prefix(':') {
            Some(text) => parse_port(text)?,
            None if after.is_empty() => default_port(url),
            None => return Err("that web address is not valid.".to_string()),
        };
        (host.to_string(), port)
    } else {
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, text)) => (host, parse_port(text)?),
            None => (authority, default_port(url)),
        };
        (host.to_string(), port)
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return Err("that web address is not valid.".to_string());
    }
    let addresses: Vec<IpAddr> = if let Ok(ip) = host.parse::<IpAddr>() {
        vec![ip]
    } else {
        let valid_name = host.len() <= 253
            && host.contains('.')
            && host.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
            })
            && !host.ends_with(".local")
            && !host.ends_with(".internal")
            && !host.ends_with(".localhost")
            && !host.ends_with(".home.arpa");
        if !valid_name {
            return Err("that web address does not name a public site.".to_string());
        }
        (host.as_str(), port)
            .to_socket_addrs()
            .map_err(|_| "the site address could not be found.".to_string())?
            .map(|address| address.ip())
            .collect()
    };
    if addresses.is_empty() || addresses.iter().any(|ip| !is_public_ip(*ip)) {
        return Err("Murmur only reads public web addresses.".to_string());
    }
    Ok(url.to_string())
}

fn default_port(url: &str) -> u16 {
    if url.starts_with("https://") {
        443
    } else {
        80
    }
}

fn parse_port(text: &str) -> Result<u16, String> {
    match text.parse::<u16>() {
        Ok(port) if port > 0 => Ok(port),
        _ => Err("that web address has an invalid port.".to_string()),
    }
}

fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => is_public_v6(ip),
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_unspecified()
        || octets[0] == 0
        || (octets[0] == 100 && (octets[1] & 0xc0) == 64)
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 0)
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 2)
        || (octets[0] == 198 && (octets[1] & 0xfe) == 18)
        || octets[0] >= 240)
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return is_public_v4(mapped);
    }
    let segments = ip.segments();
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (segments[0] & 0xfe00) == 0xfc00
        || (segments[0] & 0xffc0) == 0xfe80
        || (segments[0] & 0xffc0) == 0xfec0
        || segments[0] == 0x2002
        || (segments[0] == 0x2001 && segments[1] == 0x0db8)
        || (segments[0] == 0x0064 && segments[1] == 0xff9b))
}

fn resolve_url(base: &str, location: &str) -> String {
    let location = location.trim();
    if location.starts_with("http://") || location.starts_with("https://") {
        return location.to_string();
    }
    let (scheme, rest) = base.split_once("://").unwrap_or(("https", base));
    if let Some(without) = location.strip_prefix("//") {
        return format!("{scheme}://{without}");
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if location.starts_with('/') {
        return format!("{scheme}://{authority}{location}");
    }
    let path = &rest[authority_end..];
    let base_path = path.split(['?', '#']).next().unwrap_or("");
    let folder = match base_path.rfind('/') {
        Some(index) => &base_path[..=index],
        None => "/",
    };
    format!("{scheme}://{authority}{folder}{location}")
}

fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.as_bytes() {
        let keep = byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_' | b'.' | b'~');
        if keep {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}

pub(crate) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                let high = (bytes[index + 1] as char).to_digit(16);
                let low = (bytes[index + 2] as char).to_digit(16);
                if let (Some(high), Some(low)) = (high, low) {
                    out.push(((high << 4) | low) as u8);
                    index += 3;
                } else {
                    out.push(bytes[index]);
                    index += 1;
                }
            }
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find('&') {
        out.push_str(&rest[..position]);
        rest = &rest[position..];
        let Some(end) = rest.find(';').filter(|end| *end <= 12) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "ndash" => Some('–'),
            "mdash" => Some('—'),
            "hellip" => Some('…'),
            "lsquo" => Some('‘'),
            "rsquo" => Some('’'),
            "ldquo" => Some('“'),
            "rdquo" => Some('”'),
            _ => {
                let number = entity.strip_prefix('#').and_then(|digits| {
                    if let Some(hex) = digits.strip_prefix(['x', 'X']) {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        digits.parse::<u32>().ok()
                    }
                });
                number.and_then(char::from_u32)
            }
        };
        match decoded {
            Some(character) => {
                out.push(character);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn clip_text(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn attributes(tag: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let chars: Vec<char> = tag.chars().collect();
    let mut index = 1usize;
    while index < chars.len() && !chars[index].is_whitespace() && chars[index] != '>' {
        index += 1;
    }
    while index < chars.len() {
        while index < chars.len() && (chars[index].is_whitespace() || chars[index] == '/') {
            index += 1;
        }
        if index >= chars.len() || chars[index] == '>' {
            break;
        }
        let start = index;
        while index < chars.len()
            && !chars[index].is_whitespace()
            && chars[index] != '='
            && chars[index] != '>'
            && chars[index] != '/'
        {
            index += 1;
        }
        let name: String = chars[start..index]
            .iter()
            .collect::<String>()
            .to_ascii_lowercase();
        while index < chars.len() && chars[index].is_whitespace() {
            index += 1;
        }
        let mut value = String::new();
        if index < chars.len() && chars[index] == '=' {
            index += 1;
            while index < chars.len() && chars[index].is_whitespace() {
                index += 1;
            }
            if index < chars.len() && (chars[index] == '"' || chars[index] == '\'') {
                let quote = chars[index];
                index += 1;
                while index < chars.len() && chars[index] != quote {
                    value.push(chars[index]);
                    index += 1;
                }
                if index < chars.len() {
                    index += 1;
                }
            } else {
                while index < chars.len() && !chars[index].is_whitespace() && chars[index] != '>' {
                    value.push(chars[index]);
                    index += 1;
                }
            }
        }
        if !name.is_empty() {
            out.push((name, decode_entities(&value)));
        }
    }
    out
}

fn clean_inline(fragment: &str) -> String {
    let mut out = String::new();
    let mut rest = fragment;
    while let Some(position) = rest.find('<') {
        out.push_str(&decode_entities(&rest[..position]));
        let after = &rest[position..];
        match after.find('>') {
            Some(end) => rest = &after[end + 1..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(&decode_entities(rest));
    let words: Vec<&str> = out.split_whitespace().collect();
    words.join(" ")
}

fn find_close(lower: &str, from: usize, name: &str) -> Option<usize> {
    let needle = format!("</{name}");
    let mut index = from;
    while let Some(position) = lower[index..].find(&needle) {
        let start = index + position;
        let after = start + needle.len();
        match lower[after..].chars().next() {
            Some(ch) if ch == '>' || ch.is_whitespace() => {
                return lower[after..].find('>').map(|offset| after + offset);
            }
            None => return None,
            _ => index = after,
        }
    }
    None
}

fn elements_with_class(html: &str, wanted: &str) -> Vec<(String, String)> {
    let lower = html.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut index = 0usize;
    while let Some(position) = lower[index..].find('<') {
        let start = index + position;
        let Some(end_offset) = lower[start..].find('>') else {
            break;
        };
        let end = start + end_offset;
        let opening = &html[start..=end];
        let name: String = lower[start + 1..end]
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric())
            .collect();
        if name.is_empty() || opening.starts_with("</") {
            index = end + 1;
            continue;
        }
        let attrs = attributes(opening);
        let matched = attrs.iter().any(|(key, value)| {
            key == "class"
                && value
                    .split_whitespace()
                    .any(|token| token.eq_ignore_ascii_case(wanted))
        });
        if !matched {
            index = end + 1;
            continue;
        }
        let Some(close) = find_close(&lower, end + 1, &name) else {
            index = end + 1;
            continue;
        };
        out.push((opening.to_string(), html[end + 1..close].to_string()));
        index = lower[close..]
            .find('>')
            .map(|offset| close + offset + 1)
            .unwrap_or(lower.len());
    }
    out
}

fn clean_result_url(raw: &str) -> String {
    let raw = raw.trim();
    let url = if let Some(rest) = raw.strip_prefix("//") {
        format!("https://{rest}")
    } else {
        raw.to_string()
    };
    let decoded = if url.contains("duckduckgo.com/l/") || url.contains("/l/?") {
        url.split_once("uddg=")
            .map(|(_, rest)| percent_decode(rest.split('&').next().unwrap_or(rest)))
            .unwrap_or(url)
    } else {
        url
    };
    if decoded.starts_with("http://") || decoded.starts_with("https://") {
        decoded
    } else {
        String::new()
    }
}

fn parse_search(html: &str) -> Vec<Hit> {
    let (link_marker, snippet_marker) =
        if html.contains("result__a") || html.contains("result__snippet") {
            ("result__a", "result__snippet")
        } else {
            ("result-link", "result-snippet")
        };
    let links = elements_with_class(html, link_marker);
    let snippets: Vec<String> = elements_with_class(html, snippet_marker)
        .into_iter()
        .map(|(_, inner)| clip_text(&clean_inline(&inner), 300))
        .collect();
    let mut out: Vec<Hit> = Vec::new();
    for (index, (opening, inner)) in links.into_iter().enumerate() {
        let href = attributes(&opening)
            .into_iter()
            .find(|(key, _)| key == "href")
            .map(|(_, value)| value)
            .unwrap_or_default();
        let url = clean_result_url(&href);
        let title = clip_text(&clean_inline(&inner), 140);
        if url.is_empty() || title.is_empty() {
            continue;
        }
        if out.iter().any(|hit| hit.url == url) {
            continue;
        }
        let snippet = snippets.get(index).cloned().unwrap_or_default();
        out.push(Hit {
            title,
            url,
            snippet,
        });
        if out.len() >= MAX_RESULTS {
            break;
        }
    }
    out
}

fn html_to_text(html: &str) -> (String, String) {
    let lower = html.to_ascii_lowercase();
    let title = lower
        .find("<title")
        .and_then(|start| {
            let open = start + lower[start..].find('>')? + 1;
            let close = lower[open..].find("</title")? + open;
            Some(clean_inline(&html[open..close]))
        })
        .unwrap_or_default();
    let mut out = String::new();
    let mut index = 0usize;
    let mut newline = false;
    while index < html.len() {
        let Some(position) = lower[index..].find('<') else {
            push_text(&mut out, &html[index..], &mut newline);
            break;
        };
        let start = index + position;
        if start > index {
            push_text(&mut out, &html[index..start], &mut newline);
        }
        if html[start..].starts_with("<!--") {
            match lower[start..].find("-->") {
                Some(end) => {
                    index = start + end + 3;
                    continue;
                }
                None => break,
            }
        }
        let Some(end_offset) = lower[start..].find('>') else {
            break;
        };
        let end = start + end_offset;
        let name: String = lower[start + 1..end]
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric())
            .collect();
        let closing = lower[start + 1..end].starts_with('/');
        if matches!(
            name.as_str(),
            "script" | "style" | "noscript" | "svg" | "template" | "iframe" | "canvas" | "head"
        ) && !closing
        {
            match find_close(&lower, end + 1, &name) {
                Some(close) => {
                    index = lower[close..]
                        .find('>')
                        .map(|offset| close + offset + 1)
                        .unwrap_or(lower.len());
                    continue;
                }
                None => break,
            }
        }
        if matches!(
            name.as_str(),
            "p" | "div"
                | "br"
                | "li"
                | "tr"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "section"
                | "article"
                | "header"
                | "footer"
                | "nav"
                | "main"
                | "ul"
                | "ol"
                | "table"
                | "blockquote"
                | "pre"
                | "hr"
                | "aside"
                | "title"
                | "td"
                | "th"
        ) {
            newline = true;
        }
        index = end + 1;
    }
    let mut lines: Vec<String> = Vec::new();
    for line in out.split('\n') {
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.is_empty() {
            continue;
        }
        lines.push(words.join(" "));
    }
    let text = lines.join("\n");
    (title, clip_text(&text, MAX_TEXT * 2))
}

fn push_text(out: &mut String, fragment: &str, newline: &mut bool) {
    if *newline {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        *newline = false;
    }
    out.push_str(&decode_entities(fragment));
}

fn matching_passages(text: &str, query: &str, limit: usize) -> String {
    let terms: Vec<String> = query
        .to_lowercase()
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|term| term.chars().count() >= 2)
        .map(str::to_string)
        .collect();
    let phrase = query.to_lowercase();
    let mut scored: Vec<(usize, usize)> = Vec::new();
    for (index, paragraph) in text.split('\n').enumerate() {
        let lower = paragraph.to_lowercase();
        let mut score = 0usize;
        for term in &terms {
            score += lower.matches(term.as_str()).count();
        }
        if lower.contains(&phrase) {
            score += 5;
        }
        if score > 0 {
            scored.push((score, index));
        }
    }
    if scored.is_empty() {
        return clip_text(text, MAX_TEXT);
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.truncate(limit);
    scored.sort_by_key(|(_, index)| *index);
    scored
        .into_iter()
        .map(|(_, index)| clip_text(text.split('\n').nth(index).unwrap_or(""), 900))
        .filter(|paragraph| !paragraph.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::{
        check_fetch_url, html_to_text, is_public_v6, matching_passages, parse_bing_images,
        parse_ddg_images, parse_search, parse_vqd, percent_decode, percent_encode, resolve_url,
    };

    #[test]
    fn urls_are_encoded_and_decoded_for_queries() {
        assert_eq!(percent_encode("a b+c"), "a%20b%2Bc");
        assert_eq!(percent_decode("a%20b%2Bc+d"), "a b+c d");
        assert_eq!(
            percent_decode("https%3A%2F%2Fexample.com%2Fpath"),
            "https://example.com/path"
        );
    }

    #[test]
    fn redirect_locations_resolve_against_the_page() {
        assert_eq!(
            resolve_url("https://example.com/a/b", "https://other.test/x"),
            "https://other.test/x"
        );
        assert_eq!(
            resolve_url("https://example.com/a/b", "/next"),
            "https://example.com/next"
        );
        assert_eq!(
            resolve_url("https://example.com/a/b", "//cdn.test/x"),
            "https://cdn.test/x"
        );
        assert_eq!(
            resolve_url("https://example.com/a/b?x=1", "c"),
            "https://example.com/a/c"
        );
    }

    #[test]
    fn private_and_odd_addresses_are_refused() {
        for bad in [
            "file:///C:/secret.txt",
            "ftp://example.com/file",
            "http://127.0.0.1/",
            "http://localhost/",
            "http://[::1]/",
            "http://10.0.0.5/",
            "http://192.168.1.1/",
            "http://169.254.169.254/latest/meta-data",
            "http://100.64.0.1/",
            "http://[64:ff9b::a9fe:a9fe]/",
            "http://[2002:a9fe:a9fe::1]/",
            "http://[2001:db8::1]/",
            "http://intranet/",
            "https://user:pass@example.com/",
            "https://example.com/a b",
        ] {
            assert!(check_fetch_url(bad).is_err(), "{bad} should be refused");
        }
        assert_eq!(
            check_fetch_url("https://93.184.216.34/page").unwrap(),
            "https://93.184.216.34/page"
        );
        assert!(!is_public_v6("64:ff9b::808:808".parse().unwrap()));
        assert!(!is_public_v6("2002:808:808::1".parse().unwrap()));
        assert!(!is_public_v6("2001:db8::1".parse().unwrap()));
        assert!(is_public_v6("2606:4700:4700::1111".parse().unwrap()));
    }

    #[test]
    fn search_results_parse_from_both_duckduckgo_layouts() {
        let html = r##"<div class="result"><h2><a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fquotes&amp;rut=x">Famous <b>Quotes</b></a></h2><a class="result__snippet" href="#">A page of &quot;exact&quot; words.</a></div>"##;
        let hits = parse_search(html);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Famous Quotes");
        assert_eq!(hits[0].url, "https://example.com/quotes");
        assert_eq!(hits[0].snippet, "A page of \"exact\" words.");
        let lite = r#"<a rel="nofollow" href="https://example.org/a" class='result-link'>Example</a><td class='result-snippet'>Short <b>text</b></td>"#;
        let hits = parse_search(lite);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://example.org/a");
        assert_eq!(hits[0].snippet, "Short text");
    }

    #[test]
    fn image_results_parse_from_bing_and_duckduckgo() {
        let bing = r#"<a m="{&quot;murl&quot;:&quot;https://example.com/a.jpg&quot;}"></a><a m="{&quot;murl&quot;:&quot;https://example.com/b.png&quot;}"></a><a m="{&quot;murl&quot;:&quot;https://example.com/a.jpg&quot;}"></a>"#;
        assert_eq!(
            parse_bing_images(bing),
            vec![
                "https://example.com/a.jpg".to_string(),
                "https://example.com/b.png".to_string()
            ]
        );
        let html = r#"<script>vqd="4-1234567890-abcdef";</script>"#;
        assert_eq!(parse_vqd(html).as_deref(), Some("4-1234567890-abcdef"));
        let json = r#"{"results":[{"image":"https://example.com/c.jpg"},{"image":"https://example.com/d.jpg"}]}"#;
        assert_eq!(
            parse_ddg_images(json),
            vec![
                "https://example.com/c.jpg".to_string(),
                "https://example.com/d.jpg".to_string()
            ]
        );
    }

    #[test]
    fn pages_become_clean_text_with_their_title() {
        let html = r#"<html><head><title>Quotes &amp; Notes</title><style>body{color:red}</style><script>alert(1)</script></head><body><h1>Quotes</h1><p>First   line.</p><p>Second &quot;line&quot;.</p><!-- hidden --><noscript>no</noscript></body></html>"#;
        let (title, text) = html_to_text(html);
        assert_eq!(title, "Quotes & Notes");
        assert_eq!(text, "Quotes\nFirst line.\nSecond \"line\".");
        assert!(!text.contains("alert"));
        assert!(!text.contains("hidden"));
    }

    #[test]
    fn matching_passages_keep_the_closest_paragraphs() {
        let text = "Intro line about nothing.\nA quote says the sea is deep and calm.\nAnother line about ships.\nThe sea is deep, said the sailor.";
        let result = matching_passages(text, "sea is deep", 2);
        assert!(result.contains("The sea is deep, said the sailor."));
        assert!(result.contains("A quote says the sea is deep and calm."));
        assert!(!result.contains("Intro line"));
    }
}
