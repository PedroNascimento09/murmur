// SPDX-License-Identifier: AGPL-3.0-only
use dictate_core::settings;
#[cfg(windows)]
use dictate_core::shortcut::Shortcut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, Url, WebviewWindow};

#[cfg(windows)]
mod listen;
#[cfg(windows)]
pub use listen::listen;

pub const ISLAND: &str = "island";
static WAITING: AtomicBool = AtomicBool::new(false);
static PREVIOUS: Mutex<Option<usize>> = Mutex::new(None);

struct Load {
    loading: bool,
    pending: Option<&'static str>,
}

static LOAD: Mutex<Load> = Mutex::new(Load {
    loading: false,
    pending: None,
});

fn loaded(window: &WebviewWindow) -> bool {
    window.url().is_ok_and(|url| url.path() == "/island")
}

fn address(handle: &AppHandle) -> Option<(u16, String)> {
    handle
        .try_state::<crate::Address>()
        .and_then(|address| address.0.lock().ok().and_then(|slot| slot.clone()))
}

pub fn show(handle: &AppHandle) {
    reveal(handle, "window.dictateReady && window.dictateReady()");
}

pub fn start(handle: &AppHandle) {
    reveal(handle, "window.dictateBegin && window.dictateBegin()");
}

pub fn present(handle: &AppHandle, follow: &'static str) {
    reveal(handle, follow);
}

fn reveal(handle: &AppHandle, follow: &'static str) {
    let Some(window) = handle.get_webview_window(ISLAND) else {
        return;
    };
    let is_loaded = loaded(&window);
    let loading = LOAD.lock().is_ok_and(|load| load.loading);
    if !is_loaded && !loading {
        let Some((port, token)) = address(handle) else {
            if !WAITING.swap(true, Ordering::Relaxed) {
                crate::note("the dictation island is waiting for the engine");
                let waiting = handle.clone();
                std::thread::spawn(move || {
                    for _ in 0..600 {
                        std::thread::sleep(Duration::from_millis(100));
                        if address(&waiting).is_some() {
                            WAITING.store(false, Ordering::Relaxed);
                            reveal(&waiting, follow);
                            return;
                        }
                    }
                    WAITING.store(false, Ordering::Relaxed);
                    crate::note(
                        "the dictation island stayed hidden because the engine never answered",
                    );
                });
            }
            return;
        };
        match Url::parse(&format!("http://127.0.0.1:{port}/island#t={token}")) {
            Ok(url) => {
                if let Ok(mut load) = LOAD.lock() {
                    load.loading = true;
                    load.pending = Some(follow);
                }
                if let Err(error) = window.navigate(url) {
                    if let Ok(mut load) = LOAD.lock() {
                        load.loading = false;
                        load.pending = None;
                    }
                    crate::note(&format!("cannot open the dictation island: {error}"));
                    return;
                }
                let waiting = handle.clone();
                std::thread::spawn(move || {
                    for _ in 0..100 {
                        std::thread::sleep(Duration::from_millis(100));
                        let Some(window) = waiting.get_webview_window(ISLAND) else {
                            break;
                        };
                        if !loaded(&window) {
                            continue;
                        }
                        let script = match LOAD.lock() {
                            Ok(mut load) => {
                                load.loading = false;
                                load.pending.take().unwrap_or(follow)
                            }
                            Err(_) => follow,
                        };
                        reveal(&waiting, script);
                        return;
                    }
                    if let Ok(mut load) = LOAD.lock() {
                        load.loading = false;
                        load.pending = None;
                    }
                });
            }
            Err(error) => {
                crate::note(&format!("cannot build the island address: {error}"));
            }
        }
        return;
    }
    let waiting = LOAD.lock().is_ok_and(|mut load| {
        if load.loading {
            load.pending = Some(follow);
            true
        } else {
            false
        }
    });
    if waiting || !is_loaded {
        return;
    }
    if !window.is_visible().unwrap_or(false) {
        crate::place(&window);
        crate::theme::apply(handle);
        let target = if follow.contains("dictateReady") || follow.contains("dictatePeek") {
            crate::ISLAND_OPTIONS
        } else {
            crate::ISLAND_LIVE
        };
        crate::fit_island(handle, target);
    } else if follow.contains("dictateReady") {
        crate::fit_island(handle, crate::ISLAND_OPTIONS);
    }
    #[cfg(windows)]
    let raw = window.hwnd().ok().map(|handle| handle.0 as usize);
    #[cfg(windows)]
    if let Some(raw) = raw {
        dictate_core::focus::no_activate(raw, true);
    }
    let _ = window.set_ignore_cursor_events(true);
    if window.show().is_err() {
        crate::note("the dictation island did not appear");
    }
    #[cfg(windows)]
    if let Some(raw) = raw {
        dictate_core::focus::reveal(raw);
    }
    if !follow.is_empty() {
        tell(handle, follow);
    }
}

#[tauri::command]
pub fn island_focus(handle: AppHandle, on: bool, recording: Option<bool>) {
    if let Some(recording) = recording {
        listen::set_recording(recording);
    }
    let Some(window) = handle.get_webview_window(ISLAND) else {
        return;
    };
    if on {
        if let Some(field) = dictate_core::focus::foreground() {
            if let Ok(mut slot) = PREVIOUS.lock() {
                if slot.is_none() {
                    *slot = Some(field);
                }
            }
        }
    }
    #[cfg(windows)]
    if let Ok(raw) = window.hwnd() {
        dictate_core::focus::no_activate(raw.0 as usize, !on);
    }
    if on {
        let _ = window.set_focus();
    } else if let Some(previous) = PREVIOUS.lock().ok().and_then(|mut slot| slot.take()) {
        dictate_core::focus::give_back(previous);
    }
}

pub fn hide(handle: &AppHandle) {
    let Some(window) = handle.get_webview_window(ISLAND) else {
        return;
    };
    let _ = window.hide();
}

pub fn dismiss(handle: &AppHandle) {
    tell(handle, "window.dictateDismiss && window.dictateDismiss()");
    hide(handle);
}

pub fn copy_recovery(handle: &AppHandle) {
    present(
        handle,
        "window.dictateCopyRecovery && window.dictateCopyRecovery()",
    );
}

fn tell(handle: &AppHandle, script: &'static str) {
    let Some(window) = handle.get_webview_window(ISLAND) else {
        return;
    };
    if let Ok(mut load) = LOAD.lock() {
        if load.loading {
            load.pending = Some(script);
            return;
        }
    }
    if loaded(&window) {
        let name = script
            .strip_prefix("window.")
            .and_then(|rest| {
                rest.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .next()
            })
            .unwrap_or("");
        if name.is_empty() {
            let _ = window.eval(script);
        } else {
            // The page can report its URL before the script has run. Wait for the
            // entry point so a tap or a hold never gets lost.
            let retry = format!(
                "(function(){{var n=0;function c(){{if(typeof window.{name}===\"function\"){{{script}}}else if(n++<100){{setTimeout(c,50);}}}}c();}})()"
            );
            let _ = window.eval(retry);
        }
    }
}

#[cfg(not(windows))]
pub fn listen(_handle: AppHandle) {
    let stored = settings::load();
    crate::note(&format!(
        "the global shortcuts ({} to dictate, {} for hands free, {} to undo the last dictation) are windows only for now",
        stored.shortcut, stored.hands_free, stored.undo
    ));
}

#[cfg(test)]
mod bridge_tests {
    #[test]
    fn shortcut_modifiers_match_exactly_and_releases_reset_latches() {
        let hook = include_str!("island.rs");
        assert!(hook.contains("dictate_core::hotkey::matches(entry.vk, held, key, modifiers)"));
        assert!(hook.contains("if entry.vk == FREE_KEY.load(Ordering::Relaxed)"));
        assert!(hook.contains("FREE_LATCH.store(false, Ordering::Relaxed)"));
    }

    #[test]
    fn the_island_is_revealed_without_activating() {
        let island = include_str!("island.rs");
        assert!(
            island.contains("dictate_core::focus::reveal(raw)"),
            "the island is shown through an activating call"
        );
        assert!(
            island.contains("dictate_core::focus::no_activate(raw, true)"),
            "the island is not marked as non activating before it appears"
        );
        let hook = include_str!("island/listen.rs");
        let start = hook.find("fn open(").expect("there is no open hook");
        let end = hook
            .find("fn hands_free()")
            .expect("there is no hands free hook");
        let body = &hook[start..end];
        let shown = body
            .find("show(&handle);")
            .expect("the open hook never shows the island");
        let remembered = body
            .find("remember_target(&handle);")
            .expect("the open hook never remembers the target");
        assert!(
            remembered < shown,
            "the island is revealed before the target is captured, so it writes into itself"
        );
    }

    #[test]
    fn a_held_shortcut_never_takes_focus_before_recording() {
        let hook = include_str!("island/listen.rs");
        let start = hook.find("fn armed()").expect("there is no armed hook");
        let end = hook
            .find("fn hands_free()")
            .expect("there is no hands free hook");
        let body = &hook[start..end];
        assert!(
            body.contains("window.dictatePeek && window.dictatePeek()"),
            "the first press takes focus before the shortcut is known to be a tap"
        );
        let web = include_str!("../../dictate-cli/web/src/parts/island.js");
        assert!(web.contains("window.dictatePeek"));
        assert!(web.contains(
            "islandFocus(phase === \"options\" && !islandPeek, phase === \"listening\")"
        ));
    }

    #[test]
    fn a_hold_begins_without_showing_the_options() {
        let hook = include_str!("island/listen.rs");
        let start = hook.find("fn hold(").expect("there is no hold thread");
        let end = hook.find("fn tap_start()").expect("there is no tap start");
        let body = &hook[start..end];
        assert!(
            !body.contains("dictateArm && window.dictateArm"),
            "a hold shows the options menu before it listens"
        );
        assert!(
            body.contains("dictateBegin && window.dictateBegin"),
            "a hold never begins a dictation"
        );
        assert!(
            body.contains("dictateReady && window.dictateReady"),
            "a tap never reaches the options menu"
        );
    }

    #[test]
    fn the_recording_key_starts_without_a_visible_wait() {
        let hook = include_str!("island/listen.rs");
        let line = hook
            .lines()
            .find(|line| line.contains("const HOLD_DEFAULT"))
            .expect("the hold threshold moved");
        assert!(
            line.contains("250"),
            "a tap and a hold are told apart after too long: {line}"
        );
        assert!(
            hook.contains("HOLD.store("),
            "the threshold from the settings never reaches the hook"
        );
    }

    #[test]
    fn a_tap_can_keep_recording_until_the_next_press() {
        let hook = include_str!("island.rs");
        assert!(
            hook.contains("dictate_core::hotkey::tap_keeps("),
            "a short press can never keep recording"
        );
        assert!(
            hook.contains("fn tap_start()"),
            "a tap has no way to start a dictation"
        );
    }

    #[test]
    fn a_press_while_recording_stops_through_key_up() {
        let hook = include_str!("island/listen.rs");
        let start = hook
            .find("} else if matches(KEY.load(Ordering::Relaxed), MODS.load(Ordering::Relaxed))")
            .expect("there is no dictation shortcut press");
        let end = start
            + hook[start..]
                .find("FREE_KEY.load")
                .expect("there is no hands free key");
        let body = &hook[start..end];
        assert!(
            body.contains("if recording() {\n                            key_up();"),
            "a press while recording does not stop it"
        );
        assert!(
            !body.contains("RECORDING.store(false"),
            "the recording state is cleared before key_up can see it"
        );
        assert!(
            hook.contains("ISLAND_ACTIVE.swap(false"),
            "a recording started in the app cannot be stopped by the shortcut"
        );
    }

    #[test]
    fn the_island_is_placed_before_it_is_shown() {
        let hook = include_str!("island.rs");
        let start = hook.find("fn reveal(").expect("there is no show");
        let end = hook.find("pub fn hide(").expect("there is no hide");
        let body = &hook[start..end];
        let placed = body
            .find("crate::place(&window);")
            .expect("show never places the island");
        let shown = body
            .find("window.show()")
            .expect("show never shows the island");
        assert!(placed < shown, "the island is shown before it is placed");
    }

    #[test]
    fn a_visible_island_is_not_repositioned() {
        let hook = include_str!("island.rs");
        let start = hook.find("fn reveal(").expect("there is no show");
        let end = hook.find("pub fn hide(").expect("there is no hide");
        let body = &hook[start..end];
        assert!(body.contains("if !window.is_visible().unwrap_or(false)"));
    }

    #[test]
    fn a_command_waits_until_the_island_page_is_ready() {
        let hook = include_str!("island.rs");
        assert!(
            hook.contains("typeof window.{name}"),
            "the island command runs before the page defines its entry point"
        );
        assert!(
            hook.contains("n++<100"),
            "the island command is not retried"
        );
    }

    #[test]
    fn escape_dismisses_the_overlay_from_the_keyboard_hook() {
        let hook = include_str!("island.rs");
        let start = hook.find("VK_ESCAPE").expect("escape has no key code");
        let call = hook
            .find("window.dictateEscape && window.dictateEscape()")
            .expect("the hook never dismisses the overlay");
        assert!(
            start < call,
            "escape is read after the hook has already returned"
        );
    }

    #[test]
    fn a_double_escape_hides_murmur_from_anywhere() {
        let hook = include_str!("island/listen.rs");
        assert!(hook.contains("const DOUBLE_ESC_MS: u64 = 1000"));
        assert!(hook.contains("fn dismiss_murmur()"));
        assert!(hook.contains("crate::island::dismiss(&handle)"));
        assert!(hook.contains("crate::companion::hide(&handle)"));
        assert!(hook.contains("/agent/stop"));
        let island = include_str!("island.rs");
        assert!(island.contains("window.dictateDismiss && window.dictateDismiss()"));
    }

    #[test]
    fn the_murmur_shortcut_targets_the_companion_and_never_the_island() {
        let hook = include_str!("island/listen.rs");
        let start = hook.find("fn command()").expect("there is no command");
        let end = hook.find("fn undo()").expect("there is no undo");
        let body = &hook[start..end];
        assert!(body.contains("crate::companion"));
        assert!(!body.contains("island::present"));
        assert!(!body.contains("toggle"));
        assert!(hook.contains("companion_visible_now"));
        let companion = include_str!("companion.rs");
        assert!(companion.contains("window.dictateCompanionListen"));
        assert!(companion.contains("window.dictateCompanionStop"));
        assert!(!companion.contains("dictateCompanionToggle"));
    }
}
