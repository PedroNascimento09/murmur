// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

#[cfg(not(windows))]
pub(super) fn launch(_launch: &Launch) -> Result<(), String> {
    Err("Opening apps is Windows only for now.".to_string())
}

#[cfg(not(windows))]
pub(super) fn front_handle() -> usize {
    0
}

#[cfg(not(windows))]
pub fn list() -> Result<Vec<WindowInfo>, String> {
    Err("Looking at other windows is Windows only for now.".to_string())
}

#[cfg(windows)]
pub(super) fn launch(target: &Launch) -> Result<(), String> {
    if let Launch::Search(name) = target {
        return crate::insert::search_launch(name);
    }
    let command = match target {
        Launch::Program(program) => program.clone(),
        Launch::Shortcut(path) | Launch::Folder(path) => path.to_string_lossy().to_string(),
        Launch::Url(url) | Launch::Mailto(url) => url.clone(),
        Launch::Search(_) => return Err("The app name could not be searched.".to_string()),
    };
    shell_open(&command)
}

#[cfg(windows)]
pub(super) fn shell_open(command: &str) -> Result<(), String> {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = HSTRING::from(command);
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &wide,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = result.0 as isize;
    if code <= 32 {
        return Err(format!(
            "Windows could not open that (error {code}). It may not be installed."
        ));
    }
    Ok(())
}

#[cfg(windows)]
pub(super) fn front_handle() -> usize {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    unsafe { GetForegroundWindow().0 as usize }
}

#[cfg(windows)]
#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmGetWindowAttribute(
        hwnd: windows::Win32::Foundation::HWND,
        attribute: u32,
        value: *mut core::ffi::c_void,
        size: u32,
    ) -> i32;
}

#[cfg(windows)]
pub(super) fn window_list() -> Vec<WindowInfo> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsWindowVisible, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
    };
    unsafe extern "system" fn each(hwnd: HWND, param: LPARAM) -> BOOL {
        let out = &mut *(param.0 as *mut Vec<HWND>);
        if IsWindowVisible(hwnd).as_bool() {
            out.push(hwnd);
        }
        BOOL(1)
    }
    let mut handles: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(each), LPARAM((&raw mut handles) as isize)) };
    let mine = std::process::id();
    let mut out = Vec::new();
    for hwnd in handles {
        if out.len() >= WINDOW_LIMIT {
            break;
        }
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == 0 || pid == mine {
            continue;
        }
        let style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
        if style & WS_EX_TOOLWINDOW.0 != 0 {
            continue;
        }
        let mut cloaked = 0u32;
        let cloaked_result = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                14,
                (&raw mut cloaked).cast::<core::ffi::c_void>(),
                std::mem::size_of::<u32>() as u32,
            )
        };
        if cloaked_result == 0 && cloaked != 0 {
            continue;
        }
        let length = unsafe { GetWindowTextLengthW(hwnd) };
        if length <= 0 {
            continue;
        }
        let mut buffer = vec![0u16; length as usize + 1];
        let copied = unsafe { GetWindowTextW(hwnd, &mut buffer) };
        if copied <= 0 {
            continue;
        }
        let title = String::from_utf16_lossy(&buffer[..copied as usize])
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let app = crate::insert::app_name_of(pid).unwrap_or_else(|| "window".to_string());
        if [
            "dictate-app",
            "dictate",
            "murmur",
            "textinputhost",
            "shellexperiencehost",
            "startmenuexperiencehost",
            "searchapp",
            "searchhost",
            "lockapp",
            "peopleexperiencehost",
        ]
        .iter()
        .any(|own| app.eq_ignore_ascii_case(own))
            || ["Program Manager", "Windows Input Experience"]
                .iter()
                .any(|noise| title.eq_ignore_ascii_case(noise))
        {
            continue;
        }
        out.push(WindowInfo {
            handle: hwnd.0 as usize,
            app,
            title,
        });
    }
    out
}

#[cfg(windows)]
pub fn list() -> Result<Vec<WindowInfo>, String> {
    Ok(window_list())
}
