// SPDX-License-Identifier: AGPL-3.0-only
// Adapted from Handy's MIT-licensed receipt-sequenced paste (paste_tx).
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, Once};
use std::thread;
use std::time::{Duration, Instant};

use arboard::Clipboard;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    GlobalFree, SetLastError, ERROR_SUCCESS, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardOwner, GetClipboardSequenceNumber, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetWindowLongPtrW, KillTimer, PostQuitMessage, RegisterClassW, SetTimer, SetWindowLongPtrW,
    GWLP_USERDATA, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE, WM_DESTROYCLIPBOARD,
    WM_RENDERALLFORMATS, WM_RENDERFORMAT, WM_TIMER, WNDCLASSW,
};

use super::{capture, restore_snapshot, Snapshot};

const CLASS_NAME: PCWSTR = w!("DictatePasteWindow");
const WINDOW_NAME: PCWSTR = w!("DictatePaste");
const TIMER_ID: usize = 1;
const TIMER_INTERVAL_MS: u32 = 25;
const QUIET_PERIOD: Duration = Duration::from_millis(200);
const RESTORE_TIMEOUT: Duration = Duration::from_secs(8);
const FAILED_INJECTION_TIMEOUT: Duration = Duration::from_millis(500);

struct TxState {
    published_at: Instant,
    injected_at: Option<Instant>,
    injection_failed: bool,
    receipts: Vec<Instant>,
    ownership_lost: bool,
    cancelled: bool,
}

impl TxState {
    fn new() -> Self {
        Self {
            published_at: Instant::now(),
            injected_at: None,
            injection_failed: false,
            receipts: Vec::new(),
            ownership_lost: false,
            cancelled: false,
        }
    }

    fn record_receipt(&mut self, at: Instant) {
        self.receipts.push(at);
    }

    fn last_receipt_after_injection(&self) -> Option<Instant> {
        let injected = self.injected_at?;
        self.receipts
            .iter()
            .copied()
            .rev()
            .find(|at| *at >= injected)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum WaitDecision {
    KeepWaiting,
    Finish,
}

fn evaluate(state: &TxState, now: Instant) -> WaitDecision {
    if state.ownership_lost || state.cancelled {
        return WaitDecision::Finish;
    }
    if let Some(last) = state.last_receipt_after_injection() {
        if now.duration_since(last) >= QUIET_PERIOD {
            return WaitDecision::Finish;
        }
    }
    let deadline = if state.injection_failed {
        FAILED_INJECTION_TIMEOUT
    } else {
        RESTORE_TIMEOUT
    };
    if now.duration_since(state.published_at) >= deadline {
        return WaitDecision::Finish;
    }
    WaitDecision::KeepWaiting
}

struct Shared {
    state: Mutex<TxState>,
    text: String,
    snapshot: Snapshot,
    sequence: AtomicU32,
}

static PENDING: Mutex<Option<(Arc<Shared>, thread::JoinHandle<()>)>> = Mutex::new(None);

/// A transcript published as a delayed-render clipboard promise. The clipboard
/// is restored after the target application reads it and reads go quiet, or
/// after the timeout when nothing reads it.
pub struct Paste {
    shared: Arc<Shared>,
}

impl Paste {
    /// Marks the paste chord as injected. Only reads after this moment count.
    pub fn sent(&self) {
        if let Ok(mut state) = self.shared.state.lock() {
            if state.injected_at.is_none() {
                state.injected_at = Some(Instant::now());
            }
        }
    }

    /// Marks the paste chord as not injected, so the clipboard is restored soon.
    pub fn failed(&self) {
        self.sent();
        if let Ok(mut state) = self.shared.state.lock() {
            state.injection_failed = true;
        }
    }
}

pub fn start_paste(text: &str) -> Result<Paste, String> {
    if text.trim().is_empty() {
        return Err("the clipboard cannot take an empty sentence".to_string());
    }
    flush_pending();
    let snapshot = {
        let mut clipboard = Clipboard::new()
            .map_err(|error| format!("the system clipboard did not open: {error}"))?;
        capture(&mut clipboard)
    };
    let shared = Arc::new(Shared {
        state: Mutex::new(TxState::new()),
        text: text.to_string(),
        snapshot,
        sequence: AtomicU32::new(0),
    });
    let (ready_tx, ready_rx) = mpsc::channel();
    let worker = shared.clone();
    let handle = thread::Builder::new()
        .name("dictate-paste".to_string())
        .spawn(move || pump(worker, ready_tx))
        .map_err(|error| format!("the paste worker did not start: {error}"))?;
    match ready_rx.recv() {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            let _ = handle.join();
            return Err(error);
        }
        Err(_) => {
            let _ = handle.join();
            return Err("the paste worker stopped before the text was ready".to_string());
        }
    }
    if let Ok(mut slot) = PENDING.lock() {
        *slot = Some((shared.clone(), handle));
    }
    Ok(Paste { shared })
}

fn flush_pending() {
    let previous = PENDING.lock().ok().and_then(|mut slot| slot.take());
    if let Some((shared, handle)) = previous {
        if let Ok(mut state) = shared.state.lock() {
            state.cancelled = true;
        }
        let _ = handle.join();
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn shared_ptr(hwnd: HWND) -> *const Shared {
    GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Shared
}

unsafe fn render_text(shared: &Shared) {
    let wide_text = wide(&shared.text);
    let Ok(handle) = GlobalAlloc(GMEM_MOVEABLE, wide_text.len() * 2) else {
        return;
    };
    let ptr = GlobalLock(handle) as *mut u16;
    if ptr.is_null() {
        let _ = GlobalFree(Some(handle));
        return;
    }
    std::ptr::copy_nonoverlapping(wide_text.as_ptr(), ptr, wide_text.len());
    let _ = GlobalUnlock(handle);
    if SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(handle.0))).is_err() {
        let _ = GlobalFree(Some(handle));
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = shared_ptr(hwnd);
    match msg {
        WM_RENDERFORMAT => {
            if !ptr.is_null() {
                let shared = &*ptr;
                if let Ok(mut state) = shared.state.lock() {
                    state.record_receipt(Instant::now());
                }
                if wparam.0 as u32 == CF_UNICODETEXT.0 as u32 {
                    render_text(shared);
                }
            }
            LRESULT(0)
        }
        WM_RENDERALLFORMATS => {
            // Not a consumer read: the system asks for the data before the
            // owning window goes away.
            if !ptr.is_null() {
                let shared = &*ptr;
                if OpenClipboard(Some(hwnd)).is_ok() {
                    if GetClipboardOwner()
                        .map(|owner| owner == hwnd)
                        .unwrap_or(false)
                    {
                        render_text(shared);
                    }
                    let _ = CloseClipboard();
                }
            }
            LRESULT(0)
        }
        WM_DESTROYCLIPBOARD => {
            if !ptr.is_null() {
                if let Ok(mut state) = (&*ptr).state.lock() {
                    state.ownership_lost = true;
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if !ptr.is_null() {
                on_timer(&*ptr);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn ensure_window_class(hinstance: HINSTANCE) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let class = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        unsafe {
            RegisterClassW(&class);
        }
    });
}

fn on_timer(shared: &Shared) {
    let now = Instant::now();
    let finish = {
        let mut state = match shared.state.lock() {
            Ok(state) => state,
            Err(_) => return,
        };
        if state.cancelled {
            true
        } else {
            match evaluate(&state, now) {
                WaitDecision::KeepWaiting => false,
                WaitDecision::Finish => {
                    state.cancelled = true;
                    true
                }
            }
        }
    };
    if !finish {
        return;
    }
    let ownership_lost = shared
        .state
        .lock()
        .map(|state| state.ownership_lost)
        .unwrap_or(true);
    let still_ours = !ownership_lost
        && unsafe { GetClipboardSequenceNumber() } == shared.sequence.load(Ordering::Acquire);
    if still_ours {
        if let Ok(mut clipboard) = Clipboard::new() {
            let _ = restore_snapshot(&mut clipboard, &shared.snapshot);
        }
    }
    if let Ok(mut slot) = PENDING.lock() {
        let is_us = slot
            .as_ref()
            .is_some_and(|(pending, _)| std::ptr::eq(Arc::as_ptr(pending), shared));
        if is_us {
            slot.take();
        }
    }
    unsafe {
        PostQuitMessage(0);
    }
}

unsafe fn destroy_window(hwnd: HWND) {
    let ptr = shared_ptr(hwnd);
    let _ = DestroyWindow(hwnd);
    if !ptr.is_null() {
        drop(Arc::from_raw(ptr));
    }
}

unsafe fn publish(hwnd: HWND) -> Result<u32, String> {
    OpenClipboard(Some(hwnd))
        .map_err(|error| format!("the system clipboard did not open: {error}"))?;
    let outcome = publish_formats();
    let closed = CloseClipboard();
    outcome?;
    closed.map_err(|error| format!("the system clipboard did not close: {error}"))?;
    Ok(GetClipboardSequenceNumber())
}

unsafe fn publish_formats() -> Result<(), String> {
    EmptyClipboard().map_err(|error| format!("the system clipboard refused the text: {error}"))?;

    // Keep the transcript out of clipboard history, cloud sync and monitors.
    for (name, value) in [
        ("ExcludeClipboardContentFromMonitorProcessing", 1u32),
        ("CanIncludeInClipboardHistory", 0u32),
        ("CanUploadToCloudClipboard", 0u32),
    ] {
        let name_wide = wide(name);
        let format = RegisterClipboardFormatW(PCWSTR(name_wide.as_ptr()));
        if format == 0 {
            continue;
        }
        if let Ok(handle) = GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of::<u32>()) {
            let ptr = GlobalLock(handle) as *mut u32;
            if !ptr.is_null() {
                *ptr = value;
                let _ = GlobalUnlock(handle);
                if SetClipboardData(format, Some(HANDLE(handle.0))).is_err() {
                    let _ = GlobalFree(Some(handle));
                }
            } else {
                let _ = GlobalFree(Some(handle));
            }
        }
    }

    // A NULL handle publishes a delayed-render promise: Windows asks the
    // owner for the text through WM_RENDERFORMAT only when someone reads it.
    SetLastError(ERROR_SUCCESS);
    if let Err(error) = SetClipboardData(CF_UNICODETEXT.0 as u32, None) {
        if error.code().is_err() {
            return Err(format!("the system clipboard refused the text: {error}"));
        }
    }
    Ok(())
}

fn pump(shared: Arc<Shared>, ready: Sender<Result<(), String>>) {
    unsafe {
        let hinstance = match GetModuleHandleW(PCWSTR::null()) {
            Ok(module) => HINSTANCE(module.0),
            Err(error) => {
                let _ = ready.send(Err(format!("the system clipboard did not open: {error}")));
                return;
            }
        };
        ensure_window_class(hinstance);
        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            CLASS_NAME,
            WINDOW_NAME,
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hinstance),
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(error) => {
                let _ = ready.send(Err(format!("the system clipboard did not open: {error}")));
                return;
            }
        };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Arc::into_raw(shared.clone()) as isize);

        let sequence = match publish(hwnd) {
            Ok(sequence) => sequence,
            Err(error) => {
                destroy_window(hwnd);
                let _ = ready.send(Err(error));
                return;
            }
        };
        shared.sequence.store(sequence, Ordering::Release);
        if let Ok(mut state) = shared.state.lock() {
            state.published_at = Instant::now();
        }
        let _ = SetTimer(Some(hwnd), TIMER_ID, TIMER_INTERVAL_MS, None);
        let _ = ready.send(Ok(()));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = DispatchMessageW(&msg);
        }

        let _ = KillTimer(Some(hwnd), TIMER_ID);
        destroy_window(hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_at(now: Instant) -> TxState {
        TxState {
            published_at: now,
            injected_at: None,
            injection_failed: false,
            receipts: Vec::new(),
            ownership_lost: false,
            cancelled: false,
        }
    }

    #[test]
    fn waits_for_the_chord_to_be_injected() {
        let now = Instant::now();
        let state = state_at(now);
        assert_eq!(
            evaluate(&state, now + QUIET_PERIOD),
            WaitDecision::KeepWaiting
        );
    }

    #[test]
    fn a_read_before_the_chord_does_not_count() {
        let now = Instant::now();
        let mut state = state_at(now);
        state.record_receipt(now);
        state.injected_at = Some(now + Duration::from_millis(10));
        assert_eq!(
            evaluate(&state, now + Duration::from_secs(1)),
            WaitDecision::KeepWaiting
        );
    }

    #[test]
    fn finishes_after_the_target_reads_and_reads_go_quiet() {
        let now = Instant::now();
        let mut state = state_at(now);
        state.injected_at = Some(now + Duration::from_millis(10));
        state.record_receipt(now + Duration::from_millis(20));
        assert_eq!(
            evaluate(&state, now + Duration::from_millis(100)),
            WaitDecision::KeepWaiting
        );
        assert_eq!(
            evaluate(&state, now + Duration::from_millis(20) + QUIET_PERIOD),
            WaitDecision::Finish
        );
    }

    #[test]
    fn a_later_read_extends_the_quiet_period() {
        let now = Instant::now();
        let mut state = state_at(now);
        state.injected_at = Some(now);
        state.record_receipt(now + Duration::from_millis(20));
        state.record_receipt(now + Duration::from_millis(150));
        assert_eq!(
            evaluate(&state, now + Duration::from_millis(300)),
            WaitDecision::KeepWaiting
        );
        assert_eq!(
            evaluate(&state, now + Duration::from_millis(150) + QUIET_PERIOD),
            WaitDecision::Finish
        );
    }

    #[test]
    fn finishes_without_a_read_when_the_timeout_ends() {
        let now = Instant::now();
        let mut state = state_at(now);
        state.injected_at = Some(now);
        assert_eq!(
            evaluate(
                &state,
                now + RESTORE_TIMEOUT
                    .checked_sub(Duration::from_millis(1))
                    .expect("the restore timeout is longer than one millisecond"),
            ),
            WaitDecision::KeepWaiting
        );
        assert_eq!(
            evaluate(&state, now + RESTORE_TIMEOUT),
            WaitDecision::Finish
        );
    }

    #[test]
    fn finishes_quickly_when_the_chord_could_not_be_sent() {
        let now = Instant::now();
        let mut state = state_at(now);
        state.injected_at = Some(now);
        state.injection_failed = true;
        assert_eq!(
            evaluate(&state, now + FAILED_INJECTION_TIMEOUT),
            WaitDecision::Finish
        );
    }

    #[test]
    fn losing_the_clipboard_finishes_at_once() {
        let now = Instant::now();
        let mut state = state_at(now);
        state.ownership_lost = true;
        assert_eq!(evaluate(&state, now), WaitDecision::Finish);
    }
}
