// SPDX-License-Identifier: AGPL-3.0-only
use std::sync::mpsc;

pub(crate) enum AgentEvent {
    Preparing(String),
    Step(String),
    Token(String),
    State(serde_json::Value),
    Annotation(serde_json::Value),
    ClearAnnotations,
    Paused(serde_json::Value),
    Stopped(serde_json::Value),
    Done(String, String),
    Confirm(String),
    Error(String),
}

pub(crate) type EventSender = mpsc::Sender<AgentEvent>;
pub(crate) type EventReceiver = mpsc::Receiver<AgentEvent>;

pub(crate) fn channel() -> (EventSender, EventReceiver) {
    mpsc::channel()
}
