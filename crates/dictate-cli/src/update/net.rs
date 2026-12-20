// SPDX-License-Identifier: AGPL-3.0-only

use std::time::Duration;

const MAX_FEED_BYTES: usize = 2 * 1024 * 1024;

pub(crate) fn fetch(url: &str) -> Result<String, String> {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .timeout_connect(Some(Duration::from_secs(10)))
            .build(),
    );
    let mut response = agent
        .get(url)
        .call()
        .map_err(|error| format!("cannot reach the release feed: {error}"))?;
    response
        .body_mut()
        .with_config()
        .limit(MAX_FEED_BYTES as u64)
        .read_to_string()
        .map_err(|error| format!("cannot read the release feed: {error}"))
}
