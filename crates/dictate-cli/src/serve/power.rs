// SPDX-License-Identifier: AGPL-3.0-only
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::auth::authorised;
use super::http::{error_json, respond_json, Stream};
use super::{Flow, Session};

pub const HIDDEN_KEEP: Duration = Duration::from_secs(3 * 60);
pub const PAUSED_KEEP: Duration = Duration::from_secs(30);
pub const PAUSE_AFTER: Duration = Duration::from_secs(5 * 60);
const TICK: Duration = Duration::from_secs(5);

static LAST: AtomicU64 = AtomicU64::new(0);

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

pub fn touch() {
    LAST.store(now(), Ordering::Relaxed);
}

pub fn idle_seconds() -> u64 {
    let last = LAST.load(Ordering::Relaxed);
    if last == 0 {
        0
    } else {
        now().saturating_sub(last)
    }
}

pub fn snapshot(session: &Session) -> serde_json::Value {
    let lifecycle = session.lifecycle_snapshot();
    let loaded: Vec<_> = lifecycle
        .units
        .iter()
        .filter(|unit| unit.loaded)
        .map(|unit| unit.unit.clone())
        .collect();
    serde_json::json!({
        "idle_seconds": idle_seconds(),
        "working": session.is_working(),
        "manage": lifecycle.manage,
        "loaded": loaded,
    })
}

pub fn spawn(session: Arc<Session>) {
    touch();
    std::thread::spawn(move || loop {
        std::thread::sleep(TICK);
        if session.is_working() {
            continue;
        }
        crate::generate::unload_idle();
        let idle = idle_seconds();
        let keep = if idle >= PAUSE_AFTER.as_secs() {
            PAUSED_KEEP
        } else {
            HIDDEN_KEEP
        };
        let released = session.release_unless(keep, false);
        if !released.is_empty() {
            println!("unloaded {} after {} s idle", released.join(", "), idle);
        }
    });
}

pub(crate) fn route(
    method: &str,
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
    _body: &[u8],
    session: &Session,
) -> Option<Result<Flow, String>> {
    if path != "/power" {
        return None;
    }
    if !authorised(headers, token) {
        return Some(
            respond_json(stream, "401 Unauthorized", &error_json("wrong token"))
                .map(|()| Flow::Serve),
        );
    }
    touch();
    if method == "POST" {
        let released = session.release_idle(Duration::ZERO);
        let body = serde_json::json!({ "released": released }).to_string();
        return Some(respond_json(stream, "200 OK", &body).map(|()| Flow::Serve));
    }
    if method != "GET" {
        return Some(
            respond_json(
                stream,
                "405 Method Not Allowed",
                &error_json("the power route accepts GET or POST"),
            )
            .map(|()| Flow::Serve),
        );
    }
    Some(respond_json(stream, "200 OK", &snapshot(session).to_string()).map(|()| Flow::Serve))
}
