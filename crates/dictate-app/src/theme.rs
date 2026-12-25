// SPDX-License-Identifier: AGPL-3.0-only
use tauri::{AppHandle, Manager};

/// Parses a `REG_DWORD` value as little-endian bytes.
fn light_from_value(bytes: &[u8]) -> Option<bool> {
    let chunk: [u8; 4] = *bytes.first_chunk::<4>()?;
    Some(u32::from_le_bytes(chunk) != 0)
}

fn theme_name(light: bool) -> &'static str {
    if light {
        "light"
    } else {
        "dark"
    }
}

/// Reads `AppsUseLightTheme` from the Windows personalization key. One
/// registry read, no service, no network.
#[cfg(windows)]
fn system_light() -> Option<bool> {
    use std::ffi::c_void;
    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            root: *mut c_void,
            subkey: *const u16,
            options: u32,
            access: u32,
            key: *mut *mut c_void,
        ) -> i32;
        fn RegQueryValueExW(
            key: *mut c_void,
            name: *const u16,
            reserved: *mut u32,
            kind: *mut u32,
            data: *mut u8,
            size: *mut u32,
        ) -> i32;
        fn RegCloseKey(key: *mut c_void) -> i32;
    }
    const HKEY_CURRENT_USER: *mut c_void = 0x8000_0001 as *mut c_void;
    const KEY_READ: u32 = 0x20019;
    const REG_DWORD: u32 = 4;
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }
    unsafe {
        let subkey = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let mut key: *mut c_void = std::ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_READ,
            &raw mut key,
        ) != 0
        {
            return None;
        }
        let name = wide("AppsUseLightTheme");
        let mut kind = 0u32;
        let mut data = [0u8; 4];
        let mut size = data.len() as u32;
        let status = RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null_mut(),
            &raw mut kind,
            data.as_mut_ptr(),
            &raw mut size,
        );
        let _ = RegCloseKey(key);
        if status != 0 || kind != REG_DWORD {
            return None;
        }
        light_from_value(&data)
    }
}

#[cfg(not(windows))]
fn system_light() -> Option<bool> {
    None
}

/// Applies the Windows light/dark choice to every window and reports it to
/// the pages, so the automatic theme follows the system at once.
pub fn apply(handle: &AppHandle) {
    let light = system_light().unwrap_or(false);
    let theme = if light {
        tauri::Theme::Light
    } else {
        tauri::Theme::Dark
    };
    for label in ["main", "island", "companion", "overlay", "captions", "live"] {
        if let Some(window) = handle.get_webview_window(label) {
            let _ = window.set_theme(Some(theme));
            let _ = window.eval(format!(
                "document.documentElement.dataset.theme = \"{}\";",
                theme_name(light)
            ));
        }
    }
}

#[tauri::command]
pub fn system_theme() -> String {
    theme_name(system_light().unwrap_or(false)).to_string()
}

#[cfg(test)]
mod tests {
    use super::{light_from_value, theme_name};

    #[test]
    fn a_dword_parses_as_the_windows_theme() {
        assert_eq!(light_from_value(&[1, 0, 0, 0]), Some(true));
        assert_eq!(light_from_value(&[0, 0, 0, 0]), Some(false));
        assert_eq!(light_from_value(&[1, 0, 0]), None);
        assert_eq!(light_from_value(&[]), None);
    }

    #[test]
    fn the_theme_name_matches_the_system_choice() {
        assert_eq!(theme_name(true), "light");
        assert_eq!(theme_name(false), "dark");
    }
}
