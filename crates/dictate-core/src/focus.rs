// SPDX-License-Identifier: AGPL-3.0-only
#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    const SW_SHOWNOACTIVATE: i32 = 4;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const HWND_TOPMOST: isize = -1;

    extern "system" {
        fn ShowWindow(window: *mut c_void, command: i32) -> i32;
        fn SetWindowPos(
            window: *mut c_void,
            insert: *mut c_void,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            flags: u32,
        ) -> i32;
        fn GetForegroundWindow() -> *mut c_void;
        fn GetWindowThreadProcessId(window: *mut c_void, process: *mut u32) -> u32;
        fn GetCurrentProcessId() -> u32;
        fn SetForegroundWindow(window: *mut c_void) -> i32;
        fn IsWindow(window: *mut c_void) -> i32;
        fn AttachThreadInput(mine: u32, theirs: u32, attach: i32) -> i32;
        fn GetCurrentThreadId() -> u32;
        fn GetWindowLongPtrW(window: *mut c_void, index: i32) -> isize;
        fn SetWindowLongPtrW(window: *mut c_void, index: i32, value: isize) -> isize;
        fn GetGUIThreadInfo(thread: u32, info: *mut GuiThreadInfo) -> i32;
        fn SetFocus(window: *mut c_void) -> *mut c_void;
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct GuiThreadInfo {
        cb_size: u32,
        flags: u32,
        hwnd_active: *mut c_void,
        hwnd_focus: *mut c_void,
        hwnd_capture: *mut c_void,
        hwnd_menu_owner: *mut c_void,
        hwnd_move_size: *mut c_void,
        hwnd_caret: *mut c_void,
        rc_caret: Rect,
    }

    fn focused_in(window: usize) -> usize {
        let thread =
            unsafe { GetWindowThreadProcessId(window as *mut c_void, std::ptr::null_mut()) };
        if thread == 0 {
            return 0;
        }
        let mut info = GuiThreadInfo {
            cb_size: std::mem::size_of::<GuiThreadInfo>() as u32,
            flags: 0,
            hwnd_active: std::ptr::null_mut(),
            hwnd_focus: std::ptr::null_mut(),
            hwnd_capture: std::ptr::null_mut(),
            hwnd_menu_owner: std::ptr::null_mut(),
            hwnd_move_size: std::ptr::null_mut(),
            hwnd_caret: std::ptr::null_mut(),
            rc_caret: Rect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
        };
        if unsafe { GetGUIThreadInfo(thread, &raw mut info) } == 0 {
            return 0;
        }
        info.hwnd_focus as usize
    }

    pub fn foreground() -> Option<usize> {
        let window = unsafe { GetForegroundWindow() };
        if window.is_null() {
            return None;
        }
        let mut process = 0u32;
        unsafe {
            GetWindowThreadProcessId(window, &raw mut process);
        }
        if process == unsafe { GetCurrentProcessId() } {
            None
        } else {
            Some(window as usize)
        }
    }

    pub fn reveal(window: usize) -> bool {
        if window == 0 || unsafe { IsWindow(window as *mut c_void) } == 0 {
            return false;
        }
        let raw = window as *mut c_void;
        unsafe {
            ShowWindow(raw, SW_SHOWNOACTIVATE);
            SetWindowPos(
                raw,
                HWND_TOPMOST as *mut c_void,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        true
    }

    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_NOACTIVATE: isize = 0x0800_0000;

    pub fn no_activate(window: usize, on: bool) {
        if window == 0 || unsafe { IsWindow(window as *mut c_void) } == 0 {
            return;
        }
        let raw = window as *mut c_void;
        unsafe {
            let style = GetWindowLongPtrW(raw, GWL_EXSTYLE);
            let wanted = if on {
                style | WS_EX_NOACTIVATE
            } else {
                style & !WS_EX_NOACTIVATE
            };
            SetWindowLongPtrW(raw, GWL_EXSTYLE, wanted);
        }
    }

    pub fn give_back(field: usize) {
        if field == 0 || unsafe { IsWindow(field as *mut c_void) } == 0 {
            return;
        }
        let current = unsafe { GetForegroundWindow() };
        if current.is_null() {
            return;
        }
        let mut process = 0u32;
        unsafe {
            GetWindowThreadProcessId(current, &raw mut process);
        }
        if process != unsafe { GetCurrentProcessId() } {
            return;
        }
        let focus = focused_in(field);
        unsafe {
            let mine = GetCurrentThreadId();
            let current_thread = GetWindowThreadProcessId(current, std::ptr::null_mut());
            let field_thread = GetWindowThreadProcessId(field as *mut c_void, std::ptr::null_mut());
            AttachThreadInput(mine, current_thread, 1);
            AttachThreadInput(mine, field_thread, 1);
            SetForegroundWindow(field as *mut c_void);
            if focus != 0 && IsWindow(focus as *mut c_void) != 0 {
                let focus_thread =
                    GetWindowThreadProcessId(focus as *mut c_void, std::ptr::null_mut());
                if focus_thread != 0 && focus_thread != field_thread {
                    AttachThreadInput(mine, focus_thread, 1);
                }
                SetFocus(focus as *mut c_void);
                if focus_thread != 0 && focus_thread != field_thread {
                    AttachThreadInput(mine, focus_thread, 0);
                }
            }
            AttachThreadInput(mine, field_thread, 0);
            AttachThreadInput(mine, current_thread, 0);
        }
    }
}

#[cfg(windows)]
pub use win::{foreground, give_back, no_activate, reveal};

#[cfg(not(windows))]
pub fn foreground() -> Option<usize> {
    None
}

#[cfg(not(windows))]
pub fn give_back(_field: usize) {}

#[cfg(not(windows))]
pub fn no_activate(_window: usize, _on: bool) {}

#[cfg(not(windows))]
pub fn reveal(_window: usize) -> bool {
    false
}
