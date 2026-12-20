// SPDX-License-Identifier: AGPL-3.0-only
use std::time::Duration;

const CACHE_FOR: Duration = Duration::from_millis(500);

pub fn focused_is_password() -> bool {
    #[cfg(windows)]
    {
        win::cached()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::sync::Mutex;
    use std::time::Instant;

    use super::CACHE_FOR;

    const S_OK: i32 = 0;
    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const COINIT_DISABLE_OLE1DDE: u32 = 0x4;
    const CLSCTX_INPROC_SERVER: u32 = 0x1;
    const UIA_IS_PASSWORD: u32 = 7600;
    const VT_BOOL: u16 = 11;
    const ES_PASSWORD: u32 = 0x0020;
    const GWL_STYLE: i32 = -16;

    const CLSID_CUIAUTOMATION: Guid = Guid {
        data1: 0xFF48_DBA4,
        data2: 0x60EF,
        data3: 0x4201,
        data4: [0xAA, 0x87, 0x54, 0x10, 0x3E, 0xEF, 0x59, 0x4E],
    };

    const IID_IUIAUTOMATION: Guid = Guid {
        data1: 0x30CB_E57D,
        data2: 0xD9D0,
        data3: 0x452A,
        data4: [0xAB, 0x13, 0x7A, 0xC5, 0xAC, 0x48, 0x25, 0xEE],
    };

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    #[repr(C)]
    struct Variant {
        kind: u16,
        reserved: u16,
        reserved2: u16,
        reserved3: u16,
        data: [u64; 2],
    }

    impl Variant {
        fn empty() -> Self {
            Self {
                kind: 0,
                reserved: 0,
                reserved2: 0,
                reserved3: 0,
                data: [0; 2],
            }
        }

        fn is_true(&self) -> bool {
            self.kind == VT_BOOL && (self.data[0] as i64 as i32) != 0
        }
    }

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(
            class: *const Guid,
            outer: *mut c_void,
            context: u32,
            interface: *const Guid,
            pointer: *mut *mut c_void,
        ) -> i32;
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct ThreadInfo {
        size: u32,
        flags: u32,
        active: *mut c_void,
        focus: *mut c_void,
        capture: *mut c_void,
        menu_owner: *mut c_void,
        move_size: *mut c_void,
        caret: *mut c_void,
        caret_rect: Rect,
    }

    impl ThreadInfo {
        fn empty() -> Self {
            Self {
                size: std::mem::size_of::<Self>() as u32,
                flags: 0,
                active: std::ptr::null_mut(),
                focus: std::ptr::null_mut(),
                capture: std::ptr::null_mut(),
                menu_owner: std::ptr::null_mut(),
                move_size: std::ptr::null_mut(),
                caret: std::ptr::null_mut(),
                caret_rect: Rect {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
            }
        }
    }

    #[repr(C)]
    struct LastInputInfo {
        size: u32,
        time: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn GetGUIThreadInfo(thread: u32, info: *mut ThreadInfo) -> i32;
        fn GetWindowLongW(window: *mut c_void, index: i32) -> i32;
        fn GetLastInputInfo(info: *mut LastInputInfo) -> i32;
    }

    fn focus_handle() -> usize {
        unsafe {
            let mut info = ThreadInfo::empty();
            if GetGUIThreadInfo(0, &mut info) == 0 {
                0
            } else {
                info.focus as usize
            }
        }
    }

    fn input_tick() -> u32 {
        let mut info = LastInputInfo {
            size: std::mem::size_of::<LastInputInfo>() as u32,
            time: 0,
        };
        if unsafe { GetLastInputInfo(&mut info) } != 0 {
            info.time
        } else {
            0
        }
    }

    fn release(object: *mut c_void) {
        if object.is_null() {
            return;
        }
        unsafe {
            let table = *(object as *const *const usize);
            let release: extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*table.add(2));
            release(object);
        }
    }

    fn focused_element(automation: *mut c_void) -> Option<*mut c_void> {
        unsafe {
            let table = *(automation as *const *const usize);
            let focused: extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
                std::mem::transmute(*table.add(8));
            let mut element: *mut c_void = std::ptr::null_mut();
            if focused(automation, &mut element) != S_OK || element.is_null() {
                return None;
            }
            Some(element)
        }
    }

    fn password(element: *mut c_void) -> bool {
        unsafe {
            let table = *(element as *const *const usize);
            let current: extern "system" fn(*mut c_void, u32, *mut Variant) -> i32 =
                std::mem::transmute(*table.add(10));
            let mut value = Variant::empty();
            current(element, UIA_IS_PASSWORD, &mut value) == S_OK && value.is_true()
        }
    }

    fn style_password() -> bool {
        unsafe {
            let mut info = ThreadInfo::empty();
            if GetGUIThreadInfo(0, &mut info) == 0 || info.focus.is_null() {
                return false;
            }
            let style = GetWindowLongW(info.focus, GWL_STYLE) as u32;
            style & ES_PASSWORD != 0
        }
    }

    fn read() -> bool {
        unsafe {
            let started = CoInitializeEx(
                std::ptr::null_mut(),
                COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE,
            );
            if started < 0 && started != -2147417850 {
                return false;
            }
            let mut automation: *mut c_void = std::ptr::null_mut();
            let created = CoCreateInstance(
                &CLSID_CUIAUTOMATION,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_IUIAUTOMATION,
                &mut automation,
            );
            if created < 0 || automation.is_null() {
                CoUninitialize();
                return false;
            }
            let answer = focused_element(automation)
                .map(|element| {
                    let answer = password(element);
                    release(element);
                    answer
                })
                .unwrap_or(false);
            release(automation);
            CoUninitialize();
            answer
        }
    }

    struct CacheEntry {
        window: usize,
        focus: usize,
        tick: u32,
        at: Instant,
        value: bool,
    }

    pub(super) fn cached() -> bool {
        static CACHE: Mutex<Option<CacheEntry>> = Mutex::new(None);
        let window = unsafe { GetForegroundWindow() } as usize;
        if window == 0 {
            return false;
        }
        let focus = focus_handle();
        let tick = input_tick();
        if let Ok(cache) = CACHE.lock() {
            if let Some(entry) = cache.as_ref() {
                if entry.window == window
                    && entry.focus == focus
                    && entry.tick == tick
                    && entry.at.elapsed() < CACHE_FOR
                {
                    return entry.value;
                }
            }
        }
        let answer = style_password() || read();
        if let Ok(mut cache) = CACHE.lock() {
            *cache = Some(CacheEntry {
                window,
                focus,
                tick,
                at: Instant::now(),
                value: answer,
            });
        }
        answer
    }

    #[cfg(test)]
    mod tests {
        use super::Variant;

        #[test]
        fn only_a_true_boolean_counts_as_a_password() {
            let mut value = Variant::empty();
            assert!(!value.is_true());
            value.kind = 11;
            value.data[0] = u64::MAX;
            assert!(value.is_true());
            value.data[0] = 0;
            assert!(!value.is_true());
            value.kind = 1;
            value.data[0] = u64::MAX;
            assert!(!value.is_true());
        }
    }
}
