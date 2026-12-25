// SPDX-License-Identifier: AGPL-3.0-only
use serde::{Deserialize, Serialize};

#[derive(Serialize, Default)]
pub(super) struct Request<'a> {
    pub(super) op: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) seq: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) pcm16: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) target: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) clean: Option<&'a str>,
}

#[derive(Serialize)]
pub(super) struct UnitRequest<'a> {
    pub(super) op: &'a str,
    pub(super) unit: &'a str,
}

#[derive(Serialize)]
pub(super) struct WindowRequest {
    pub(super) op: &'static str,
    pub(super) seq: u64,
    pub(super) pcm16: String,
    pub(super) segment: f32,
}

#[derive(Serialize)]
pub(super) struct CleanRequest<'a> {
    pub(super) op: &'a str,
    pub(super) seq: u64,
    pub(super) text: &'a str,
    pub(super) clean: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) language: Option<&'a str>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Word {
    pub word: String,
    pub start: f32,
    pub end: f32,
}

#[derive(Deserialize)]
pub(super) struct WireUnit {
    pub(super) unit: String,
    pub(super) state: String,
    #[serde(default)]
    pub(super) idle_seconds: Option<u64>,
    #[serde(default)]
    pub(super) policy: u32,
    #[serde(default)]
    pub(super) policy_origin: String,
}

#[derive(Deserialize)]
pub(super) struct Response {
    pub(super) op: String,
    #[serde(default)]
    pub(super) seq: Option<u64>,
    #[serde(default)]
    pub(super) engine: Option<String>,
    #[serde(default)]
    pub(super) sample_rate: Option<u32>,
    #[serde(default)]
    pub(super) text: Option<String>,
    #[serde(default)]
    pub(super) translation: Option<String>,
    #[serde(default)]
    pub(super) error: Option<String>,
    #[serde(default)]
    pub(super) events: Vec<StreamEvent>,
    #[serde(default)]
    pub(super) mode: Option<String>,
    #[serde(default)]
    pub(super) units: Vec<serde_json::Value>,
    #[serde(default)]
    pub(super) words: Vec<Word>,
}

#[derive(Deserialize)]
pub struct StreamEvent {
    pub state: String,
    pub text: String,
    pub audio_ms: u64,
    pub latency_ms: u64,
}

pub(super) fn pieces(events: Vec<StreamEvent>) -> Vec<dictate_core::engine::StreamPiece> {
    events
        .into_iter()
        .map(|event| dictate_core::engine::StreamPiece {
            state: event.state,
            text: event.text,
            audio_ms: event.audio_ms,
            latency_ms: event.latency_ms,
        })
        .collect()
}
