// SPDX-License-Identifier: AGPL-3.0-only
use super::{note, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const HIT_WINDOWS: [&str; 2] = ["companion", "island"];
const HIT_MAX_RECTS: usize = 8;
const HIT_PAD: f64 = 2.0;
const HIT_POLL: Duration = Duration::from_millis(16);
const HIT_REAPPLY: Duration = Duration::from_millis(600);

static HIT_DIRTY: AtomicBool = AtomicBool::new(false);

/// Centers the island in the work area and keeps it fully inside it,
/// including monitors with negative coordinates and islands that are
/// bigger than the work area.
fn island_position(
    work_x: i32,
    work_y: i32,
    work_w: u32,
    work_h: u32,
    size_w: u32,
    size_h: u32,
) -> (i32, i32) {
    let (work_x, work_y) = (i64::from(work_x), i64::from(work_y));
    let (work_w, work_h) = (i64::from(work_w), i64::from(work_h));
    let (size_w, size_h) = (i64::from(size_w), i64::from(size_h));
    let x = if size_w >= work_w {
        work_x
    } else {
        (work_x + (work_w - size_w) / 2).clamp(work_x, work_x + work_w - size_w)
    };
    let y = if size_h >= work_h {
        work_y
    } else {
        (work_y + 12).clamp(work_y, work_y + work_h - size_h)
    };
    (x as i32, y as i32)
}

/// The work area (`rcWork`) of the monitor that holds the window in front,
/// so the island opens where the person is working.
#[cfg(windows)]
fn foreground_work_area() -> Option<(i32, i32, u32, u32)> {
    #[repr(C)]
    struct NativeRect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct MonitorInfo {
        size: u32,
        monitor: NativeRect,
        work: NativeRect,
        flags: u32,
    }
    extern "system" {
        fn MonitorFromWindow(window: *mut core::ffi::c_void, flags: u32) -> *mut core::ffi::c_void;
        fn GetMonitorInfoW(monitor: *mut core::ffi::c_void, info: *mut MonitorInfo) -> i32;
    }
    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    unsafe {
        let window = dictate_core::focus::foreground()? as *mut core::ffi::c_void;
        if window.is_null() {
            return None;
        }
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() {
            return None;
        }
        let empty = || NativeRect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let mut info = MonitorInfo {
            size: std::mem::size_of::<MonitorInfo>() as u32,
            monitor: empty(),
            work: empty(),
            flags: 0,
        };
        if GetMonitorInfoW(monitor, &raw mut info) == 0 {
            return None;
        }
        let width = info.work.right - info.work.left;
        let height = info.work.bottom - info.work.top;
        if width <= 0 || height <= 0 {
            return None;
        }
        Some((info.work.left, info.work.top, width as u32, height as u32))
    }
}

#[cfg(not(windows))]
fn foreground_work_area() -> Option<(i32, i32, u32, u32)> {
    None
}

fn island_monitor(window: &WebviewWindow) -> Option<tauri::Monitor> {
    window
        .cursor_position()
        .ok()
        .and_then(|cursor| window.monitor_from_point(cursor.x, cursor.y).ok().flatten())
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten())
}

pub(super) fn settle(window: &WebviewWindow) {
    let size = window.outer_size().unwrap_or(PhysicalSize::new(0, 0));
    let (work_x, work_y, work_w, work_h) = foreground_work_area()
        .or_else(|| {
            island_monitor(window).map(|monitor| {
                let area = monitor.work_area();
                (
                    area.position.x,
                    area.position.y,
                    area.size.width,
                    area.size.height,
                )
            })
        })
        .unwrap_or_else(|| {
            note("no monitor was reported, the dictation island keeps its default place");
            (0, 0, 1920, 1040)
        });
    let (x, y) = island_position(work_x, work_y, work_w, work_h, size.width, size.height);
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

pub(super) fn place(window: &WebviewWindow) {
    settle(window);
}

pub const ISLAND_OPTIONS: (f64, f64) = (460.0, 560.0);
pub const ISLAND_LIVE: (f64, f64) = (460.0, 104.0);

pub fn fit_island(handle: &tauri::AppHandle, size: (f64, f64)) {
    let Some(window) = handle.get_webview_window("island") else {
        return;
    };
    let scale = window.scale_factor().unwrap_or(1.0);
    if let Ok(current) = window.inner_size() {
        let width = (size.0 * scale).round() as i64;
        let height = (size.1 * scale).round() as i64;
        if (i64::from(current.width) - width).abs() <= 2
            && (i64::from(current.height) - height).abs() <= 2
        {
            return;
        }
    }
    if window
        .set_size(tauri::LogicalSize::new(size.0, size.1))
        .is_ok()
    {
        settle(&window);
    }
}

fn hit_regions() -> &'static Mutex<HashMap<String, Vec<[f64; 5]>>> {
    static REGIONS: OnceLock<Mutex<HashMap<String, Vec<[f64; 5]>>>> = OnceLock::new();
    REGIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[tauri::command]
pub(crate) fn surface_hit(window: WebviewWindow, rects: Vec<[f64; 5]>) {
    let label = window.label().to_string();
    if !HIT_WINDOWS.contains(&label.as_str()) {
        return;
    }
    let kept: Vec<[f64; 5]> = rects
        .into_iter()
        .take(HIT_MAX_RECTS)
        .filter(|rect| rect.iter().all(|value| value.is_finite()) && rect[2] > 0.0 && rect[3] > 0.0)
        .map(|rect| {
            let width = rect[2].min(8000.0);
            let height = rect[3].min(8000.0);
            [
                rect[0].clamp(-4000.0, 4000.0),
                rect[1].clamp(-4000.0, 4000.0),
                width,
                height,
                rect[4].clamp(0.0, width.min(height) / 2.0),
            ]
        })
        .collect();
    if let Ok(mut regions) = hit_regions().lock() {
        regions.insert(label, kept);
    }
    HIT_DIRTY.store(true, Ordering::Relaxed);
}

fn over(rect: &[f64; 5], x: f64, y: f64) -> bool {
    let left = rect[0] - HIT_PAD;
    let top = rect[1] - HIT_PAD;
    let width = rect[2] + HIT_PAD * 2.0;
    let height = rect[3] + HIT_PAD * 2.0;
    if x < left || x > left + width || y < top || y > top + height {
        return false;
    }
    let radius = (rect[4] + HIT_PAD).clamp(0.0, width.min(height) / 2.0);
    if radius <= 0.0 {
        return true;
    }
    let cx = if x < left + radius {
        left + radius
    } else if x > left + width - radius {
        left + width - radius
    } else {
        x
    };
    let cy = if y < top + radius {
        top + radius
    } else if y > top + height - radius {
        top + height - radius
    } else {
        y
    };
    let dx = x - cx;
    let dy = y - cy;
    dx * dx + dy * dy <= radius * radius
}

fn cursor_over(window: &WebviewWindow, rects: &[[f64; 5]]) -> bool {
    if rects.is_empty() {
        return false;
    }
    let (Ok(cursor), Ok(origin), Ok(scale)) = (
        window.cursor_position(),
        window.outer_position(),
        window.scale_factor(),
    ) else {
        return false;
    };
    if scale <= 0.0 {
        return false;
    }
    let x = (cursor.x - f64::from(origin.x)) / scale;
    let y = (cursor.y - f64::from(origin.y)) / scale;
    rects.iter().any(|rect| over(rect, x, y))
}

pub(crate) fn watch_hits(handle: tauri::AppHandle) {
    std::thread::spawn(move || {
        let mut ignored: HashMap<&'static str, bool> = HashMap::new();
        let mut visible_seen: HashMap<&'static str, bool> = HashMap::new();
        let mut applied_at: HashMap<&'static str, Instant> = HashMap::new();
        loop {
            let dirty = HIT_DIRTY.swap(false, Ordering::Relaxed);
            for label in HIT_WINDOWS {
                let Some(window) = handle.get_webview_window(label) else {
                    continue;
                };
                let visible = window.is_visible().unwrap_or(false);
                let rects = if visible {
                    hit_regions()
                        .lock()
                        .ok()
                        .and_then(|regions| regions.get(label).cloned())
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                let wanted = if visible {
                    !cursor_over(&window, &rects)
                } else {
                    true
                };
                let changed = ignored.get(label).copied() != Some(wanted);
                let toggled = visible_seen.insert(label, visible) != Some(visible);
                let stale = applied_at
                    .get(label)
                    .is_none_or(|at| at.elapsed() >= HIT_REAPPLY);
                if (changed || toggled || stale || (dirty && visible))
                    && window.set_ignore_cursor_events(wanted).is_ok()
                {
                    ignored.insert(label, wanted);
                    applied_at.insert(label, Instant::now());
                }
            }
            std::thread::sleep(HIT_POLL);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::island_position;

    #[test]
    fn the_island_centres_inside_the_work_area() {
        assert_eq!(island_position(0, 0, 1920, 1040, 460, 104), (730, 12));
    }

    #[test]
    fn a_monitor_on_the_left_keeps_negative_coordinates() {
        assert_eq!(island_position(-1920, 0, 1920, 1040, 460, 104), (-1190, 12));
        assert_eq!(
            island_position(0, -1080, 1920, 1040, 460, 104),
            (730, -1068)
        );
    }

    #[test]
    fn a_tall_island_never_goes_below_the_work_area() {
        assert_eq!(island_position(0, 0, 1920, 300, 460, 560), (730, 0));
    }

    #[test]
    fn a_wide_island_stays_inside_the_work_area() {
        assert_eq!(island_position(-1920, 0, 800, 1040, 900, 104), (-1920, 12));
    }

    #[test]
    fn a_short_work_area_keeps_the_island_on_screen() {
        assert_eq!(island_position(100, 50, 1920, 100, 460, 104), (830, 50));
    }
}
