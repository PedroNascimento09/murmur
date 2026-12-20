// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
pub fn latest() -> Result<Latest, String> {
    latest_in(&crate::config::load().update_channel)
}
pub fn latest_in(channel: &str) -> Result<Latest, String> {
    let channel = check_channel(channel)?;
    let body = fetch(feed_url(&channel))?;
    let document: serde_json::Value = serde_json::from_str(&body)
        .map_err(|error| format!("cannot read the release feed: {error}"))?;
    select(&channel, &document)
}
pub(crate) fn select(channel: &str, document: &serde_json::Value) -> Result<Latest, String> {
    let items: Vec<&serde_json::Value> = match document {
        serde_json::Value::Array(items) => items.iter().collect(),
        single => vec![single],
    };
    let chosen = items
        .into_iter()
        .filter(|item| {
            !item
                .get("draft")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
        })
        .filter(|item| {
            channel == "beta"
                || !item
                    .get("prerelease")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false)
        })
        .filter(|item| {
            item.get("tag_name")
                .and_then(serde_json::Value::as_str)
                .is_some()
        })
        .max_by(|left, right| compare(tag(left), tag(right)))
        .ok_or_else(|| {
            if channel == "beta" {
                "the release feed has no release".to_string()
            } else {
                "the release feed has no stable release".to_string()
            }
        })?;
    release(chosen)
}
pub(crate) fn tag(item: &serde_json::Value) -> &str {
    item.get("tag_name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("0")
}
pub(crate) fn release(document: &serde_json::Value) -> Result<Latest, String> {
    let version = document
        .get("tag_name")
        .and_then(serde_json::Value::as_str)
        .ok_or("the release feed has no tag")?
        .trim_start_matches('v')
        .to_string();
    let notes_url = document
        .get("html_url")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    let notes = document
        .get("body")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    let asset_url = |wanted: &str| {
        document
            .get("assets")
            .and_then(serde_json::Value::as_array)
            .and_then(|assets| {
                assets.iter().find_map(|asset| {
                    (asset.get("name")?.as_str()? == wanted)
                        .then(|| {
                            asset
                                .get("browser_download_url")?
                                .as_str()
                                .map(str::to_string)
                        })
                        .flatten()
                })
            })
    };
    Ok(Latest {
        version,
        notes,
        notes_url,
        archive_url: asset_url(archive_name()),
        checksum_url: asset_url("SHA256SUMS.txt"),
    })
}
