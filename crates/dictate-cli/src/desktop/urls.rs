// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

pub(super) fn prepared_url(url: String) -> PreparedOpen {
    if url
        .get(..7)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("mailto:"))
    {
        let rest = &url[7..];
        let (address, query) = rest.split_once('?').unwrap_or((rest, ""));
        let mut mentions = vec![url.clone(), address.to_string()];
        if let Some(host) = address.split('@').nth(1) {
            mentions.push(host.to_string());
        }
        for pair in query.split('&') {
            if let Some((name, value)) = pair.split_once('=') {
                if name.eq_ignore_ascii_case("subject") || name.eq_ignore_ascii_case("body") {
                    let decoded = crate::writer::web::percent_decode(value);
                    if !decoded.trim().is_empty() {
                        mentions.push(decoded);
                    }
                }
            }
        }
        return PreparedOpen {
            label: format!("an email draft to {address}"),
            launch: Launch::Mailto(url),
            mentions,
        };
    }
    let lower = url.to_ascii_lowercase();
    let host = lower
        .split("://")
        .nth(1)
        .unwrap_or("")
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_string();
    let mut names = vec![url.clone(), host.clone()];
    let plain = host.strip_prefix("www.").unwrap_or(&host);
    if plain != host {
        names.push(plain.to_string());
    }
    if let Some(label) = plain.split('.').next() {
        if label != plain && label.chars().count() >= 3 {
            names.push(label.to_string());
        }
    }
    names.extend(search_terms(&url));
    PreparedOpen {
        label: url.clone(),
        launch: Launch::Url(url),
        mentions: names,
    }
}

pub(super) const TLDS: &[&str] = &[
    "com",
    "org",
    "net",
    "edu",
    "gov",
    "mil",
    "int",
    "info",
    "biz",
    "name",
    "pro",
    "io",
    "ai",
    "dev",
    "co",
    "me",
    "tv",
    "cc",
    "xyz",
    "online",
    "site",
    "store",
    "shop",
    "tech",
    "cloud",
    "blog",
    "news",
    "live",
    "life",
    "world",
    "today",
    "email",
    "agency",
    "digital",
    "media",
    "studio",
    "design",
    "games",
    "group",
    "solutions",
    "services",
    "systems",
    "software",
    "network",
    "host",
    "space",
    "website",
    "wiki",
    "work",
    "zone",
    "link",
    "page",
    "top",
    "club",
    "art",
    "travel",
    "health",
    "finance",
    "bank",
    "law",
    "school",
    "academy",
    "education",
    "community",
    "social",
    "team",
    "tools",
    "market",
    "deals",
    "chat",
    "forum",
    "support",
    "help",
    "care",
    "center",
    "global",
    "one",
    "plus",
    "best",
    "cool",
    "fun",
    "vip",
    "gold",
    "eco",
    "green",
    "energy",
    "auto",
    "cars",
    "bike",
    "fitness",
    "coffee",
    "food",
    "pizza",
    "bar",
    "house",
    "estate",
    "rentals",
    "photo",
    "photography",
    "video",
    "film",
    "music",
    "radio",
    "stream",
    "show",
    "events",
    "gifts",
    "family",
    "kids",
    "love",
    "dating",
    "pets",
    "dog",
    "cat",
    "fashion",
    "style",
    "beauty",
    "shoes",
    "watches",
    "jewelry",
    "tickets",
    "hotel",
    "tours",
    "taxi",
    "golf",
    "tennis",
    "soccer",
    "football",
    "hockey",
    "dance",
    "theatre",
    "museum",
    "legal",
    "tax",
    "credit",
    "loan",
    "money",
    "insurance",
    "security",
    "protection",
    "safe",
    "engineering",
    "construction",
    "build",
    "industries",
    "company",
    "business",
    "enterprise",
    "consulting",
    "vote",
    "army",
    "navy",
    "police",
    "fire",
    "earth",
    "water",
    "air",
    "pt",
    "br",
    "es",
    "fr",
    "de",
    "it",
    "nl",
    "be",
    "ch",
    "at",
    "se",
    "no",
    "dk",
    "fi",
    "ie",
    "uk",
    "us",
    "ca",
    "mx",
    "ar",
    "cl",
    "pe",
    "uy",
    "ru",
    "ua",
    "pl",
    "cz",
    "sk",
    "hu",
    "ro",
    "bg",
    "gr",
    "tr",
    "il",
    "sa",
    "ae",
    "eg",
    "za",
    "ng",
    "ke",
    "ma",
    "in",
    "pk",
    "bd",
    "th",
    "vn",
    "id",
    "my",
    "sg",
    "ph",
    "hk",
    "tw",
    "jp",
    "kr",
    "cn",
    "au",
    "nz",
    "lu",
    "is",
    "lt",
    "lv",
    "ee",
    "si",
    "hr",
    "rs",
    "ba",
    "mk",
    "al",
    "ge",
    "kz",
    "by",
    "az",
    "am",
    "md",
    "cy",
    "mt",
];

/// A bare web domain such as github.com becomes an https link. Names with a
/// file or app suffix stay names, so Notes.app and report.txt are not sites.
pub(crate) fn bare_url(name: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 200 {
        return None;
    }
    if name.chars().any(|ch| {
        ch.is_whitespace()
            || matches!(
                ch,
                '/' | '\\' | ':' | '@' | '?' | '#' | '!' | ',' | ';' | '"' | '<' | '>'
            )
    }) {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    let labels: Vec<&str> = lower.split('.').collect();
    if labels.len() < 2 {
        return None;
    }
    let tld = *labels.last()?;
    if !TLDS.contains(&tld) {
        return None;
    }
    const FILE_SUFFIXES: &[&str] = &[
        "app", "exe", "txt", "md", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "csv",
        "json", "html", "htm", "js", "py", "rs", "zip", "png", "jpg", "jpeg", "mp3", "mp4",
    ];
    if FILE_SUFFIXES.contains(&tld) {
        return None;
    }
    for label in &labels {
        if label.is_empty()
            || label.len() > 63
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
        {
            return None;
        }
    }
    Some(format!("https://{name}"))
}

pub(super) fn checked_url(input: &str) -> Result<String, String> {
    let url = input.trim();
    if url.is_empty() {
        return Err("open needs a web address after url.".to_string());
    }
    if url.chars().count() > URL_LIMIT {
        return Err("That web address is too long.".to_string());
    }
    if url.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return Err("A web address cannot contain spaces or line breaks.".to_string());
    }
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("mailto:") {
        checked_mailto(url)?;
        return Ok(url.to_string());
    }
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .ok_or_else(|| {
            "Use a full web address that starts with https:// or http://, or a mailto: draft."
                .to_string()
        })?;
    let host = rest.split('/').next().unwrap_or("");
    let host = host.split(':').next().unwrap_or("");
    if host.is_empty()
        || host.len() > 253
        || !host.contains('.')
        || host.starts_with('.')
        || host.ends_with('.')
        || host.starts_with('-')
        || host.ends_with('-')
        || host.contains('@')
        || !host
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-')
    {
        return Err(format!("\"{url}\" is not a web address Murmur can open."));
    }
    Ok(url.to_string())
}

pub(super) fn valid_email(address: &str) -> bool {
    let Some((local, domain)) = address.split_once('@') else {
        return false;
    };
    if local.is_empty()
        || local.len() > 64
        || domain.is_empty()
        || domain.len() > 253
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
        || domain.contains("..")
    {
        return false;
    }
    if !local
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '+' | '-'))
    {
        return false;
    }
    domain
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-')
}

pub(super) fn checked_mailto(url: &str) -> Result<(), String> {
    const BAD: &str = "Use a mail draft like mailto:name@example.com?subject=Hello&body=Text.";
    let rest = &url[7..];
    if rest.is_empty() || rest.starts_with("//") || rest.contains('#') {
        return Err(BAD.to_string());
    }
    let (address, query) = rest.split_once('?').unwrap_or((rest, ""));
    if !valid_email(address) {
        return Err(BAD.to_string());
    }
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let Some((name, value)) = pair.split_once('=') else {
            return Err(BAD.to_string());
        };
        if !matches!(name.to_ascii_lowercase().as_str(), "subject" | "body") {
            return Err(BAD.to_string());
        }
        let raw = value.as_bytes();
        for (index, byte) in raw.iter().enumerate() {
            if *byte == b'%'
                && (index + 2 >= raw.len()
                    || !raw[index + 1].is_ascii_hexdigit()
                    || !raw[index + 2].is_ascii_hexdigit())
            {
                return Err(BAD.to_string());
            }
        }
        if crate::writer::web::percent_decode(value)
            .chars()
            .any(char::is_control)
        {
            return Err(BAD.to_string());
        }
    }
    Ok(())
}
