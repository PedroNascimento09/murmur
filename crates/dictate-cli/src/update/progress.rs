// SPDX-License-Identifier: AGPL-3.0-only

use std::sync::{Mutex, OnceLock};

#[derive(Clone)]
pub struct Progress {
    pub running: bool,
    pub phase: String,
    pub percent: u8,
    pub version: String,
}
pub(crate) fn slot() -> &'static Mutex<Progress> {
    static SLOT: OnceLock<Mutex<Progress>> = OnceLock::new();
    SLOT.get_or_init(|| {
        Mutex::new(Progress {
            running: false,
            phase: "idle".to_string(),
            percent: 0,
            version: String::new(),
        })
    })
}
pub(crate) fn report(running: bool, phase: &str, percent: u8, version: &str) {
    if let Ok(mut state) = slot().lock() {
        state.running = running;
        state.phase = phase.to_string();
        state.percent = percent;
        state.version = version.to_string();
    }
}
pub fn progress_json() -> String {
    let state = match slot().lock() {
        Ok(state) => state.clone(),
        Err(_) => Progress {
            running: false,
            phase: "idle".to_string(),
            percent: 0,
            version: String::new(),
        },
    };
    serde_json::json!({
        "running": state.running,
        "phase": state.phase,
        "percent": state.percent,
        "version": state.version,
    })
    .to_string()
}
