// SPDX-License-Identifier: AGPL-3.0-only
use super::{copy_recovery, settings, tell, AppHandle, Manager, Shortcut, ISLAND};

#[cfg(windows)]
static RECORDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
static ISLAND_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
pub fn set_recording(on: bool) {
    use std::sync::atomic::Ordering;
    ISLAND_ACTIVE.store(on, Ordering::Relaxed);
    if !on {
        RECORDING.store(false, Ordering::Relaxed);
    }
}

#[cfg(not(windows))]
pub fn set_recording(_on: bool) {}

#[cfg(windows)]
fn off_shortcut() -> Shortcut {
    Shortcut {
        modifiers: 0,
        key: 0,
    }
}

#[cfg(windows)]
fn same_shortcut(left: Shortcut, right: Shortcut) -> bool {
    left.key != 0 && left.key == right.key && left.modifiers == right.modifiers
}

#[cfg(windows)]
fn optional_shortcut(label: &str, text: &str, fallback: &str) -> Shortcut {
    match Shortcut::parse(text) {
        Ok(shortcut) => shortcut,
        Err(error) => {
            crate::note(&format!(
                "the {label} shortcut {text} is unusable: {error}, so {fallback} is used"
            ));
            Shortcut::parse(fallback).unwrap_or(Shortcut {
                modifiers: dictate_core::shortcut::CONTROL | dictate_core::shortcut::ALT,
                key: 0x44,
            })
        }
    }
}

#[cfg(windows)]
fn settle_shortcut(
    label: &str,
    wanted: Shortcut,
    fallback: &str,
    taken: &mut Vec<Shortcut>,
) -> Shortcut {
    let mut pick = wanted;
    if pick.key == 0 || taken.iter().any(|other| same_shortcut(*other, pick)) {
        let retry = Shortcut::parse(fallback).unwrap_or(off_shortcut());
        if retry.key != 0 && !taken.iter().any(|other| same_shortcut(*other, retry)) {
            crate::note(&format!(
                "the {label} shortcut {} is already used, so {} is used instead",
                wanted.text(),
                retry.text()
            ));
            pick = retry;
        } else {
            crate::note(&format!(
                "the {label} shortcut {} is already used, so it is off until it is changed",
                wanted.text()
            ));
            pick = off_shortcut();
        }
    }
    taken.push(pick);
    pick
}

#[cfg(windows)]
fn copy_shortcut_of(text: &str, taken: &[Shortcut]) -> Option<Shortcut> {
    let wanted = Shortcut::parse(text).ok()?;
    if taken.iter().any(|other| same_shortcut(*other, wanted)) {
        crate::note(&format!(
            "the copy shortcut {} is already used, so it is off until it is changed",
            wanted.text()
        ));
        return None;
    }
    Some(wanted)
}

#[cfg(windows)]
pub fn listen(handle: AppHandle) {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::Mutex;
    use std::time::Duration;
    use std::time::Instant;

    const WH_KEYBOARD_LL: i32 = 13;
    const WM_KEYDOWN: usize = 0x0100;
    const WM_KEYUP: usize = 0x0101;
    const WM_SYSKEYDOWN: usize = 0x0104;
    const WM_SYSKEYUP: usize = 0x0105;
    const VK_SHIFT: i32 = 0x10;
    const VK_CONTROL: i32 = 0x11;
    const VK_MENU: i32 = 0x12;
    const VK_LWIN: i32 = 0x5B;
    const VK_ESCAPE: u32 = 0x1B;
    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_WIN: u32 = 0x0008;
    const HOLD_DEFAULT: u32 = 250;
    const DOUBLE_ESC_MS: u64 = 1000;

    static APP: Mutex<Option<AppHandle>> = Mutex::new(None);
    static KEY: AtomicU32 = AtomicU32::new(0);
    static MODS: AtomicU32 = AtomicU32::new(0);
    static FREE_KEY: AtomicU32 = AtomicU32::new(0);
    static FREE_MODS: AtomicU32 = AtomicU32::new(0);
    static COMMAND_KEY: AtomicU32 = AtomicU32::new(0);
    static COMMAND_MODS: AtomicU32 = AtomicU32::new(0);
    static UNDO_KEY: AtomicU32 = AtomicU32::new(0);
    static UNDO_MODS: AtomicU32 = AtomicU32::new(0);
    static COPY_SHORTCUT: AtomicU32 = AtomicU32::new(0);
    static HELD: AtomicBool = AtomicBool::new(false);
    static ESCAPE_LATCH: AtomicBool = AtomicBool::new(false);
    static ESCAPE_TIME: Mutex<Option<Instant>> = Mutex::new(None);
    static FREE_LATCH: AtomicBool = AtomicBool::new(false);
    static COMMAND_LATCH: AtomicBool = AtomicBool::new(false);
    static UNDO_LATCH: AtomicBool = AtomicBool::new(false);
    static COPY_LATCH: AtomicBool = AtomicBool::new(false);
    static COPY_HELD_KEY: AtomicU32 = AtomicU32::new(0);
    static PRESSED_AT: Mutex<Option<Instant>> = Mutex::new(None);
    static PRESS: AtomicU32 = AtomicU32::new(0);
    static HOLD: AtomicU32 = AtomicU32::new(HOLD_DEFAULT);
    static TAP_RECORDS: AtomicBool = AtomicBool::new(false);

    #[repr(C)]
    struct Key {
        vk: u32,
        scan: u32,
        flags: u32,
        time: u32,
        extra: usize,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Message {
        window: *mut c_void,
        id: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        point: Point,
        private: u32,
    }

    extern "system" {
        fn SetWindowsHookExW(
            id: i32,
            procedure: unsafe extern "system" fn(i32, usize, isize) -> isize,
            instance: *mut c_void,
            thread: u32,
        ) -> *mut c_void;
        fn CallNextHookEx(hook: *mut c_void, code: i32, w_param: usize, l_param: isize) -> isize;
        fn GetAsyncKeyState(key: i32) -> i16;
        fn GetMessageW(message: *mut Message, window: *mut c_void, first: u32, last: u32) -> i32;
        fn TranslateMessage(message: *const Message) -> i32;
        fn DispatchMessageW(message: *const Message) -> isize;
    }

    fn modifiers_held() -> u32 {
        let mut held = 0;
        unsafe {
            if GetAsyncKeyState(VK_CONTROL) < 0 {
                held |= MOD_CONTROL;
            }
            if GetAsyncKeyState(VK_MENU) < 0 {
                held |= MOD_ALT;
            }
            if GetAsyncKeyState(VK_SHIFT) < 0 {
                held |= MOD_SHIFT;
            }
            if GetAsyncKeyState(VK_LWIN) < 0 {
                held |= MOD_WIN;
            }
        }
        held
    }

    fn with_app(run: impl FnOnce(&AppHandle)) {
        if let Some(handle) = APP.lock().ok().and_then(|slot| slot.clone()) {
            run(&handle);
        }
    }

    fn island_visible(handle: &AppHandle) -> bool {
        handle
            .get_webview_window(ISLAND)
            .and_then(|window| window.is_visible().ok())
            .unwrap_or(false)
    }

    fn dismiss_overlay() -> bool {
        let Some(handle) = APP.lock().ok().and_then(|slot| slot.clone()) else {
            return false;
        };
        if !island_visible(&handle) {
            return false;
        }
        tell(&handle, "window.dictateEscape && window.dictateEscape()");
        true
    }

    fn dismiss_murmur() {
        let Some(handle) = APP.lock().ok().and_then(|slot| slot.clone()) else {
            return;
        };
        crate::overlay::clear(&handle, "escape");
        crate::island::dismiss(&handle);
        crate::companion::hide(&handle);
        if let Some((port, token)) = handle
            .try_state::<crate::Address>()
            .and_then(|address| address.0.lock().ok().and_then(|slot| slot.clone()))
        {
            let _ = crate::post(port, &token, "/agent/stop");
        }
    }

    fn companion_visible_now() -> bool {
        APP.lock()
            .ok()
            .and_then(|slot| slot.clone())
            .is_some_and(|handle| crate::companion::visible(&handle))
    }

    fn task_acting_now() -> bool {
        let Some(handle) = APP.lock().ok().and_then(|slot| slot.clone()) else {
            return false;
        };
        let Some((port, token)) = handle
            .try_state::<crate::Address>()
            .and_then(|address| address.0.lock().ok().and_then(|slot| slot.clone()))
        else {
            return false;
        };
        crate::input_watch::agent_acting(port, &token)
    }

    #[cfg(windows)]
    fn remember_target(handle: &AppHandle) {
        let address = handle
            .try_state::<crate::Address>()
            .and_then(|address| address.0.lock().ok().and_then(|slot| slot.clone()));
        if let Some((port, token)) = address {
            let _ = crate::post(port, &token, "/dictate/begin");
        }
    }

    fn open(handle: &AppHandle, script: &'static str) {
        let handle = handle.clone();
        std::thread::spawn(move || {
            remember_target(&handle);
            let show = |target: &AppHandle| crate::island::present(target, script);
            show(&handle);
        });
    }

    #[cfg(windows)]
    fn hold(handle: &AppHandle, press: u32) {
        let handle = handle.clone();
        std::thread::spawn(move || {
            let current = || PRESS.load(Ordering::Relaxed) == press;
            let still_down = || current() && PRESSED_AT.lock().is_ok_and(|slot| slot.is_some());
            if !current() {
                return;
            }
            let hold_ms = u128::from(HOLD.load(Ordering::Relaxed));
            loop {
                let elapsed = PRESSED_AT
                    .lock()
                    .ok()
                    .and_then(|slot| *slot)
                    .map_or(hold_ms, |start| start.elapsed().as_millis());
                if elapsed >= hold_ms {
                    break;
                }
                if !still_down() {
                    if !recording() {
                        crate::fit_island(&handle, crate::ISLAND_OPTIONS);
                        crate::island::present(
                            &handle,
                            "window.dictateReady && window.dictateReady()",
                        );
                    }
                    return;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            if !current() || RECORDING.swap(true, Ordering::Relaxed) {
                return;
            }
            if !still_down() {
                RECORDING.store(false, Ordering::Relaxed);
                return;
            }
            crate::fit_island(&handle, crate::ISLAND_LIVE);
            crate::island::present(&handle, "window.dictateBegin && window.dictateBegin()");
        });
    }

    #[cfg(windows)]
    fn tap_start() {
        if RECORDING.swap(true, Ordering::Relaxed) {
            return;
        }
        if let Ok(mut slot) = PRESSED_AT.lock() {
            *slot = None;
        }
        with_app(|handle| {
            let handle = handle.clone();
            std::thread::spawn(move || {
                remember_target(&handle);
                crate::fit_island(&handle, crate::ISLAND_LIVE);
                crate::island::present(&handle, "window.dictateBegin && window.dictateBegin()");
            });
        });
    }

    #[cfg(windows)]
    fn armed() {
        if !settings::load().dictation_enabled {
            crate::note("the dictation shortcut is on hold because dictation is off");
            return;
        }
        let press = PRESS.fetch_add(1, Ordering::Relaxed) + 1;
        if let Ok(mut slot) = PRESSED_AT.lock() {
            *slot = Some(Instant::now());
        }
        with_app(|handle| {
            let handle = handle.clone();
            std::thread::spawn(move || {
                remember_target(&handle);
                crate::fit_island(&handle, crate::ISLAND_OPTIONS);
                crate::island::present(&handle, "window.dictatePeek && window.dictatePeek()");
                hold(&handle, press);
            });
        });
    }

    fn hands_free() {
        with_app(|handle| {
            if island_visible(handle) {
                tell(
                    handle,
                    "window.dictateHandsFree && window.dictateHandsFree()",
                );
            } else {
                open(
                    handle,
                    "window.dictateHandsFree && window.dictateHandsFree()",
                );
            }
        });
    }

    fn command() {
        with_app(|handle| {
            let handle = handle.clone();
            std::thread::spawn(move || {
                remember_target(&handle);
                crate::companion::command(&handle);
            });
        });
    }

    fn undo() {
        with_app(|handle| {
            let handle = handle.clone();
            std::thread::spawn(move || crate::undo_last(&handle));
        });
    }

    fn recording() -> bool {
        RECORDING.load(Ordering::Relaxed) || ISLAND_ACTIVE.load(Ordering::Relaxed)
    }

    fn key_up() {
        if let Ok(mut slot) = PRESSED_AT.lock() {
            *slot = None;
        }
        with_app(|handle| {
            if RECORDING.swap(false, Ordering::Relaxed)
                || ISLAND_ACTIVE.swap(false, Ordering::Relaxed)
            {
                crate::fit_island(handle, crate::ISLAND_OPTIONS);
                tell(handle, "window.dictateStop && window.dictateStop()");
            } else {
                tell(handle, "window.dictateReady && window.dictateReady()");
            }
        });
    }

    unsafe extern "system" fn callback(code: i32, w_param: usize, l_param: isize) -> isize {
        if code >= 0 && l_param != 0 {
            let entry = &*(l_param as *const Key);
            let pressed = w_param == WM_KEYDOWN || w_param == WM_SYSKEYDOWN;
            let released = w_param == WM_KEYUP || w_param == WM_SYSKEYUP;
            if entry.vk == VK_ESCAPE {
                if pressed {
                    if ESCAPE_LATCH.load(Ordering::Relaxed) {
                        return 1;
                    }
                    let now = Instant::now();
                    let mut repeated = false;
                    if let Ok(mut slot) = ESCAPE_TIME.lock() {
                        repeated = slot.is_some_and(|at| {
                            now.duration_since(at) <= Duration::from_millis(DOUBLE_ESC_MS)
                        });
                        *slot = if repeated { None } else { Some(now) };
                    }
                    let companion = companion_visible_now();
                    if repeated {
                        dismiss_murmur();
                        ESCAPE_LATCH.store(true, Ordering::Relaxed);
                        return 1;
                    }
                    if escape_clears_overlay(crate::overlay::active_scene(), task_acting_now()) {
                        let cleared =
                            APP.lock()
                                .ok()
                                .and_then(|slot| slot.clone())
                                .is_some_and(|handle| {
                                    crate::overlay::clear(&handle, "escape");
                                    true
                                });
                        if cleared {
                            ESCAPE_LATCH.store(true, Ordering::Relaxed);
                            return 1;
                        }
                    }
                    if dismiss_overlay() {
                        ESCAPE_LATCH.store(true, Ordering::Relaxed);
                        return 1;
                    }
                    if companion {
                        ESCAPE_LATCH.store(true, Ordering::Relaxed);
                        return 1;
                    }
                } else if released && ESCAPE_LATCH.swap(false, Ordering::Relaxed) {
                    return 1;
                }
            }
            if released {
                if entry.vk == FREE_KEY.load(Ordering::Relaxed) {
                    FREE_LATCH.store(false, Ordering::Relaxed);
                }
                if entry.vk == COMMAND_KEY.load(Ordering::Relaxed) {
                    COMMAND_LATCH.store(false, Ordering::Relaxed);
                }
                if entry.vk == UNDO_KEY.load(Ordering::Relaxed) {
                    UNDO_LATCH.store(false, Ordering::Relaxed);
                }
                if entry.vk == COPY_HELD_KEY.load(Ordering::Relaxed)
                    && COPY_LATCH.swap(false, Ordering::Relaxed)
                {
                    COPY_HELD_KEY.store(0, Ordering::Relaxed);
                    return 1;
                }
            }
            if pressed
                && COPY_LATCH.load(Ordering::Relaxed)
                && entry.vk == COPY_HELD_KEY.load(Ordering::Relaxed)
            {
                return 1;
            }
            if pressed || released {
                let held = modifiers_held();
                let copy = COPY_SHORTCUT.load(Ordering::Relaxed);
                let matches = |key: u32, modifiers: u32| {
                    dictate_core::hotkey::matches(entry.vk, held, key, modifiers)
                };
                if released
                    && HELD.load(Ordering::Relaxed)
                    && dictate_core::hotkey::ends_hold(
                        entry.vk,
                        KEY.load(Ordering::Relaxed),
                        MODS.load(Ordering::Relaxed),
                    )
                {
                    HELD.store(false, Ordering::Relaxed);
                    let elapsed = PRESSED_AT
                        .lock()
                        .ok()
                        .and_then(|slot| *slot)
                        .map_or(u64::MAX, |start| start.elapsed().as_millis() as u64);
                    if TAP_RECORDS.load(Ordering::Relaxed)
                        && !recording()
                        && dictate_core::hotkey::tap_keeps(elapsed, HOLD.load(Ordering::Relaxed))
                    {
                        tap_start();
                    } else {
                        key_up();
                    }
                } else if matches(KEY.load(Ordering::Relaxed), MODS.load(Ordering::Relaxed)) {
                    if pressed && !HELD.load(Ordering::Relaxed) {
                        if recording() {
                            key_up();
                        } else {
                            HELD.store(true, Ordering::Relaxed);
                            armed();
                        }
                    } else if released && HELD.swap(false, Ordering::Relaxed) {
                        key_up();
                    }
                } else if matches(
                    FREE_KEY.load(Ordering::Relaxed),
                    FREE_MODS.load(Ordering::Relaxed),
                ) {
                    if pressed && !FREE_LATCH.swap(true, Ordering::Relaxed) {
                        hands_free();
                    } else if released {
                        FREE_LATCH.store(false, Ordering::Relaxed);
                    }
                } else if matches(
                    COMMAND_KEY.load(Ordering::Relaxed),
                    COMMAND_MODS.load(Ordering::Relaxed),
                ) {
                    if pressed && !COMMAND_LATCH.swap(true, Ordering::Relaxed) {
                        command();
                    } else if released {
                        COMMAND_LATCH.store(false, Ordering::Relaxed);
                    }
                } else if matches(
                    UNDO_KEY.load(Ordering::Relaxed),
                    UNDO_MODS.load(Ordering::Relaxed),
                ) {
                    if pressed && !UNDO_LATCH.swap(true, Ordering::Relaxed) {
                        undo();
                    } else if released {
                        UNDO_LATCH.store(false, Ordering::Relaxed);
                    }
                } else if matches(copy & 0xffff, copy >> 16)
                    && pressed
                    && !COPY_LATCH.swap(true, Ordering::Relaxed)
                {
                    COPY_HELD_KEY.store(entry.vk, Ordering::Relaxed);
                    with_app(|handle| {
                        let handle = handle.clone();
                        std::thread::spawn(move || copy_recovery(&handle));
                    });
                    return 1;
                }
            }
        }
        CallNextHookEx(std::ptr::null_mut(), code, w_param, l_param)
    }

    let stored = settings::load();
    let shortcut = match Shortcut::parse(&stored.shortcut) {
        Ok(shortcut) => shortcut,
        Err(error) => {
            crate::note(&format!(
                "the dictation shortcut {} is unusable: {error}",
                stored.shortcut
            ));
            return;
        }
    };
    let mut taken = vec![shortcut];
    let free = settle_shortcut(
        "hands free",
        optional_shortcut(
            "hands free",
            &stored.hands_free,
            dictate_core::shortcut::HANDS_FREE,
        ),
        dictate_core::shortcut::HANDS_FREE,
        &mut taken,
    );
    let undo = settle_shortcut(
        "undo",
        optional_shortcut("undo", &stored.undo, dictate_core::shortcut::UNDO),
        dictate_core::shortcut::UNDO,
        &mut taken,
    );
    let command = settle_shortcut(
        "command",
        optional_shortcut("command", &stored.command, dictate_core::shortcut::COMMAND),
        dictate_core::shortcut::COMMAND,
        &mut taken,
    );
    let copy = copy_shortcut_of(&stored.copy_shortcut, &taken);
    COPY_SHORTCUT.store(
        copy.map_or(0, |key| key.key | (key.modifiers << 16)),
        Ordering::Relaxed,
    );
    KEY.store(shortcut.key, Ordering::Relaxed);
    MODS.store(shortcut.modifiers, Ordering::Relaxed);
    HOLD.store(
        if stored.hold_threshold_ms == 0 {
            HOLD_DEFAULT
        } else {
            stored.hold_threshold_ms
        },
        Ordering::Relaxed,
    );
    TAP_RECORDS.store(stored.tap_records, Ordering::Relaxed);
    FREE_KEY.store(free.key, Ordering::Relaxed);
    FREE_MODS.store(free.modifiers, Ordering::Relaxed);
    COMMAND_KEY.store(command.key, Ordering::Relaxed);
    COMMAND_MODS.store(command.modifiers, Ordering::Relaxed);
    UNDO_KEY.store(undo.key, Ordering::Relaxed);
    UNDO_MODS.store(undo.modifiers, Ordering::Relaxed);
    std::thread::spawn(move || {
        let text_of = |key: Shortcut| {
            if key.key == 0 {
                "off".to_string()
            } else {
                key.text()
            }
        };
        let mut seen = (
            stored.shortcut.clone(),
            stored.hands_free.clone(),
            stored.undo.clone(),
            stored.copy_shortcut.clone(),
            stored.command.clone(),
        );
        let mut seen_hold = (stored.hold_threshold_ms, stored.tap_records);
        loop {
            std::thread::sleep(Duration::from_millis(2000));
            let latest = settings::load();
            let now = (
                latest.shortcut.clone(),
                latest.hands_free.clone(),
                latest.undo.clone(),
                latest.copy_shortcut.clone(),
                latest.command.clone(),
            );
            let now_hold = (latest.hold_threshold_ms, latest.tap_records);
            if now == seen && now_hold == seen_hold {
                continue;
            }
            seen = now;
            seen_hold = now_hold;
            HOLD.store(
                if latest.hold_threshold_ms == 0 {
                    HOLD_DEFAULT
                } else {
                    latest.hold_threshold_ms
                },
                Ordering::Relaxed,
            );
            TAP_RECORDS.store(latest.tap_records, Ordering::Relaxed);
            let Ok(dictation) = Shortcut::parse(&latest.shortcut) else {
                continue;
            };
            let mut taken = vec![dictation];
            let free = settle_shortcut(
                "hands free",
                optional_shortcut(
                    "hands free",
                    &latest.hands_free,
                    dictate_core::shortcut::HANDS_FREE,
                ),
                dictate_core::shortcut::HANDS_FREE,
                &mut taken,
            );
            let undo = settle_shortcut(
                "undo",
                optional_shortcut("undo", &latest.undo, dictate_core::shortcut::UNDO),
                dictate_core::shortcut::UNDO,
                &mut taken,
            );
            let command = settle_shortcut(
                "command",
                optional_shortcut("command", &latest.command, dictate_core::shortcut::COMMAND),
                dictate_core::shortcut::COMMAND,
                &mut taken,
            );
            let copy = copy_shortcut_of(&latest.copy_shortcut, &taken);
            COPY_SHORTCUT.store(
                copy.map_or(0, |key| key.key | (key.modifiers << 16)),
                Ordering::Relaxed,
            );
            KEY.store(dictation.key, Ordering::Relaxed);
            MODS.store(dictation.modifiers, Ordering::Relaxed);
            FREE_KEY.store(free.key, Ordering::Relaxed);
            FREE_MODS.store(free.modifiers, Ordering::Relaxed);
            COMMAND_KEY.store(command.key, Ordering::Relaxed);
            COMMAND_MODS.store(command.modifiers, Ordering::Relaxed);
            UNDO_KEY.store(undo.key, Ordering::Relaxed);
            UNDO_MODS.store(undo.modifiers, Ordering::Relaxed);
            crate::note(&format!(
                "the shortcuts changed: {} dictates, {} stays listening, {} runs a command, {} undoes the last dictation",
                latest.shortcut,
                text_of(free),
                text_of(command),
                text_of(undo)
            ));
        }
    });
    if let Ok(mut slot) = APP.lock() {
        *slot = Some(handle);
    }

    std::thread::spawn(move || unsafe {
        if SetWindowsHookExW(WH_KEYBOARD_LL, callback, std::ptr::null_mut(), 0).is_null() {
            crate::note("the keyboard hook did not install, so push to talk is unavailable");
            return;
        }
        crate::note(&format!(
            "shortcuts listening: {} opens the panel on a tap and records while held, {} stays listening, {} runs a command, {} undoes the last dictation",
            shortcut.text(),
            free.text(),
            command.text(),
            undo.text()
        ));
        let mut message: Message = std::mem::zeroed();
        while GetMessageW(&raw mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&raw const message);
            DispatchMessageW(&raw const message);
        }
    });
}

#[cfg(windows)]
fn escape_clears_overlay(active_overlay: bool, acting: bool) -> bool {
    active_overlay && !acting
}

#[cfg(all(test, windows))]
mod tests {
    use super::escape_clears_overlay;

    #[test]
    fn one_escape_clears_an_idle_overlay_but_not_while_acting() {
        assert!(escape_clears_overlay(true, false));
        assert!(!escape_clears_overlay(true, true));
        assert!(!escape_clears_overlay(false, false));
    }
}
