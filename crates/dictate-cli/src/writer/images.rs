// SPDX-License-Identifier: AGPL-3.0-only
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{DynamicImage, ImageFormat};

use super::web;

const MAX_SIDE: u32 = 12_000;
const MIN_SIDE: u32 = 64;
const MAX_FILE_CHARS: usize = 48;

pub struct Found {
    pub source: String,
    pub width: u32,
    pub height: u32,
    format: ImageFormat,
    image: DynamicImage,
    bytes: Vec<u8>,
}

pub fn find(query: &str, keep: &dyn Fn() -> bool) -> Result<Found, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("find_image needs a description of the image.".to_string());
    }
    let urls = web::image_candidates(query, keep)?;
    let mut last_error = String::new();
    for url in urls.iter().take(12) {
        if !keep() {
            return Err("The writer stopped.".to_string());
        }
        let bytes = match web::download_image(url, keep) {
            Ok(bytes) => bytes,
            Err(error) => {
                last_error = error;
                continue;
            }
        };
        let Some((format, image)) = decode(&bytes) else {
            last_error = "not a PNG or JPEG image".to_string();
            continue;
        };
        let (width, height) = (image.width(), image.height());
        if width < MIN_SIDE || height < MIN_SIDE {
            last_error = "the image is too small".to_string();
            continue;
        }
        return Ok(Found {
            source: url.clone(),
            width,
            height,
            format,
            image,
            bytes,
        });
    }
    Err(format!(
        "no usable image could be downloaded for \"{query}\" ({last_error})."
    ))
}

fn decode(bytes: &[u8]) -> Option<(ImageFormat, DynamicImage)> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let format = reader.format()?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
        return None;
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(192 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?;
    Some((format, image))
}

pub fn clipboard_pixels(found: &Found) -> (usize, usize, Vec<u8>) {
    let rgba = found.image.to_rgba8();
    (found.width as usize, found.height as usize, rgba.into_raw())
}

pub fn save(found: &Found, query: &str, raw_path: Option<&str>) -> Result<PathBuf, String> {
    let (target, format) = destination(found, query, raw_path)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("the image folder could not be created: {error}"))?;
    }
    let written = if format == ImageFormat::Jpeg && found.format == ImageFormat::Jpeg
        || format == ImageFormat::Png && found.format == ImageFormat::Png
    {
        fs::write(&target, &found.bytes)
            .map_err(|error| format!("the image could not be saved: {error}"))
    } else if format == ImageFormat::Jpeg {
        DynamicImage::ImageRgb8(found.image.to_rgb8())
            .save_with_format(&target, ImageFormat::Jpeg)
            .map_err(|error| format!("the image could not be saved: {error}"))
    } else {
        found
            .image
            .save_with_format(&target, ImageFormat::Png)
            .map_err(|error| format!("the image could not be saved: {error}"))
    };
    written?;
    Ok(target)
}

fn destination(
    found: &Found,
    query: &str,
    raw_path: Option<&str>,
) -> Result<(PathBuf, ImageFormat), String> {
    let mut target = match raw_path.map(str::trim).filter(|path| !path.is_empty()) {
        Some(raw) => {
            let path = crate::pc::resolve_path(raw)?;
            let trailing = raw.ends_with('/') || raw.ends_with('\\');
            let named_file = !trailing
                && path
                    .file_name()
                    .map(|name| Path::new(name).extension().is_some())
                    .unwrap_or(false);
            if path.is_dir() || trailing || !named_file {
                path.join(file_name(query, found.format))
            } else {
                path
            }
        }
        None => crate::pc::resolve_path("Pictures")?
            .join("Murmur")
            .join(file_name(query, found.format)),
    };
    let extension = target
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase());
    let format = match extension.as_deref() {
        Some("png") => ImageFormat::Png,
        Some("jpg") | Some("jpeg") => ImageFormat::Jpeg,
        Some(other) => {
            return Err(format!(
                "images can only be saved as .png or .jpg, not .{other}."
            ))
        }
        None => {
            target.set_extension(extension_for(found.format));
            found.format
        }
    };
    Ok((unique_path(target), format))
}

fn extension_for(format: ImageFormat) -> &'static str {
    if format == ImageFormat::Png {
        "png"
    } else {
        "jpg"
    }
}

fn file_name(query: &str, format: ImageFormat) -> String {
    let mut slug = String::new();
    let mut gap = false;
    for character in query.trim().chars() {
        if character.is_alphanumeric() {
            if gap && !slug.is_empty() {
                slug.push('-');
            }
            gap = false;
            for lower in character.to_lowercase() {
                if slug.chars().count() < MAX_FILE_CHARS {
                    slug.push(lower);
                }
            }
        } else {
            gap = true;
        }
    }
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "image" } else { slug };
    let reserved = [
        "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
        "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
    ];
    let slug = if reserved.contains(&slug) {
        format!("{slug}-image")
    } else {
        slug.to_string()
    };
    format!("{slug}.{}", extension_for(format))
}

fn unique_path(target: PathBuf) -> PathBuf {
    if !target.exists() {
        return target;
    }
    let parent = target.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = target
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("image")
        .to_string();
    let extension = target
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("jpg")
        .to_string();
    for number in 2..1000 {
        let candidate = parent.join(format!("{stem}-{number}.{extension}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    target
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Found {
        let image = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            80,
            60,
            image::Rgba([200, 40, 10, 255]),
        ));
        let mut bytes = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        Found {
            source: "https://example.com/panda.png".to_string(),
            width: 80,
            height: 60,
            format: ImageFormat::Png,
            image,
            bytes,
        }
    }

    #[test]
    fn a_png_decodes_and_becomes_clipboard_pixels() {
        let found = sample();
        let (format, image) = decode(&found.bytes).unwrap();
        assert_eq!(format, ImageFormat::Png);
        assert_eq!((image.width(), image.height()), (80, 60));
        let (width, height, pixels) = clipboard_pixels(&found);
        assert_eq!((width, height), (80, 60));
        assert_eq!(pixels.len(), 80 * 60 * 4);
        assert_eq!(&pixels[..4], &[200, 40, 10, 255]);
    }

    #[test]
    fn saved_images_get_a_clean_unique_name_and_a_real_format() {
        let found = sample();
        let root = std::env::temp_dir().join(format!("dictate-images-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let folder = root.join("Escolhidos");
        fs::create_dir_all(&folder).unwrap();
        let first = save(
            &found,
            "Panda vermelho!",
            Some(&folder.display().to_string()),
        )
        .unwrap();
        assert_eq!(first.file_name().unwrap(), "panda-vermelho.png");
        let second = save(
            &found,
            "Panda vermelho!",
            Some(&folder.display().to_string()),
        )
        .unwrap();
        assert_eq!(second.file_name().unwrap(), "panda-vermelho-2.png");
        let jpeg = save(
            &found,
            "Panda vermelho",
            Some(&folder.join("foto.jpg").display().to_string()),
        )
        .unwrap();
        assert_eq!(fs::read(&jpeg).unwrap()[..2], [0xff, 0xd8]);
        let bad = save(
            &found,
            "Panda",
            Some(&folder.join("foto.gif").display().to_string()),
        );
        assert!(bad.is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
