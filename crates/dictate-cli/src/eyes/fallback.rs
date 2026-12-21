// SPDX-License-Identifier: AGPL-3.0-only
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS,
    HGDIOBJ, ROP_CODE, SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

use super::capture::MIN_INTERVAL;
use super::shot::RawFrame;
use crate::screen::Rect;

const TILE: i32 = 64;
const TILE_MIN_SIDE: i32 = 16;

pub(super) struct Fallback {
    origin_x: i32,
    origin_y: i32,
    width: i32,
    height: i32,
    previous: Option<Vec<u8>>,
    last_poll: Option<Instant>,
    changed_last: bool,
}

impl Fallback {
    pub(super) fn for_window(window: usize) -> Self {
        let (origin_x, origin_y, width, height) = super::capture::monitor_rect(window)
            .unwrap_or_else(|| {
                (
                    0,
                    0,
                    unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1),
                    unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1),
                )
            });
        Self {
            origin_x,
            origin_y,
            width,
            height,
            previous: None,
            last_poll: None,
            changed_last: false,
        }
    }

    pub(super) fn capture(&mut self, timeout_ms: u32) -> Result<Option<RawFrame>, String> {
        if let Some(last) = self.last_poll {
            let interval = if self.changed_last {
                MIN_INTERVAL
            } else {
                Duration::from_millis(u64::from(timeout_ms.max(1)))
            };
            let wait = interval.saturating_sub(last.elapsed());
            if !wait.is_zero() {
                std::thread::sleep(wait);
            }
        }
        self.last_poll = Some(Instant::now());
        let pixels = grab(self.origin_x, self.origin_y, self.width, self.height)?;
        let bounds = Rect {
            x: self.origin_x,
            y: self.origin_y,
            width: self.width,
            height: self.height,
        };
        let dirty = match &self.previous {
            Some(previous) if previous.len() == pixels.len() => {
                changed_tiles(previous, &pixels, self.width, self.height)
            }
            _ => vec![bounds],
        };
        if dirty.is_empty() {
            self.changed_last = false;
            return Ok(None);
        }
        super::note_dirty(&dirty);
        let rgb = to_rgb(&pixels);
        self.previous = Some(pixels);
        self.changed_last = true;
        Ok(Some(RawFrame {
            origin_x: self.origin_x,
            origin_y: self.origin_y,
            width: self.width as u32,
            height: self.height as u32,
            dirty,
            rgb,
        }))
    }
}

fn grab(origin_x: i32, origin_y: i32, width: i32, height: i32) -> Result<Vec<u8>, String> {
    unsafe {
        let screen = GetDC(None);
        if screen.0.is_null() {
            return Err("The screen could not be read.".to_string());
        }
        let memory = CreateCompatibleDC(Some(screen));
        if memory.0.is_null() {
            ReleaseDC(None, screen);
            return Err("The screen could not be read.".to_string());
        }
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        if bitmap.0.is_null() {
            let _ = DeleteDC(memory);
            ReleaseDC(None, screen);
            return Err("The screen could not be read.".to_string());
        }
        let old = SelectObject(memory, HGDIOBJ(bitmap.0));
        let drawn = BitBlt(
            memory,
            0,
            0,
            width,
            height,
            Some(screen),
            origin_x,
            origin_y,
            ROP_CODE(SRCCOPY.0 | CAPTUREBLT.0),
        )
        .is_ok();
        if !drawn {
            SelectObject(memory, old);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(memory);
            ReleaseDC(None, screen);
            return Err("The screen could not be captured.".to_string());
        }
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (width as usize) * (height as usize) * 4];
        let lines = GetDIBits(
            memory,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr().cast::<core::ffi::c_void>()),
            &mut info,
            DIB_RGB_COLORS,
        );
        SelectObject(memory, old);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        if lines <= 0 {
            return Err("The screen could not be captured.".to_string());
        }
        Ok(pixels)
    }
}

fn changed_tiles(previous: &[u8], pixels: &[u8], width: i32, height: i32) -> Vec<Rect> {
    let mut rects = Vec::new();
    let row_bytes = width as usize * 4;
    let mut y = 0;
    while y < height {
        let tile_height = TILE.min(height - y);
        let mut x = 0;
        while x < width {
            let tile_width = TILE.min(width - x);
            let mut changed = false;
            for row in y..(y + tile_height) {
                let start = row as usize * row_bytes + x as usize * 4;
                let end = start + tile_width as usize * 4;
                if previous[start..end] != pixels[start..end] {
                    changed = true;
                    break;
                }
            }
            if changed && tile_width >= TILE_MIN_SIDE && tile_height >= TILE_MIN_SIDE {
                rects.push(Rect {
                    x,
                    y,
                    width: tile_width,
                    height: tile_height,
                });
            }
            x += TILE;
        }
        y += TILE;
    }
    rects
}

fn to_rgb(pixels: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; pixels.len() / 4 * 3];
    for (dst, pixel) in out.chunks_exact_mut(3).zip(pixels.chunks_exact(4)) {
        dst[0] = pixel[2];
        dst[1] = pixel[1];
        dst[2] = pixel[0];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_tiles_report_only_the_touched_blocks() {
        let width = 160;
        let height = 80;
        let size = (width * height * 4) as usize;
        let first = vec![10u8; size];
        let mut second = first.clone();
        let index = (10 * width as usize + 70) * 4;
        second[index] = 99;
        let tiles = changed_tiles(&first, &second, width, height);
        assert_eq!(
            tiles,
            vec![Rect {
                x: 64,
                y: 0,
                width: 64,
                height: 64
            }]
        );
        assert!(changed_tiles(&first, &first, width, height).is_empty());
    }

    #[test]
    fn to_rgb_swaps_the_blue_and_red_channels() {
        let pixels = vec![1, 2, 3, 255, 4, 5, 6, 255];
        assert_eq!(to_rgb(&pixels), vec![3, 2, 1, 6, 5, 4]);
    }
}
