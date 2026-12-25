// SPDX-License-Identifier: AGPL-3.0-only
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, Url};

pub const COMPANION: &str = "companion";
const COMPANION_CLOSED: (f64, f64) = (148.0, 124.0);
const COMPANION_OPEN: (f64, f64) = (300.0, 500.0);
static WAITING: AtomicBool = AtomicBool::new(false);
static OPEN: AtomicBool = AtomicBool::new(false);
static POSITION: Mutex<Option<String>> = Mutex::new(None);

fn address(handle: &AppHandle) -> Option<(u16, String)> {
    handle
        .try_state::<crate::Address>()
        .and_then(|address| address.0.lock().ok().and_then(|slot| slot.clone()))
}

pub fn command(handle: &AppHandle) {
    let position = POSITION
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .unwrap_or_else(|| "center".to_string());
    if let Some(window) = handle.get_webview_window(COMPANION) {
        let loaded = window.url().is_ok_and(|url| url.path() == "/companion");
        if loaded && window.is_visible().unwrap_or(false) {
            let _ = window.eval("(function(){var n=0;function c(){if(window.dictateCompanionHalt){window.dictateCompanionHalt();}else if(n++<100){setTimeout(c,50);}}c();})()");
            return;
        }
    }
    listen(handle, &position);
}

pub fn listen(handle: &AppHandle, position: &str) {
    show(handle, position);
    let waiting = handle.clone();
    std::thread::spawn(move || {
        for _ in 0..600 {
            std::thread::sleep(Duration::from_millis(100));
            let Some(window) = waiting.get_webview_window(COMPANION) else {
                return;
            };
            let loaded = window.url().is_ok_and(|url| url.path() == "/companion");
            if loaded && window.is_visible().unwrap_or(false) {
                let _ = window.eval("(function(){var n=0;function c(){if(window.dictateCompanionListen){window.dictateCompanionListen();}else if(n++<100){setTimeout(c,50);}}c();})()");
                return;
            }
        }
    });
}

pub fn show(handle: &AppHandle, position: &str) {
    if let Ok(mut slot) = POSITION.lock() {
        *slot = Some(position.to_string());
    }
    let Some(window) = handle.get_webview_window(COMPANION) else {
        return;
    };
    let loaded = window.url().is_ok_and(|url| url.path() == "/companion");
    if !loaded {
        let Some((port, token)) = address(handle) else {
            if !WAITING.swap(true, Ordering::Relaxed) {
                crate::note("the companion is waiting for the engine");
                let waiting = handle.clone();
                let position = position.to_string();
                std::thread::spawn(move || {
                    for _ in 0..600 {
                        std::thread::sleep(Duration::from_millis(100));
                        if address(&waiting).is_some() {
                            WAITING.store(false, Ordering::Relaxed);
                            show(&waiting, &position);
                            return;
                        }
                    }
                    WAITING.store(false, Ordering::Relaxed);
                    crate::note("the companion stayed hidden because the engine never answered");
                });
            }
            return;
        };
        match Url::parse(&format!("http://127.0.0.1:{port}/companion#t={token}")) {
            Ok(url) => {
                if let Err(error) = window.navigate(url) {
                    crate::note(&format!("cannot open the companion: {error}"));
                    return;
                }
            }
            Err(error) => {
                crate::note(&format!("cannot build the companion address: {error}"));
                return;
            }
        }
    }
    place(handle, &window, position, OPEN.load(Ordering::Relaxed));
    if loaded {
        let _ = window.eval("window.dictateCompanionRefresh && window.dictateCompanionRefresh()");
    }
    #[cfg(windows)]
    let raw = window.hwnd().ok().map(|handle| handle.0 as usize);
    #[cfg(windows)]
    if let Some(raw) = raw {
        dictate_core::focus::no_activate(raw, true);
    }
    let _ = window.set_ignore_cursor_events(true);
    if window.show().is_err() {
        crate::note("the companion did not appear");
    }
    #[cfg(windows)]
    if let Some(raw) = raw {
        dictate_core::focus::reveal(raw);
    }
    notify_hub(handle, true);
}

fn notify_hub(handle: &AppHandle, on: bool) {
    if let Some(main) = handle.get_webview_window("main") {
        let _ = main.eval(format!(
            "window.dictateCompanionSync && window.dictateCompanionSync({on})"
        ));
    }
}

pub fn fit(handle: &AppHandle, open: bool) {
    OPEN.store(open, Ordering::Relaxed);
    let Some(window) = handle.get_webview_window(COMPANION) else {
        return;
    };
    let position = POSITION
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .unwrap_or_else(|| "center".to_string());
    place(handle, &window, &position, open);
}

fn place(handle: &AppHandle, window: &tauri::WebviewWindow, position: &str, open: bool) {
    let Some(monitor) = handle
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| {
            window
                .cursor_position()
                .ok()
                .and_then(|cursor| window.monitor_from_point(cursor.x, cursor.y).ok().flatten())
        })
    else {
        return;
    };
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let logical = if open {
        COMPANION_OPEN
    } else {
        COMPANION_CLOSED
    };
    let _ = window.set_size(LogicalSize::new(logical.0, logical.1));
    let window_width = (logical.0 * scale).round() as i32;
    let width = area.size.width as i32;
    let gap = (16.0 * scale).round() as i32;
    let top = (12.0 * scale).round() as i32;
    let x = match position {
        "left" => area.position.x + gap,
        "right" => area.position.x + width - window_width - gap,
        _ => area.position.x + (width - window_width) / 2,
    };
    let y = area.position.y + top;
    let _ = window.set_position(PhysicalPosition::new(
        x.clamp(
            area.position.x,
            (area.position.x + width - window_width).max(area.position.x),
        ),
        y,
    ));
}

pub fn visible(handle: &AppHandle) -> bool {
    handle
        .get_webview_window(COMPANION)
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false)
}

pub fn stop(handle: &AppHandle) {
    if let Some(window) = handle.get_webview_window(COMPANION) {
        if window.url().is_ok_and(|url| url.path() == "/companion") {
            let _ = window.eval("window.dictateCompanionHalt && window.dictateCompanionHalt()");
        }
    }
}

pub fn hide(handle: &AppHandle) {
    OPEN.store(false, Ordering::Relaxed);
    if let Some(window) = handle.get_webview_window(COMPANION) {
        let _ = window.eval("window.dictateCompanionStop && window.dictateCompanionStop()");
        let _ = window.hide();
    }
    crate::overlay::hide_cursor(handle);
    notify_hub(handle, false);
}
