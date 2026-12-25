// SPDX-License-Identifier: AGPL-3.0-only
use std::sync::Arc;
use std::time::Instant;

use image::RgbImage;

use super::dirty;
use super::ring::{Crop, Shot, Source};
use crate::screen::Rect;

const CROP_QUALITY: u8 = 80;
const FULL_QUALITY: u8 = 75;
const RING_SIDE: u32 = 1024;

pub(super) struct RawFrame {
    pub(super) origin_x: i32,
    pub(super) origin_y: i32,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) dirty: Vec<Rect>,
    pub(super) rgb: Vec<u8>,
}

fn encode(image: &RgbImage, quality: u8) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
    encoder
        .encode_image(image)
        .map_err(|error| format!("the screen frame could not be encoded: {error}"))?;
    Ok(out)
}

fn fit(image: &RgbImage, max_side: u32) -> RgbImage {
    let (width, height) = image.dimensions();
    let longest = width.max(height);
    if longest <= max_side {
        return image.clone();
    }
    let ratio = f64::from(max_side) / f64::from(longest);
    let scaled_width = (((f64::from(width) * ratio).round() as u32).max(1)).min(width);
    let scaled_height = (((f64::from(height) * ratio).round() as u32).max(1)).min(height);
    let source = image.as_raw();
    let stride = width as usize * 3;
    let out_width = scaled_width as usize;
    let out_height = scaled_height as usize;
    let mut out = vec![0u8; out_width * out_height * 3];
    for row in 0..out_height {
        let source_row = (row * height as usize / out_height).min(height as usize - 1);
        let line = &source[source_row * stride..];
        for column in 0..out_width {
            let source_column = (column * width as usize / out_width).min(width as usize - 1);
            let pixel = &line[source_column * 3..source_column * 3 + 3];
            let target = (row * out_width + column) * 3;
            out[target..target + 3].copy_from_slice(pixel);
        }
    }
    RgbImage::from_raw(scaled_width, scaled_height, out)
        .unwrap_or_else(|| RgbImage::new(scaled_width, scaled_height))
}

pub(crate) fn dhash(image: &RgbImage) -> u64 {
    dhash_rgb(image.width(), image.height(), image.as_raw())
}

pub(crate) fn dhash_rgb(width: u32, height: u32, rgb: &[u8]) -> u64 {
    if width == 0 || height == 0 || rgb.len() < (width as usize * height as usize * 3) {
        return 0;
    }
    let sample = |col: u32, row: u32| -> u32 {
        let x = (((2 * col + 1) * width) / 18).min(width - 1);
        let y = (((2 * row + 1) * height) / 16).min(height - 1);
        let at = (y as usize * width as usize + x as usize) * 3;
        (u32::from(rgb[at]) * 77 + u32::from(rgb[at + 1]) * 150 + u32::from(rgb[at + 2]) * 29) >> 8
    };
    let mut bits = 0u64;
    for row in 0..8 {
        for col in 0..8 {
            bits = (bits << 1) | u64::from(sample(col, row) > sample(col + 1, row));
        }
    }
    bits
}

pub(crate) fn hamming(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

pub(super) fn build_shot(
    raw: RawFrame,
    seq: u64,
    window: usize,
    source: Source,
    reuse_full: Option<Arc<Vec<u8>>>,
) -> Result<Shot, String> {
    let mut image = RgbImage::from_raw(raw.width, raw.height, raw.rgb)
        .ok_or_else(|| "the screen frame has the wrong size".to_string())?;
    crate::vision::blackout_rgb(&mut image, window, raw.origin_x, raw.origin_y);
    let hash = dhash(&image);
    let bounds = Rect {
        x: raw.origin_x,
        y: raw.origin_y,
        width: raw.width as i32,
        height: raw.height as i32,
    };
    let dirty = dirty::coalesce(&raw.dirty, bounds);
    let whole = i64::from(raw.width) * i64::from(raw.height);
    let mut crops = Vec::new();
    for rect in &dirty {
        let area = i64::from(rect.width) * i64::from(rect.height);
        if area * 10 >= whole * 7 {
            continue;
        }
        let x = (rect.x - raw.origin_x).max(0) as u32;
        let y = (rect.y - raw.origin_y).max(0) as u32;
        let width = (rect.width as u32).min(raw.width.saturating_sub(x));
        let height = (rect.height as u32).min(raw.height.saturating_sub(y));
        if width == 0 || height == 0 {
            continue;
        }
        let crop = image::imageops::crop_imm(&image, x, y, width, height).to_image();
        let crop = fit(&crop, crate::vision::MAX_SIDE);
        crops.push(Crop {
            rect: *rect,
            jpeg: Arc::new(encode(&crop, CROP_QUALITY)?),
        });
    }
    let full = match reuse_full {
        Some(jpeg) => jpeg,
        None => {
            let reduced = fit(&image, RING_SIDE);
            Arc::new(encode(&reduced, FULL_QUALITY)?)
        }
    };
    Ok(Shot {
        seq,
        at: Instant::now(),
        source,
        window,
        width: raw.width,
        height: raw.height,
        hash,
        dirty,
        crops,
        full,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32) -> RawFrame {
        let mut rgb = Vec::with_capacity((width * height * 3) as usize);
        for y in 0..height {
            for x in 0..width {
                rgb.extend_from_slice(&[(x * 3) as u8, (y * 5) as u8, 120]);
            }
        }
        RawFrame {
            origin_x: 0,
            origin_y: 0,
            width,
            height,
            dirty: Vec::new(),
            rgb,
        }
    }

    #[test]
    fn dhash_is_stable_for_flat_frames_and_counts_near_duplicates() {
        let flat = RgbImage::from_pixel(90, 80, image::Rgb([120, 120, 120]));
        assert_eq!(dhash(&flat), 0);
        let rising = RgbImage::from_fn(90, 80, |x, _| image::Rgb([(x * 2) as u8, 0, 0]));
        let falling = RgbImage::from_fn(90, 80, |x, _| image::Rgb([((89 - x) * 2) as u8, 0, 0]));
        assert_eq!(dhash(&rising), 0);
        assert_eq!(dhash(&falling), u64::MAX);
        assert_eq!(hamming(dhash(&rising), dhash(&falling)), 64);
        let mut one_cell = rising.clone();
        one_cell.put_pixel(85, 5, image::Rgb([0, 0, 0]));
        let distance = hamming(dhash(&rising), dhash(&one_cell));
        assert!((1..=2).contains(&distance), "distance {distance}");
        assert_eq!(hamming(0b1010, 0b1000), 1);
    }

    #[test]
    fn a_small_frame_keeps_its_size_and_encodes_jpeg() {
        let mut raw = frame(64, 48);
        raw.dirty = vec![Rect {
            x: 16,
            y: 8,
            width: 32,
            height: 24,
        }];
        let shot = build_shot(raw, 7, 42, Source::Dxgi, None).expect("a shot");
        assert_eq!(shot.seq, 7);
        assert_eq!(shot.window, 42);
        assert_eq!((shot.width, shot.height), (64, 48));
        assert_eq!(shot.crops.len(), 1);
        assert_eq!(shot.crops[0].rect.width, 32);
        let decoded = image::load_from_memory(&shot.full).expect("the full frame decodes");
        assert_eq!(decoded.width(), 64);
        assert!(shot.full.len() > 100);
    }

    #[test]
    fn a_large_frame_is_shrunk_to_the_capture_limit() {
        let shot = build_shot(frame(1600, 900), 1, 1, Source::Gdi, None).expect("a shot");
        let decoded = image::load_from_memory(&shot.full).expect("the full frame decodes");
        assert_eq!(decoded.width(), RING_SIDE);
        assert!(decoded.height() < 900);
    }
}
