// SPDX-License-Identifier: AGPL-3.0-only
use std::mem::size_of;
use std::time::Instant;

use windows::core::Interface;
use windows::Win32::Foundation::{HMODULE, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_FLAG, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_MODE_ROTATION_IDENTITY, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter, IDXGIAdapter1, IDXGIFactory1, IDXGIOutput, IDXGIOutput1,
    IDXGIOutputDuplication, IDXGIResource, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO,
    DXGI_OUTDUPL_MOVE_RECT,
};

use super::capture::{monitor_rect, MIN_INTERVAL};
use super::shot::RawFrame;
use crate::screen::Rect;

struct Acquired<'a>(&'a IDXGIOutputDuplication);

impl Drop for Acquired<'_> {
    fn drop(&mut self) {
        let _ = unsafe { self.0.ReleaseFrame() };
    }
}

pub(super) struct Duplication {
    duplication: IDXGIOutputDuplication,
    context: ID3D11DeviceContext,
    staging: ID3D11Texture2D,
    _device: ID3D11Device,
    origin_x: i32,
    origin_y: i32,
    width: u32,
    height: u32,
    bgra: bool,
    last: Option<Instant>,
    pending: Vec<Rect>,
}

impl Duplication {
    pub(super) fn for_window(window: usize) -> Result<Self, String> {
        let target = monitor_rect(window);
        let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }
            .map_err(|error| format!("DXGI is not available: {error}"))?;
        let mut failure: Option<String> = None;
        let mut index = 0u32;
        while let Ok(adapter) = unsafe { factory.EnumAdapters1(index) } {
            index += 1;
            let mut output_index = 0u32;
            while let Ok(output) = unsafe { adapter.EnumOutputs(output_index) } {
                output_index += 1;
                let Ok(desc) = (unsafe { output.GetDesc() }) else {
                    continue;
                };
                if !desc.AttachedToDesktop.as_bool() || desc.Rotation != DXGI_MODE_ROTATION_IDENTITY
                {
                    continue;
                }
                let left = desc.DesktopCoordinates.left;
                let top = desc.DesktopCoordinates.top;
                let width = (desc.DesktopCoordinates.right - left).max(0) as u32;
                let height = (desc.DesktopCoordinates.bottom - top).max(0) as u32;
                if width == 0 || height == 0 {
                    continue;
                }
                if !matches_target(target, left, top, width, height) {
                    continue;
                }
                match Self::attach(&adapter, &output, left, top, width, height) {
                    Ok(capturer) => return Ok(capturer),
                    Err(error) => failure = Some(error),
                }
            }
        }
        if window != 0 && target.is_some() && failure.is_none() {
            return Self::for_window(0);
        }
        Err(failure.unwrap_or_else(|| "no desktop output is available to watch".to_string()))
    }

    fn attach(
        adapter: &IDXGIAdapter1,
        output: &IDXGIOutput,
        origin_x: i32,
        origin_y: i32,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let output1: IDXGIOutput1 = output
            .cast()
            .map_err(|error| format!("the output cannot be watched: {error}"))?;
        let base: IDXGIAdapter = adapter
            .cast()
            .map_err(|error| format!("the display adapter cannot be used: {error}"))?;
        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;
        unsafe {
            D3D11CreateDevice(
                &base,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .map_err(|error| format!("the graphics device could not be opened: {error}"))?;
        let device = device.ok_or_else(|| "the graphics device is missing".to_string())?;
        let context = context.ok_or_else(|| "the graphics context is missing".to_string())?;
        let duplication = unsafe { output1.DuplicateOutput(&device) }
            .map_err(|error| format!("the desktop stream is not available: {error}"))?;
        let desc = unsafe { duplication.GetDesc() };
        let stream_width = if desc.ModeDesc.Width > 0 {
            desc.ModeDesc.Width
        } else {
            width
        };
        let stream_height = if desc.ModeDesc.Height > 0 {
            desc.ModeDesc.Height
        } else {
            height
        };
        let format = desc.ModeDesc.Format;
        let bgra = if format == DXGI_FORMAT_B8G8R8A8_UNORM
            || format == DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
        {
            true
        } else if format == DXGI_FORMAT_R8G8B8A8_UNORM || format == DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
        {
            false
        } else {
            return Err("this display format is not supported".to_string());
        };
        let texture = D3D11_TEXTURE2D_DESC {
            Width: stream_width,
            Height: stream_height,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut staging: Option<ID3D11Texture2D> = None;
        unsafe { device.CreateTexture2D(&texture, None, Some(&mut staging)) }
            .map_err(|error| format!("the screen buffer could not be created: {error}"))?;
        let staging = staging.ok_or_else(|| "the screen buffer is missing".to_string())?;
        Ok(Self {
            duplication,
            context,
            staging,
            _device: device,
            origin_x,
            origin_y,
            width: stream_width,
            height: stream_height,
            bgra,
            last: None,
            pending: Vec::new(),
        })
    }

    pub(super) fn capture(&mut self, timeout_ms: u32) -> Result<Option<RawFrame>, String> {
        let mut wait = timeout_ms;
        loop {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut resource: Option<IDXGIResource> = None;
            let acquired = match unsafe {
                self.duplication
                    .AcquireNextFrame(wait, &mut info, &mut resource)
            } {
                Ok(()) => true,
                Err(error) if error.code() == DXGI_ERROR_WAIT_TIMEOUT => false,
                Err(error) => return Err(format!("the desktop stream stopped: {error}")),
            };
            if acquired {
                let guard = Acquired(&self.duplication);
                let presented = info.LastPresentTime != 0;
                if presented {
                    if let Some(resource) = resource.as_ref() {
                        let texture: ID3D11Texture2D = resource.cast().map_err(|error| {
                            format!("the screen image could not be read: {error}")
                        })?;
                        unsafe {
                            self.context.CopyResource(&self.staging, &texture);
                        };
                    }
                    let mut rects = self.dirty_rects();
                    super::note_dirty(&rects);
                    self.pending.append(&mut rects);
                }
                drop(guard);
                if !presented && self.pending.is_empty() {
                    return Ok(None);
                }
            }
            let ready = self.last.is_none_or(|last| last.elapsed() >= MIN_INTERVAL);
            if ready && !self.pending.is_empty() {
                let rects = std::mem::take(&mut self.pending);
                let frame = self.grab(rects)?;
                self.last = Some(Instant::now());
                return Ok(Some(frame));
            }
            if !acquired && self.pending.is_empty() {
                return Ok(None);
            }
            let left = self
                .last
                .map(|last| MIN_INTERVAL.saturating_sub(last.elapsed()))
                .unwrap_or_default();
            if !left.is_zero() {
                std::thread::sleep(left);
            }
            wait = 0;
        }
    }

    fn dirty_rects(&self) -> Vec<Rect> {
        let mut rects = Vec::new();
        let mut buffer = vec![RECT::default(); 256];
        let mut needed = 0u32;
        let bytes = (buffer.len() * size_of::<RECT>()) as u32;
        let first = unsafe {
            self.duplication
                .GetFrameDirtyRects(bytes, buffer.as_mut_ptr(), &mut needed)
        };
        if first.is_err() && needed as usize > buffer.len() * size_of::<RECT>() {
            buffer = vec![RECT::default(); (needed as usize).div_ceil(size_of::<RECT>())];
            let bytes = (buffer.len() * size_of::<RECT>()) as u32;
            needed = 0;
            let _ = unsafe {
                self.duplication
                    .GetFrameDirtyRects(bytes, buffer.as_mut_ptr(), &mut needed)
            };
        }
        let count = (needed as usize / size_of::<RECT>()).min(buffer.len());
        for area in &buffer[..count] {
            self.push_rect(
                &mut rects,
                area.left,
                area.top,
                area.right - area.left,
                area.bottom - area.top,
            );
        }
        let mut moved = vec![DXGI_OUTDUPL_MOVE_RECT::default(); 64];
        let mut needed = 0u32;
        let bytes = (moved.len() * size_of::<DXGI_OUTDUPL_MOVE_RECT>()) as u32;
        let first = unsafe {
            self.duplication
                .GetFrameMoveRects(bytes, moved.as_mut_ptr(), &mut needed)
        };
        if first.is_err() && needed as usize > moved.len() * size_of::<DXGI_OUTDUPL_MOVE_RECT>() {
            moved = vec![
                DXGI_OUTDUPL_MOVE_RECT::default();
                (needed as usize).div_ceil(size_of::<DXGI_OUTDUPL_MOVE_RECT>())
            ];
            let bytes = (moved.len() * size_of::<DXGI_OUTDUPL_MOVE_RECT>()) as u32;
            needed = 0;
            let _ = unsafe {
                self.duplication
                    .GetFrameMoveRects(bytes, moved.as_mut_ptr(), &mut needed)
            };
        }
        let count = (needed as usize / size_of::<DXGI_OUTDUPL_MOVE_RECT>()).min(moved.len());
        for entry in &moved[..count] {
            let area = entry.DestinationRect;
            let width = area.right - area.left;
            let height = area.bottom - area.top;
            self.push_rect(&mut rects, area.left, area.top, width, height);
            self.push_rect(
                &mut rects,
                entry.SourcePoint.x,
                entry.SourcePoint.y,
                width,
                height,
            );
        }
        if rects.is_empty() {
            rects.push(Rect {
                x: self.origin_x,
                y: self.origin_y,
                width: self.width as i32,
                height: self.height as i32,
            });
        }
        rects
    }

    fn push_rect(&self, out: &mut Vec<Rect>, x: i32, y: i32, width: i32, height: i32) {
        if width <= 0 || height <= 0 {
            return;
        }
        out.push(Rect {
            x: self.origin_x + x,
            y: self.origin_y + y,
            width,
            height,
        });
    }

    fn grab(&self, dirty: Vec<Rect>) -> Result<RawFrame, String> {
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            self.context
                .Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
        }
        .map_err(|error| format!("the screen copy could not be read: {error}"))?;
        let rgb = if mapped.pData.is_null() {
            None
        } else {
            Some(unsafe {
                to_rgb(
                    mapped.pData.cast(),
                    mapped.RowPitch as usize,
                    self.width,
                    self.height,
                    self.bgra,
                )
            })
        };
        unsafe { self.context.Unmap(&self.staging, 0) };
        let rgb = rgb.ok_or_else(|| "the screen copy was empty".to_string())?;
        Ok(RawFrame {
            origin_x: self.origin_x,
            origin_y: self.origin_y,
            width: self.width,
            height: self.height,
            dirty,
            rgb,
        })
    }
}

fn matches_target(
    target: Option<(i32, i32, i32, i32)>,
    left: i32,
    top: i32,
    width: u32,
    height: u32,
) -> bool {
    target
        .is_none_or(|(x, y, w, h)| left == x && top == y && width as i32 == w && height as i32 == h)
}

unsafe fn to_rgb(base: *const u8, pitch: usize, width: u32, height: u32, bgra: bool) -> Vec<u8> {
    let row_bytes = width as usize * 4;
    let mut out = vec![0u8; width as usize * height as usize * 3];
    for y in 0..height as usize {
        let row = unsafe { std::slice::from_raw_parts(base.add(y * pitch), row_bytes) };
        let start = y * width as usize * 3;
        for (dst, pixel) in out[start..start + row_bytes / 4 * 3]
            .chunks_exact_mut(3)
            .zip(row.chunks_exact(4))
        {
            if bgra {
                dst[0] = pixel[2];
                dst[1] = pixel[1];
                dst[2] = pixel[0];
            } else {
                dst[0] = pixel[0];
                dst[1] = pixel[1];
                dst[2] = pixel[2];
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::matches_target;

    #[test]
    fn a_monitor_with_negative_coordinates_matches_its_output() {
        assert!(matches_target(
            Some((-1920, 0, 1920, 1080)),
            -1920,
            0,
            1920,
            1080
        ));
        assert!(!matches_target(
            Some((-1920, 0, 1920, 1080)),
            0,
            0,
            1920,
            1080
        ));
        assert!(matches_target(None, 0, 0, 1920, 1080));
    }
}
