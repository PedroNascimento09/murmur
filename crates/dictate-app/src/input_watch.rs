// SPDX-License-Identifier: AGPL-3.0-only
use tauri::AppHandle;

const MOVE_PIXELS: i64 = 6;
const WHEEL_STEP: i32 = 240;
const LLKHF_INJECTED: u32 = 0x10;
const LLMHF_INJECTED: u32 = 0x01;
const LLMHF_LOWER_ILI: u32 = 0x02;

fn ignores_pointer_drift(tolerance: &str) -> bool {
    tolerance.trim().eq_ignore_ascii_case("assistive")
}

fn moved_enough(dx: i32, dy: i32) -> bool {
    let dx = i64::from(dx);
    let dy = i64::from(dy);
    dx * dx + dy * dy >= MOVE_PIXELS * MOVE_PIXELS
}

fn wheel_significant(total: i32) -> bool {
    total.abs() >= WHEEL_STEP
}

fn key_injected(flags: u32) -> bool {
    flags & LLKHF_INJECTED != 0
}

fn mouse_injected(flags: u32) -> bool {
    flags & (LLMHF_INJECTED | LLMHF_LOWER_ILI) != 0
}

fn phase_is_acting(state: &str) -> bool {
    state.contains("\"phase\":\"acting\"")
}

fn modifier_key(vk: u32) -> bool {
    matches!(vk, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

fn murmur_shortcut(vk: u32, ctrl: bool, alt: bool) -> bool {
    ctrl && alt && matches!(vk, 0x44 | 0x4D | 0x55)
}

fn panic_shortcut_matches(
    vk: u32,
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
    configured: &str,
) -> bool {
    let Ok(Some(shortcut)) = dictate_core::Shortcut::optional(configured) else {
        return false;
    };
    let mut held = 0u32;
    if ctrl {
        held |= dictate_core::shortcut::CONTROL;
    }
    if alt {
        held |= dictate_core::shortcut::ALT;
    }
    if shift {
        held |= dictate_core::shortcut::SHIFT;
    }
    if win {
        held |= dictate_core::shortcut::WIN;
    }
    vk == shortcut.key && held == shortcut.modifiers
}

const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
const WTS_SESSION_LOCK: usize = 0x7;
const WTS_SESSION_LOGOFF: usize = 0x6;

fn session_change_stops(message: u32, w_param: usize) -> bool {
    message == WM_WTSSESSION_CHANGE && matches!(w_param, WTS_SESSION_LOCK | WTS_SESSION_LOGOFF)
}

#[cfg(windows)]
pub(crate) fn agent_acting(port: u16, token: &str) -> bool {
    imp::agent_acting(port, token)
}

#[cfg(not(windows))]
pub(crate) fn agent_acting(_port: u16, _token: &str) -> bool {
    false
}

pub fn install(handle: AppHandle) {
    #[cfg(windows)]
    imp::install(handle);
    #[cfg(not(windows))]
    {
        let _ = handle;
        crate::note("human input pause is windows only for now");
    }
}

#[cfg(windows)]
mod imp {
    use super::{
        ignores_pointer_drift, key_injected, mouse_injected, moved_enough, phase_is_acting,
        wheel_significant,
    };
    use std::ffi::c_void;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::mpsc::{self, SyncSender};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use tauri::{AppHandle, Manager};

    const WH_KEYBOARD_LL: i32 = 13;
    const WH_MOUSE_LL: i32 = 14;
    const WM_KEYDOWN: usize = 0x0100;
    const WM_SYSKEYDOWN: usize = 0x0104;
    const WM_MOUSEMOVE: usize = 0x0200;
    const WM_LBUTTONDOWN: usize = 0x0201;
    const WM_RBUTTONDOWN: usize = 0x0204;
    const WM_MBUTTONDOWN: usize = 0x0207;
    const WM_MOUSEWHEEL: usize = 0x020A;
    const WM_MOUSEHWHEEL: usize = 0x020E;
    const GRACE: Duration = Duration::from_millis(90);
    const PAUSE_COOLDOWN: Duration = Duration::from_millis(160);

    #[derive(Clone, Copy, Debug)]
    enum Signal {
        Activity,
        Click(i32, i32),
        Scroll,
        Panic,
        SessionLocked,
    }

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
    struct Mouse {
        pt: Point,
        mouse_data: u32,
        flags: u32,
        time: u32,
        extra: usize,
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
        fn GetMessageW(message: *mut Message, window: *mut c_void, first: u32, last: u32) -> i32;
        fn TranslateMessage(message: *const Message) -> i32;
        fn DispatchMessageW(message: *const Message) -> isize;
        fn GetCurrentProcessId() -> u32;
        fn GetForegroundWindow() -> *mut c_void;
        fn GetWindowThreadProcessId(window: *mut c_void, process: *mut u32) -> u32;
        fn WindowFromPoint(point: Point) -> *mut c_void;
        fn GetAncestor(window: *mut c_void, flags: u32) -> *mut c_void;
        fn GetAsyncKeyState(key: i32) -> i16;
        fn SetWindowLongPtrW(window: *mut c_void, index: i32, value: isize) -> isize;
        fn CallWindowProcW(
            previous: isize,
            window: *mut c_void,
            message: u32,
            w_param: usize,
            l_param: isize,
        ) -> isize;
    }

    #[link(name = "wtsapi32")]
    extern "system" {
        fn WTSRegisterSessionNotification(window: *mut c_void, flags: u32) -> i32;
    }

    fn own_process(window: *mut c_void) -> bool {
        if window.is_null() {
            return false;
        }
        let mut process = 0u32;
        unsafe {
            GetWindowThreadProcessId(window, &raw mut process);
        }
        process != 0 && process == unsafe { GetCurrentProcessId() }
    }

    fn own_window_at(x: i32, y: i32) -> bool {
        let window = unsafe { WindowFromPoint(Point { x, y }) };
        if window.is_null() {
            return false;
        }
        let root = unsafe { GetAncestor(window, 2) };
        own_process(if root.is_null() { window } else { root })
    }

    fn foreground_own() -> bool {
        own_process(unsafe { GetForegroundWindow() })
    }

    static CHANNEL: Mutex<Option<SyncSender<Signal>>> = Mutex::new(None);
    static GRACE_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);
    static ANCHOR: Mutex<Option<(i32, i32)>> = Mutex::new(None);
    static MOVE_AT: Mutex<Option<Instant>> = Mutex::new(None);
    const MOVE_SIGNAL_GAP: Duration = Duration::from_millis(40);

    fn move_signal_due() -> bool {
        if let Ok(mut slot) = MOVE_AT.lock() {
            let now = Instant::now();
            if slot.is_some_and(|at| now.duration_since(at) < MOVE_SIGNAL_GAP) {
                return false;
            }
            *slot = Some(now);
            return true;
        }
        false
    }
    static WHEEL: Mutex<(i32, u32)> = Mutex::new((0, 0));
    static PREV_PROC: AtomicIsize = AtomicIsize::new(0);
    static PANIC: Mutex<Option<(Instant, String)>> = Mutex::new(None);
    static DRIFT: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

    fn pointer_drift_ignored() -> bool {
        if let Ok(slot) = DRIFT.lock() {
            if let Some((at, value)) = slot.as_ref() {
                if at.elapsed() < Duration::from_secs(2) {
                    return *value;
                }
            }
        }
        let value = ignores_pointer_drift(&dictate_core::settings::load().pointer_tolerance);
        if let Ok(mut slot) = DRIFT.lock() {
            *slot = Some((Instant::now(), value));
        }
        value
    }

    fn panic_configured() -> String {
        if let Ok(slot) = PANIC.lock() {
            if let Some((at, value)) = slot.as_ref() {
                if at.elapsed() < Duration::from_secs(2) {
                    return value.clone();
                }
            }
        }
        let value = dictate_core::settings::load().panic_stop_shortcut;
        if let Ok(mut slot) = PANIC.lock() {
            *slot = Some((Instant::now(), value.clone()));
        }
        value
    }

    unsafe extern "system" fn session_proc(
        window: *mut c_void,
        message: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        if super::session_change_stops(message, w_param) {
            signal(Signal::SessionLocked);
        }
        let previous = PREV_PROC.load(Ordering::SeqCst);
        if previous != 0 {
            unsafe { CallWindowProcW(previous, window, message, w_param, l_param) }
        } else {
            0
        }
    }

    fn register_session_notifications(window: *mut c_void) {
        if window.is_null() {
            return;
        }
        unsafe {
            let _ = WTSRegisterSessionNotification(window, 0);
            let previous =
                SetWindowLongPtrW(window, -4, session_proc as *const () as usize as isize);
            if previous != 0 {
                PREV_PROC.store(previous, Ordering::SeqCst);
            }
        }
    }

    fn in_grace() -> bool {
        GRACE_UNTIL
            .lock()
            .ok()
            .and_then(|slot| *slot)
            .is_some_and(|until| Instant::now() < until)
    }

    fn mark_internal() {
        if let Ok(mut slot) = GRACE_UNTIL.lock() {
            *slot = Some(Instant::now() + GRACE);
        }
    }

    fn signal(value: Signal) {
        if let Ok(slot) = CHANNEL.lock() {
            if let Some(sender) = slot.as_ref() {
                let _ = sender.try_send(value);
            }
        }
    }

    fn address(handle: &AppHandle) -> Option<(u16, String)> {
        handle
            .try_state::<crate::Address>()
            .and_then(|address| address.0.lock().ok().and_then(|slot| slot.clone()))
    }

    unsafe extern "system" fn keyboard_hook(code: i32, w_param: usize, l_param: isize) -> isize {
        if code >= 0 {
            let key = unsafe { &*(l_param as *const Key) };
            if key_injected(key.flags) {
                mark_internal();
            } else if w_param == WM_KEYDOWN || w_param == WM_SYSKEYDOWN {
                let held = |vk: i32| (unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000) != 0;
                let ctrl = held(0x11);
                let alt = held(0x12);
                let shift = held(0x10);
                let win = held(0x5B) || held(0x5C);
                if super::panic_shortcut_matches(key.vk, ctrl, alt, shift, win, &panic_configured())
                {
                    mark_internal();
                    signal(Signal::Panic);
                } else if !in_grace()
                    && !foreground_own()
                    && !super::modifier_key(key.vk)
                    && !super::murmur_shortcut(key.vk, ctrl, alt)
                {
                    signal(Signal::Activity);
                }
            }
        }
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, w_param, l_param) }
    }

    unsafe extern "system" fn mouse_hook(code: i32, w_param: usize, l_param: isize) -> isize {
        if code >= 0 {
            let mouse = unsafe { &*(l_param as *const Mouse) };
            if mouse_injected(mouse.flags) {
                mark_internal();
            } else if !in_grace() {
                match w_param {
                    WM_MOUSEMOVE => {
                        let point = (mouse.pt.x, mouse.pt.y);
                        let moved = if let Ok(mut anchor) = ANCHOR.lock() {
                            match *anchor {
                                None => {
                                    *anchor = Some(point);
                                    false
                                }
                                Some((last_x, last_y)) => {
                                    if moved_enough(point.0 - last_x, point.1 - last_y) {
                                        *anchor = Some(point);
                                        true
                                    } else {
                                        false
                                    }
                                }
                            }
                        } else {
                            false
                        };
                        if moved && move_signal_due() && !pointer_drift_ignored() {
                            signal(Signal::Activity);
                        }
                    }
                    WM_LBUTTONDOWN => {
                        if let Ok(mut anchor) = ANCHOR.lock() {
                            *anchor = Some((mouse.pt.x, mouse.pt.y));
                        }
                        if !own_window_at(mouse.pt.x, mouse.pt.y) {
                            signal(Signal::Click(mouse.pt.x, mouse.pt.y));
                        }
                    }
                    WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                        if !own_window_at(mouse.pt.x, mouse.pt.y) {
                            signal(Signal::Activity);
                        }
                    }
                    WM_MOUSEWHEEL | WM_MOUSEHWHEEL if !own_window_at(mouse.pt.x, mouse.pt.y) => {
                        let delta = i32::from((mouse.mouse_data >> 16) as i16).abs();
                        let significant = if let Ok(mut wheel) = WHEEL.lock() {
                            if mouse.time.wrapping_sub(wheel.1) > 700 {
                                wheel.0 = 0;
                            }
                            wheel.1 = mouse.time;
                            wheel.0 = wheel.0.saturating_add(delta);
                            if wheel_significant(wheel.0) {
                                wheel.0 = 0;
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        if significant {
                            signal(Signal::Scroll);
                        }
                    }
                    _ => {}
                }
            }
        }
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, w_param, l_param) }
    }

    pub(crate) fn agent_acting(port: u16, token: &str) -> bool {
        let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)) else {
            return false;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
        let request = format!(
            "GET /agent/state HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
        );
        if stream.write_all(request.as_bytes()).is_err() {
            return false;
        }
        let mut response = String::new();
        if stream.read_to_string(&mut response).is_err() {
            return false;
        }
        phase_is_acting(&response)
    }

    fn emergency(handle: &AppHandle) {
        crate::companion::stop(handle);
        crate::overlay::clear(handle, "panic");
        crate::overlay::hide_cursor(handle);
        if let Some((port, token)) = address(handle) {
            let _ = crate::post(port, &token, "/agent/panic");
        }
    }

    fn worker(handle: AppHandle, receiver: mpsc::Receiver<Signal>) {
        let mut last_pause: Option<Instant> = None;
        while let Ok(value) = receiver.recv() {
            let mut clicked = false;
            match value {
                Signal::Click(x, y) => {
                    clicked = crate::overlay::click_target(&handle, x, y);
                    if !clicked {
                        crate::overlay::dismiss_transient(&handle, "click");
                    }
                }
                Signal::Scroll => {
                    crate::overlay::dismiss_transient(&handle, "scroll");
                }
                Signal::Activity => {
                    crate::overlay::dismiss_tip(&handle, "typing");
                }
                Signal::Panic => emergency(&handle),
                Signal::SessionLocked => emergency(&handle),
            }
            let paused_recently = last_pause.is_some_and(|at| at.elapsed() < PAUSE_COOLDOWN);
            if !paused_recently {
                if let Some((port, token)) = address(&handle) {
                    let acting = agent_acting(port, &token);
                    if clicked || acting {
                        let _ = crate::post(port, &token, "/agent/pause");
                        last_pause = Some(Instant::now());
                    }
                }
            }
            if clicked {
                if let Some((port, token)) = address(&handle) {
                    let _ = crate::post(port, &token, "/agent/clicked");
                }
            }
        }
    }

    pub(super) fn install(handle: AppHandle) {
        if let Some(window) = handle.get_webview_window("main") {
            if let Ok(raw) = window.hwnd() {
                register_session_notifications(raw.0);
            }
        }
        let (sender, receiver) = mpsc::sync_channel::<Signal>(16);
        if let Ok(mut slot) = CHANNEL.lock() {
            *slot = Some(sender);
        }
        std::thread::spawn(move || worker(handle, receiver));
        std::thread::spawn(|| unsafe {
            let keyboard =
                SetWindowsHookExW(WH_KEYBOARD_LL, keyboard_hook, std::ptr::null_mut(), 0);
            let mouse = SetWindowsHookExW(WH_MOUSE_LL, mouse_hook, std::ptr::null_mut(), 0);
            if keyboard.is_null() || mouse.is_null() {
                crate::note(
                    "the input watch hooks did not install, so human input cannot pause the writer",
                );
                return;
            }
            crate::note(
                "input watch listening: human input pauses the writer and clears annotations",
            );
            let mut message: Message = std::mem::zeroed();
            while GetMessageW(&raw mut message, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&raw const message);
                DispatchMessageW(&raw const message);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ignores_pointer_drift, key_injected, modifier_key, mouse_injected, moved_enough,
        murmur_shortcut, panic_shortcut_matches, session_change_stops, wheel_significant,
    };

    #[test]
    fn assistive_tolerance_ignores_pointer_drift_only() {
        assert!(ignores_pointer_drift("assistive"));
        assert!(ignores_pointer_drift(" Assistive "));
        assert!(!ignores_pointer_drift("normal"));
        assert!(!ignores_pointer_drift(""));
    }

    #[test]
    fn injected_input_is_ignored_but_human_input_is_not() {
        assert!(key_injected(0x10));
        assert!(!key_injected(0));
        assert!(mouse_injected(0x01));
        assert!(mouse_injected(0x02));
        assert!(!mouse_injected(0));
    }

    #[test]
    fn modifier_keys_and_murmur_shortcuts_do_not_pause() {
        for key in [0x10, 0x11, 0x12, 0x5B, 0x5C, 0xA0, 0xA2, 0xA4] {
            assert!(modifier_key(key));
        }
        assert!(!modifier_key(0x41));
        assert!(murmur_shortcut(0x44, true, true));
        assert!(murmur_shortcut(0x4D, true, true));
        assert!(!murmur_shortcut(0x41, true, true));
        assert!(!murmur_shortcut(0x44, false, true));
    }

    #[test]
    fn only_acting_turns_pause_the_writer_for_human_input() {
        assert!(super::phase_is_acting(
            r#"{"busy":true,"phase":"acting","paused":false}"#
        ));
        assert!(!super::phase_is_acting(
            r#"{"busy":true,"phase":"generating","paused":false}"#
        ));
        assert!(!super::phase_is_acting(
            r#"{"busy":false,"phase":"idle","paused":false}"#
        ));
    }

    #[test]
    fn emergency_shortcut_matches_only_the_configured_combination() {
        assert!(panic_shortcut_matches(
            0x08,
            true,
            true,
            false,
            false,
            "Ctrl+Alt+Backspace"
        ));
        assert!(panic_shortcut_matches(
            0x08,
            true,
            true,
            false,
            false,
            " ctrl + alt + backspace "
        ));
        assert!(!panic_shortcut_matches(
            0x08,
            true,
            true,
            true,
            false,
            "Ctrl+Alt+Backspace"
        ));
        assert!(!panic_shortcut_matches(
            0x08,
            false,
            true,
            false,
            false,
            "Ctrl+Alt+Backspace"
        ));
        assert!(!panic_shortcut_matches(0x08, true, true, false, false, ""));
        assert!(!panic_shortcut_matches(
            0x41,
            true,
            true,
            false,
            false,
            "Ctrl+Alt+Backspace"
        ));
        assert!(!panic_shortcut_matches(
            0x08,
            true,
            true,
            false,
            false,
            "bad shortcut"
        ));
    }

    #[test]
    fn session_lock_and_logoff_stop_everything() {
        assert!(session_change_stops(0x02B1, 0x7));
        assert!(session_change_stops(0x02B1, 0x6));
        assert!(!session_change_stops(0x02B1, 0x5));
        assert!(!session_change_stops(0x0100, 0x7));
    }

    #[test]
    fn tiny_mouse_jitter_does_not_pause_but_a_real_move_does() {
        assert!(!moved_enough(1, 1));
        assert!(!moved_enough(3, 4));
        assert!(moved_enough(5, 4));
        assert!(moved_enough(-6, 0));
        assert!(super::moved_enough(0, 7));
    }

    #[test]
    fn a_scroll_needs_at_least_two_notches_to_clear() {
        assert!(!wheel_significant(120));
        assert!(!wheel_significant(-120));
        assert!(wheel_significant(240));
        assert!(wheel_significant(-240));
    }
}
