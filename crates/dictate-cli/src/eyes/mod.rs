// SPDX-License-Identifier: AGPL-3.0-only
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, Once};
use std::time::{Duration, Instant};

#[cfg(windows)]
mod capture;
mod dirty;
#[cfg(windows)]
mod duplication;
#[cfg(windows)]
mod fallback;
mod policy;
mod ring;
pub(crate) mod router;
mod shot;
#[cfg(windows)]
mod uia_events;

use crate::screen::Rect;
pub(crate) use policy::{Offer, Policy};
use ring::{Ring, Source};

const ACQUIRE_TIMEOUT_MS: u32 = 250;
const FULL_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UiaKind {
    WindowOpened,
    WindowClosed,
    StructureChanged,
    LiveRegion,
    Notification,
}

#[derive(Clone, Debug)]
pub(crate) struct UiaEvent {
    pub(crate) kind: UiaKind,
    pub(crate) window: usize,
    pub(crate) name: String,
    pub(crate) detail: String,
}

#[derive(Clone, Debug)]
pub(crate) enum Signal {
    Changed,
    Uia(UiaEvent),
}

struct State {
    running: bool,
    mode: Option<Source>,
    frames: u64,
    error: Option<String>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static SUBS: Mutex<Vec<Sender<Signal>>> = Mutex::new(Vec::new());
static RING: Mutex<Ring> = Mutex::new(Ring::new());
static TIP: Mutex<Option<(Instant, Offer)>> = Mutex::new(None);
static TIP_SUBS: Mutex<Vec<Sender<Offer>>> = Mutex::new(Vec::new());
static START: Once = Once::new();
static UIA_LOG: Mutex<Vec<(Instant, usize, UiaKind)>> = Mutex::new(Vec::new());
static DIRTY_LOG: Mutex<Vec<(Instant, Rect)>> = Mutex::new(Vec::new());

pub(super) fn note_dirty(rects: &[Rect]) {
    if rects.is_empty() {
        return;
    }
    if let Ok(mut log) = DIRTY_LOG.lock() {
        let now = Instant::now();
        for rect in rects {
            log.push((now, *rect));
        }
        log.retain(|(at, _)| at.elapsed() < Duration::from_secs(5));
        if log.len() > 64 {
            let extra = log.len() - 64;
            log.drain(..extra);
        }
    }
}

pub(crate) struct Mark {
    at: Instant,
    seq: u64,
    window: usize,
    watching: bool,
}

pub(crate) struct Visual {
    pub(crate) changed: bool,
    pub(crate) opened: bool,
}

pub(crate) fn mark(window: usize) -> Mark {
    let latest = RING.lock().ok().and_then(|ring| ring.latest());
    let watching = latest
        .as_ref()
        .is_some_and(|shot| shot.window == window && shot.at.elapsed() < Duration::from_secs(30));
    Mark {
        at: Instant::now(),
        seq: latest.as_ref().map(|shot| shot.seq).unwrap_or(0),
        window,
        watching,
    }
}

fn touches(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

fn latest_change(mark: &Mark, region: Option<Rect>) -> (bool, bool, Option<Instant>) {
    let mut changed = false;
    let mut opened = false;
    let mut latest: Option<Instant> = None;
    let mut note = |at: Instant| {
        latest = Some(latest.map_or(at, |current| current.max(at)));
    };
    if let Ok(ring) = RING.lock() {
        for shot in ring.since(mark.at) {
            if shot.window != mark.window || shot.seq <= mark.seq {
                continue;
            }
            let inside = region.is_none_or(|area| {
                shot.dirty.iter().any(|rect| touches(*rect, area)) || shot.dirty.is_empty()
            });
            if inside {
                changed = true;
                note(shot.at);
            }
        }
    }
    if let Ok(log) = DIRTY_LOG.lock() {
        for (at, rect) in log.iter() {
            if *at < mark.at {
                continue;
            }
            if region.is_none_or(|area| touches(*rect, area)) {
                changed = true;
                note(*at);
            }
        }
    }
    if let Ok(log) = UIA_LOG.lock() {
        for (at, window, kind) in log.iter() {
            if *at < mark.at {
                continue;
            }
            if *kind == UiaKind::WindowOpened {
                opened = true;
                changed = true;
                note(*at);
            } else if *window == mark.window {
                changed = true;
                note(*at);
            }
        }
    }
    (changed, opened, latest)
}

pub(crate) fn settled_quiet(
    mark: &Mark,
    region: Option<Rect>,
    quiet_ms: u64,
    max_ms: u64,
) -> Visual {
    if !mark.watching {
        return Visual {
            changed: true,
            opened: false,
        };
    }
    let initial = mark.at + Duration::from_millis(160);
    let deadline = mark.at + Duration::from_millis(max_ms);
    let quiet = Duration::from_millis(quiet_ms);
    loop {
        let now = Instant::now();
        let (changed, opened, latest) = latest_change(mark, region);
        if changed {
            if let Some(at) = latest {
                if now.duration_since(at) >= quiet || now >= deadline {
                    return Visual { changed, opened };
                }
            }
        } else if now >= initial {
            return Visual {
                changed: false,
                opened: false,
            };
        }
        if now >= deadline {
            return Visual { changed, opened };
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub(crate) fn settled(mark: &Mark, region: Option<Rect>, wait_ms: u64) -> Visual {
    if !mark.watching {
        return Visual {
            changed: true,
            opened: false,
        };
    }
    let wait_ms = match crate::config::load().cursor_speed.as_str() {
        "deliberate" => wait_ms.saturating_mul(5) / 4,
        "fast" => wait_ms / 2,
        _ => wait_ms,
    };
    let deadline = mark.at + Duration::from_millis(wait_ms);
    loop {
        let mut visual = Visual {
            changed: false,
            opened: false,
        };
        if let Ok(ring) = RING.lock() {
            for shot in ring.since(mark.at) {
                if shot.window != mark.window || shot.seq <= mark.seq {
                    continue;
                }
                let inside = region.is_none_or(|area| {
                    shot.dirty.iter().any(|rect| touches(*rect, area)) || shot.dirty.is_empty()
                });
                if inside {
                    visual.changed = true;
                    break;
                }
            }
        }
        if let Ok(log) = DIRTY_LOG.lock() {
            for (at, rect) in log.iter() {
                if *at < mark.at {
                    continue;
                }
                if region.is_none_or(|area| touches(*rect, area)) {
                    visual.changed = true;
                    break;
                }
            }
        }
        if let Ok(log) = UIA_LOG.lock() {
            for (at, window, kind) in log.iter() {
                if *at < mark.at {
                    continue;
                }
                if *kind == UiaKind::WindowOpened {
                    visual.opened = true;
                    visual.changed = true;
                } else if *window == mark.window {
                    visual.changed = true;
                }
            }
        }
        if visual.changed || Instant::now() >= deadline {
            return visual;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub(crate) fn start() {
    START.call_once(|| {
        if let Ok(mut state) = STATE.lock() {
            *state = Some(State {
                running: true,
                mode: None,
                frames: 0,
                error: None,
            });
        }
        let _ = std::thread::Builder::new()
            .name("murmur-eyes".to_string())
            .spawn(capture_loop);
        #[cfg(windows)]
        uia_events::start();
    });
}

pub(crate) fn subscribe() -> Receiver<Signal> {
    start();
    let (sender, receiver) = mpsc::channel();
    if let Ok(mut list) = SUBS.lock() {
        list.push(sender);
    }
    receiver
}

pub(super) fn broadcast(signal: Signal) {
    if let Signal::Uia(event) = &signal {
        if let Ok(mut log) = UIA_LOG.lock() {
            log.push((Instant::now(), event.window, event.kind));
            if log.len() > 64 {
                log.remove(0);
            }
        }
    }
    if let Ok(mut list) = SUBS.lock() {
        list.retain(|sender| sender.send(signal.clone()).is_ok());
    }
}

pub(super) fn set_error(error: String) {
    if let Ok(mut state) = STATE.lock() {
        if let Some(state) = state.as_mut() {
            state.error = Some(error);
        }
    }
}

fn set_mode(source: Option<Source>) {
    if let Ok(mut state) = STATE.lock() {
        if let Some(state) = state.as_mut() {
            state.mode = source;
        }
    }
}

fn count_frame() {
    if let Ok(mut state) = STATE.lock() {
        if let Some(state) = state.as_mut() {
            state.frames = state.frames.saturating_add(1);
            state.error = None;
        }
    }
}

fn clear_ring() {
    if let Ok(mut ring) = RING.lock() {
        ring.clear();
    }
}

pub(crate) fn set_tip(offer: Offer) {
    if let Ok(mut tip) = TIP.lock() {
        *tip = Some((Instant::now(), offer.clone()));
    }
    if crate::config::load().show_tips {
        broadcast_tip(&offer);
    }
}

fn broadcast_tip(offer: &Offer) {
    if let Ok(mut list) = TIP_SUBS.lock() {
        list.retain(|sender| sender.send(offer.clone()).is_ok());
    }
}

pub(crate) fn subscribe_tips() -> Receiver<Offer> {
    let (sender, receiver) = mpsc::channel();
    if let Ok(mut list) = TIP_SUBS.lock() {
        list.push(sender);
    }
    receiver
}

#[cfg(windows)]
pub(super) fn foreground_window() -> usize {
    extern "system" {
        fn GetForegroundWindow() -> *mut core::ffi::c_void;
    }
    unsafe { GetForegroundWindow() as usize }
}

#[cfg(not(windows))]
pub(super) fn foreground_window() -> usize {
    0
}

#[cfg(windows)]
fn lower_priority() {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
}

#[cfg(not(windows))]
fn lower_priority() {}

fn capture_loop() {
    lower_priority();
    let mut monitor = crate::eyes::capture::monitor_rect(foreground_window());
    let mut capturer = capture::Capturer::for_window(foreground_window());
    set_mode(Some(capturer.source()));
    let mut seq = 0u64;
    let mut full_at: Option<Instant> = None;
    let mut last_check = Instant::now();
    let mut allowed = crate::config::load().screen_memory;
    if !allowed {
        set_mode(None);
    }
    loop {
        if last_check.elapsed() >= Duration::from_millis(500) {
            last_check = Instant::now();
            allowed = crate::config::load().screen_memory;
            if !allowed {
                clear_ring();
                full_at = None;
                set_mode(None);
            }
        }
        if !allowed {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        }
        let front = foreground_window();
        let wanted = capture::monitor_rect(front);
        if front != 0 && wanted.is_some() && wanted != monitor {
            monitor = wanted;
            clear_ring();
            full_at = None;
            capturer = capture::Capturer::for_window(front);
            set_mode(Some(capturer.source()));
        }
        match capturer.capture(ACQUIRE_TIMEOUT_MS) {
            Ok(Some(raw)) => {
                let window = foreground_window();
                if window == 0 {
                    clear_ring();
                    continue;
                }
                seq = seq.wrapping_add(1);
                let source = capturer.source();
                let full_due = full_at.is_none_or(|at| at.elapsed() >= FULL_INTERVAL);
                let reuse = if full_due {
                    None
                } else {
                    RING.lock()
                        .ok()
                        .and_then(|ring| ring.latest().map(|shot| shot.full.clone()))
                };
                match shot::build_shot(raw, seq, window, source, reuse) {
                    Ok(shot) => {
                        if full_due {
                            full_at = Some(Instant::now());
                        }
                        if let Ok(mut ring) = RING.lock() {
                            ring.push(Arc::new(shot));
                        }
                        count_frame();
                        broadcast(Signal::Changed);
                    }
                    Err(error) => set_error(error),
                }
            }
            Ok(None) => {
                if foreground_window() == 0 {
                    clear_ring();
                }
            }
            Err(error) => {
                set_error(error);
                clear_ring();
                std::thread::sleep(Duration::from_millis(500));
                capturer = capture::Capturer::for_window(foreground_window());
                monitor = capture::monitor_rect(foreground_window());
                set_mode(Some(capturer.source()));
            }
        }
    }
}

pub(crate) fn status() -> serde_json::Value {
    let (running, mode, frames, error) = match STATE.lock() {
        Ok(state) => match state.as_ref() {
            Some(state) => (state.running, state.mode, state.frames, state.error.clone()),
            None => (false, None, 0, None),
        },
        Err(_) => (false, None, 0, None),
    };
    let (bytes, recent, last) = match RING.lock() {
        Ok(ring) => {
            let now = Instant::now();
            let window_start = now.checked_sub(Duration::from_secs(10)).unwrap_or(now);
            let recent = ring.since(window_start).len();
            (ring.bytes(), recent, ring.latest())
        }
        Err(_) => (0, 0, None),
    };
    let tip = match TIP.lock() {
        Ok(tip) => tip
            .as_ref()
            .filter(|(at, _)| at.elapsed() < policy::OFFER_TTL)
            .map(|(_, offer)| {
                serde_json::json!({
                    "kind": offer.reason.name(),
                    "window": offer.window,
                    "message": offer.message,
                })
            }),
        Err(_) => None,
    };
    let last = match last {
        Some(shot) => {
            let crops: Vec<serde_json::Value> = shot
                .crops
                .iter()
                .map(|crop| {
                    serde_json::json!({
                        "x": crop.rect.x,
                        "y": crop.rect.y,
                        "width": crop.rect.width,
                        "height": crop.rect.height,
                        "bytes": crop.jpeg.len(),
                    })
                })
                .collect();
            let rects: Vec<serde_json::Value> = shot
                .dirty
                .iter()
                .map(|rect| serde_json::json!([rect.x, rect.y, rect.width, rect.height]))
                .collect();
            serde_json::json!({
                "seq": shot.seq,
                "window": shot.window,
                "width": shot.width,
                "height": shot.height,
                "source": shot.source.name(),
                "age_ms": shot.at.elapsed().as_millis() as u64,
                "rects": rects,
                "crops": crops,
            })
        }
        None => serde_json::Value::Null,
    };
    let enabled = crate::config::load().screen_memory;
    serde_json::json!({
        "enabled": enabled,
        "running": running && enabled,
        "mode": if enabled { mode.map_or("off", Source::name) } else { "off" },
        "frames": frames,
        "recent": recent,
        "bytes": bytes,
        "error": error,
        "last": last,
        "tip": tip,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tip_reaches_every_listener_that_is_still_connected() {
        let first = subscribe_tips();
        let second = subscribe_tips();
        drop(second);
        let offer = Offer {
            reason: policy::OfferReason::ErrorDialog,
            window: 7,
            message: "A window shows an error.".to_string(),
        };
        broadcast_tip(&offer);
        let got = first
            .recv_timeout(Duration::from_millis(200))
            .expect("a tip");
        assert_eq!(got.window, 7);
        assert_eq!(got.reason.name(), "error_dialog");
        assert_eq!(got.message, "A window shows an error.");
    }

    #[test]
    fn a_mark_without_a_watched_frame_never_triggers_a_fallback() {
        let mark = Mark {
            at: Instant::now(),
            seq: 0,
            window: 7,
            watching: false,
        };
        let visual = settled(&mark, None, 0);
        assert!(visual.changed);
        assert!(!visual.opened);
    }

    #[test]
    fn settled_regions_only_overlap_when_they_touch() {
        let a = Rect {
            x: 10,
            y: 10,
            width: 20,
            height: 20,
        };
        let b = Rect {
            x: 40,
            y: 10,
            width: 20,
            height: 20,
        };
        assert!(touches(a, a));
        assert!(!touches(a, b));
    }
}
