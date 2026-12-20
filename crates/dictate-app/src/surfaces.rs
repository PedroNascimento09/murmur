use super::{
    note, Manager, PhysicalPosition, PhysicalSize, WebviewWindow, ISLAND_HEIGHT, ISLAND_WIDTH,
};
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

fn island_monitor(window: &WebviewWindow) -> Option<tauri::Monitor> {
    window
        .cursor_position()
        .ok()
        .and_then(|cursor| window.monitor_from_point(cursor.x, cursor.y).ok().flatten())
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten())
}

pub(super) fn settle(window: &WebviewWindow) {
    let Some(monitor) = island_monitor(window) else {
        note("no monitor was reported, the dictation island keeps its default place");
        return;
    };
    let area = monitor.work_area();
    let size = window.outer_size().unwrap_or(PhysicalSize::new(0, 0));
    let x = area.position.x + (area.size.width as i32 - size.width as i32) / 2;
    let y = area.position.y + area.size.height as i32 - size.height as i32;
    let _ = window.set_position(PhysicalPosition::new(
        x.max(area.position.x),
        y.max(area.position.y),
    ));
}

pub(super) fn place(window: &WebviewWindow) {
    let Some(monitor) = island_monitor(window) else {
        note("no monitor was reported, the dictation island keeps its default place");
        return;
    };
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let size = PhysicalSize::new(
        ((ISLAND_WIDTH * scale) as u32).min(area.size.width),
        ((ISLAND_HEIGHT * scale) as u32).min(area.size.height),
    );
    let _ = window.set_size(size);
    settle(window);
}

pub const ISLAND_OPTIONS: (f64, f64) = (460.0, 560.0);
pub const ISLAND_LIVE: (f64, f64) = (460.0, 104.0);

pub fn fit_island(handle: &tauri::AppHandle, size: (f64, f64)) {
    let Some(window) = handle.get_webview_window("island") else {
        return;
    };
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
