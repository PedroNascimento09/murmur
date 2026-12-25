// SPDX-License-Identifier: AGPL-3.0-only
use std::time::Duration;

use super::ring::Source;
use super::shot::RawFrame;

pub(super) const MIN_INTERVAL: Duration = Duration::from_millis(200);

#[cfg(windows)]
pub(crate) fn monitor_rect(window: usize) -> Option<(i32, i32, i32, i32)> {
    use std::mem::size_of;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        MONITOR_DEFAULTTOPRIMARY,
    };
    let flags = if window == 0 {
        MONITOR_DEFAULTTOPRIMARY
    } else {
        MONITOR_DEFAULTTONEAREST
    };
    let monitor = unsafe { MonitorFromWindow(HWND(window as *mut core::ffi::c_void), flags) };
    if monitor.0.is_null() {
        return None;
    }
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return None;
    }
    let rect = info.rcMonitor;
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    (width > 0 && height > 0).then_some((rect.left, rect.top, width, height))
}

#[cfg(not(windows))]
pub(crate) fn monitor_rect(_window: usize) -> Option<(i32, i32, i32, i32)> {
    None
}

#[cfg(windows)]
pub(super) enum Capturer {
    Dxgi(super::duplication::Duplication),
    Gdi(super::fallback::Fallback),
}

#[cfg(windows)]
impl Capturer {
    pub(super) fn for_window(window: usize) -> Self {
        match super::duplication::Duplication::for_window(window) {
            Ok(dxgi) => Capturer::Dxgi(dxgi),
            Err(_) => Capturer::Gdi(super::fallback::Fallback::for_window(window)),
        }
    }

    pub(super) fn source(&self) -> Source {
        match self {
            Capturer::Dxgi(_) => Source::Dxgi,
            Capturer::Gdi(_) => Source::Gdi,
        }
    }

    pub(super) fn capture(&mut self, timeout_ms: u32) -> Result<Option<RawFrame>, String> {
        match self {
            Capturer::Dxgi(capturer) => capturer.capture(timeout_ms),
            Capturer::Gdi(capturer) => capturer.capture(timeout_ms),
        }
    }
}

#[cfg(not(windows))]
pub(super) struct Capturer;

#[cfg(not(windows))]
impl Capturer {
    pub(super) fn for_window(_window: usize) -> Self {
        Capturer
    }

    pub(super) fn source(&self) -> Source {
        Source::Gdi
    }

    pub(super) fn capture(&mut self, _timeout_ms: u32) -> Result<Option<RawFrame>, String> {
        Ok(None)
    }
}
