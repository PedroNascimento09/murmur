// SPDX-License-Identifier: AGPL-3.0-only

pub const MAX_SIDE: u32 = 1280;
const MAX_SOURCE_SIDE: i32 = 8000;
const MAX_OCR_LINES: usize = 40;
const OCR_LINE_CHARS: usize = 160;

pub struct Capture {
    pub origin_x: i32,
    pub origin_y: i32,
    pub full_width: u32,
    pub full_height: u32,
    pub width: u32,
    pub height: u32,
    pub jpeg: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OcrLine {
    pub text: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Capture {
    fn to_screen_x(&self, x: f64) -> i32 {
        let scale = if self.full_width == 0 {
            1.0
        } else {
            f64::from(self.width) / f64::from(self.full_width)
        };
        let local = if scale > 0.0 { x / scale } else { x };
        self.origin_x + local.round() as i32
    }

    fn to_screen_y(&self, y: f64) -> i32 {
        let scale = if self.full_height == 0 {
            1.0
        } else {
            f64::from(self.height) / f64::from(self.full_height)
        };
        let local = if scale > 0.0 { y / scale } else { y };
        self.origin_y + local.round() as i32
    }

    fn map_line(&self, poll: OcrLine) -> OcrLine {
        let left = self.to_screen_x(f64::from(poll.x));
        let top = self.to_screen_y(f64::from(poll.y));
        let right = self.to_screen_x(f64::from(poll.x + poll.width));
        let bottom = self.to_screen_y(f64::from(poll.y + poll.height));
        OcrLine {
            text: poll.text,
            x: left,
            y: top,
            width: (right - left).max(1),
            height: (bottom - top).max(1),
        }
    }
}

#[cfg(windows)]
pub fn capture(window: usize) -> Result<Capture, String> {
    imp::capture(window)
}

#[cfg(not(windows))]
pub fn capture(_window: usize) -> Result<Capture, String> {
    Err("Taking a screenshot is Windows only for now.".to_string())
}

#[cfg(windows)]
pub fn ocr(capture: &Capture) -> Result<Vec<OcrLine>, String> {
    let raw = imp::ocr(&capture.jpeg)?;
    let lines: Vec<OcrLine> = raw
        .into_iter()
        .take(MAX_OCR_LINES)
        .map(|line| capture.map_line(line))
        .collect();
    Ok(lines)
}

#[cfg(not(windows))]
pub fn ocr(_capture: &Capture) -> Result<Vec<OcrLine>, String> {
    Err("Local OCR is Windows only for now.".to_string())
}

pub fn describe_ocr(capture: &Capture, question: &str, lines: &[OcrLine]) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "No vision model is active, so Murmur took a local screenshot ({}x{}) and ran Windows OCR. Question: {}\n",
        capture.full_width, capture.full_height, question
    ));
    if lines.is_empty() {
        out.push_str("OCR found no text in this window. To see images, colours or scenes, set a vision-capable provider or turn Vision on for the current model.");
        return out;
    }
    out.push_str("Visible text, with clickable centre coordinates in screen pixels:\n");
    let mut index = 0usize;
    for line in lines {
        let text: String = line.text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            continue;
        }
        index += 1;
        let text: String = text.chars().take(OCR_LINE_CHARS).collect();
        let centre_x = line.x + line.width / 2;
        let centre_y = line.y + line.height / 2;
        out.push_str(&format!(
            "#ocr{index} \"{text}\" @({centre_x}, {centre_y}) rect {},{},{},{}\n",
            line.x, line.y, line.width, line.height
        ));
    }
    out.push_str("Use click_at(x,y) with a centre point to click a line, or annotate with x,y,width,height (or shape circle) to mark it. OCR only reads text; it cannot see pictures or colours.");
    out.trim_end().to_string()
}

#[cfg(windows)]
mod imp {
    use super::{Capture, OcrLine, MAX_SIDE, MAX_SOURCE_SIDE};
    use image::imageops::FilterType;
    use image::{DynamicImage, RgbaImage};
    use windows::Graphics::Imaging::BitmapDecoder;
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT,
        DIB_RGB_COLORS, HGDIOBJ, ROP_CODE, SRCCOPY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsIconic, IsWindowVisible};

    #[link(name = "user32")]
    extern "system" {
        fn PrintWindow(
            hwnd: *mut core::ffi::c_void,
            hdc: *mut core::ffi::c_void,
            flags: u32,
        ) -> i32;
    }

    fn encode(image: RgbaImage, origin_x: i32, origin_y: i32) -> Result<Capture, String> {
        let (full_width, full_height) = image.dimensions();
        let longest = full_width.max(full_height);
        let resized;
        let view: &RgbaImage = if longest > MAX_SIDE {
            let ratio = f64::from(MAX_SIDE) / f64::from(longest);
            let width = ((f64::from(full_width) * ratio).round() as u32).max(1);
            let height = ((f64::from(full_height) * ratio).round() as u32).max(1);
            resized = image::imageops::resize(&image, width, height, FilterType::Triangle);
            &resized
        } else {
            &image
        };
        let (width, height) = view.dimensions();
        let mut jpeg = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 84);
        encoder
            .encode_image(&DynamicImage::ImageRgba8(view.clone()))
            .map_err(|error| format!("the screenshot could not be encoded: {error}"))?;
        Ok(Capture {
            origin_x,
            origin_y,
            full_width,
            full_height,
            width,
            height,
            jpeg,
        })
    }

    pub(super) fn capture(window: usize) -> Result<Capture, String> {
        if window == 0 {
            return Err("There is no window to capture.".to_string());
        }
        let hwnd = HWND(window as *mut core::ffi::c_void);
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() {
                return Err("The window is not visible.".to_string());
            }
            if IsIconic(hwnd).as_bool() {
                return Err("The window is minimized.".to_string());
            }
            let mut rect = RECT::default();
            GetWindowRect(hwnd, &mut rect)
                .map_err(|error| format!("The window size could not be read: {error}"))?;
            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;
            if width <= 0 || height <= 0 {
                return Err("The window has no size.".to_string());
            }
            if width > MAX_SOURCE_SIDE || height > MAX_SOURCE_SIDE {
                return Err("The window is too large to capture.".to_string());
            }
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
            let mut drawn = PrintWindow(hwnd.0, memory.0, 2) != 0;
            if !drawn {
                drawn = BitBlt(
                    memory,
                    0,
                    0,
                    width,
                    height,
                    Some(screen),
                    rect.left,
                    rect.top,
                    ROP_CODE(SRCCOPY.0 | CAPTUREBLT.0),
                )
                .is_ok();
            }
            if !drawn {
                SelectObject(memory, old);
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
                let _ = DeleteDC(memory);
                ReleaseDC(None, screen);
                return Err("The window could not be captured.".to_string());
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
                Some(pixels.as_mut_ptr() as *mut core::ffi::c_void),
                &mut info,
                DIB_RGB_COLORS,
            );
            SelectObject(memory, old);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(memory);
            ReleaseDC(None, screen);
            if lines <= 0 {
                return Err("The window could not be captured.".to_string());
            }
            for pixel in pixels.chunks_exact_mut(4) {
                pixel.swap(0, 2);
                pixel[3] = 255;
            }
            let image = RgbaImage::from_raw(width as u32, height as u32, pixels)
                .ok_or_else(|| "The screenshot could not be read.".to_string())?;
            encode(image, rect.left, rect.top)
        }
    }

    pub(super) fn ocr(jpeg: &[u8]) -> Result<Vec<OcrLine>, String> {
        let stream = InMemoryRandomAccessStream::new()
            .map_err(|error| format!("The OCR stream could not be opened: {error}"))?;
        let writer = DataWriter::CreateDataWriter(&stream)
            .map_err(|error| format!("The screenshot could not be prepared for OCR: {error}"))?;
        writer
            .WriteBytes(jpeg)
            .map_err(|error| format!("The screenshot could not be prepared for OCR: {error}"))?;
        writer
            .FlushAsync()
            .and_then(|operation| operation.join())
            .map_err(|error| format!("The screenshot could not be prepared for OCR: {error}"))?;
        let _ = writer.DetachStream();
        stream
            .Seek(0)
            .map_err(|error| format!("The screenshot could not be read for OCR: {error}"))?;
        let decoder = BitmapDecoder::CreateAsync(&stream)
            .and_then(|operation| operation.join())
            .map_err(|error| format!("The screenshot could not be decoded: {error}"))?;
        let bitmap = decoder
            .GetSoftwareBitmapAsync()
            .and_then(|operation| operation.join())
            .map_err(|error| format!("The screenshot could not be decoded: {error}"))?;
        let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| {
            "Windows OCR is not available. Install a language pack or use a vision model."
                .to_string()
        })?;
        let result = engine
            .RecognizeAsync(&bitmap)
            .and_then(|operation| operation.join())
            .map_err(|error| format!("Windows OCR failed: {error}"))?;
        let lines = result
            .Lines()
            .map_err(|error| format!("Windows OCR failed: {error}"))?;
        let count = lines
            .Size()
            .map_err(|error| format!("Windows OCR failed: {error}"))?;
        let mut out = Vec::new();
        for index in 0..count {
            let line = lines
                .GetAt(index)
                .map_err(|error| format!("Windows OCR failed: {error}"))?;
            let text = line
                .Text()
                .map_err(|error| format!("Windows OCR failed: {error}"))?
                .to_string();
            if text.trim().is_empty() {
                continue;
            }
            let words = line
                .Words()
                .map_err(|error| format!("Windows OCR failed: {error}"))?;
            let word_count = words
                .Size()
                .map_err(|error| format!("Windows OCR failed: {error}"))?;
            let mut left = f32::MAX;
            let mut top = f32::MAX;
            let mut right = f32::MIN;
            let mut bottom = f32::MIN;
            for word_index in 0..word_count {
                let word = words
                    .GetAt(word_index)
                    .map_err(|error| format!("Windows OCR failed: {error}"))?;
                let rect = word
                    .BoundingRect()
                    .map_err(|error| format!("Windows OCR failed: {error}"))?;
                left = left.min(rect.X);
                top = top.min(rect.Y);
                right = right.max(rect.X + rect.Width);
                bottom = bottom.max(rect.Y + rect.Height);
            }
            if right <= left || bottom <= top {
                continue;
            }
            out.push(OcrLine {
                text,
                x: left.round() as i32,
                y: top.round() as i32,
                width: (right - left).round().max(1.0) as i32,
                height: (bottom - top).round().max(1.0) as i32,
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::{describe_ocr, Capture, OcrLine};

    fn capture() -> Capture {
        Capture {
            origin_x: 100,
            origin_y: 50,
            full_width: 2000,
            full_height: 1000,
            width: 1000,
            height: 500,
            jpeg: Vec::new(),
        }
    }

    #[test]
    fn ocr_lines_carry_short_ids_and_clickable_centres() {
        let frame = capture();
        let lines = vec![
            OcrLine {
                text: "  Play   video ".to_string(),
                x: 400,
                y: 660,
                width: 40,
                height: 40,
            },
            OcrLine {
                text: "Pause".to_string(),
                x: 500,
                y: 700,
                width: 60,
                height: 20,
            },
        ];
        let text = describe_ocr(&frame, "where is play?", &lines);
        assert!(text.contains("#ocr1 \"Play video\" @(420, 680)"), "{text}");
        assert!(text.contains("#ocr2 \"Pause\" @(530, 710)"), "{text}");
        assert!(text.contains("rect 400,660,40,40"), "{text}");
        assert!(text.contains("click_at(x,y)"), "{text}");
    }

    #[test]
    fn ocr_coordinates_map_from_scaled_capture_to_physical_screen() {
        let frame = capture();
        let mapped = frame.map_line(OcrLine {
            text: "Play".to_string(),
            x: 20,
            y: 10,
            width: 40,
            height: 20,
        });
        assert_eq!(mapped.x, 140);
        assert_eq!(mapped.y, 70);
        assert_eq!(mapped.width, 80);
        assert_eq!(mapped.height, 40);
    }

    #[test]
    fn empty_ocr_says_how_to_get_vision() {
        let text = describe_ocr(&capture(), "what is this?", &[]);
        assert!(text.contains("OCR found no text"));
        assert!(text.contains("vision-capable provider"));
    }
}
