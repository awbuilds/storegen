// SPDX-License-Identifier: MIT
//! Lightweight PNG/JPEG header inspection without decoding pixels.

use std::path::Path;

use crate::error::{Error, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderFormat {
    Png,
    Jpeg,
}

#[derive(Clone, Copy, Debug)]
pub struct ImageInfo {
    pub format: HeaderFormat,
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
    pub bytes: u64,
}

pub fn inspect(path: &Path) -> Result<ImageInfo> {
    let bytes = std::fs::read(path).map_err(|source| Error::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let info = inspect_bytes(&bytes).map_err(|message| Error::Image {
        path: path.to_path_buf(),
        message,
    })?;
    Ok(info)
}

pub fn inspect_bytes(bytes: &[u8]) -> std::result::Result<ImageInfo, String> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        inspect_png(bytes)
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        inspect_jpeg(bytes)
    } else {
        Err("not a PNG or JPEG file".to_string())
    }
}

fn inspect_png(bytes: &[u8]) -> std::result::Result<ImageInfo, String> {
    if bytes.len() < 33 {
        return Err("truncated PNG header".to_string());
    }
    if &bytes[12..16] != b"IHDR" {
        return Err("PNG does not start with IHDR".to_string());
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().map_err(|_| "bad PNG width")?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().map_err(|_| "bad PNG height")?);
    if width == 0 || height == 0 {
        return Err("PNG has zero dimensions".to_string());
    }
    let colour_type = bytes[25];
    let mut has_alpha = matches!(colour_type, 4 | 6);
    let mut offset = 8usize;
    while offset + 8 <= bytes.len() {
        let len = u32::from_be_bytes(
            bytes[offset..offset + 4]
                .try_into()
                .map_err(|_| "bad PNG chunk length")?,
        ) as usize;
        let kind = &bytes[offset + 4..offset + 8];
        if kind == b"tRNS" {
            has_alpha = true;
        }
        let next = offset
            .checked_add(12)
            .and_then(|v| v.checked_add(len))
            .ok_or_else(|| "PNG chunk length overflow".to_string())?;
        if next > bytes.len() {
            break;
        }
        offset = next;
        if kind == b"IEND" {
            break;
        }
    }
    Ok(ImageInfo {
        format: HeaderFormat::Png,
        width,
        height,
        has_alpha,
        bytes: bytes.len() as u64,
    })
}

fn inspect_jpeg(bytes: &[u8]) -> std::result::Result<ImageInfo, String> {
    let mut index = 2usize;
    while index + 4 <= bytes.len() {
        if bytes[index] != 0xff {
            index += 1;
            continue;
        }
        let marker = bytes[index + 1];
        index += 2;
        if marker == 0xd8 || marker == 0xd9 || (0xd0..=0xd7).contains(&marker) {
            continue;
        }
        if index + 2 > bytes.len() {
            break;
        }
        let len = u16::from_be_bytes([bytes[index], bytes[index + 1]]) as usize;
        if len < 2 || index + len > bytes.len() {
            break;
        }
        let is_sof = matches!(
            marker,
            0xc0 | 0xc1
                | 0xc2
                | 0xc3
                | 0xc5
                | 0xc6
                | 0xc7
                | 0xc9
                | 0xca
                | 0xcb
                | 0xcd
                | 0xce
                | 0xcf
        );
        if is_sof {
            if index + 7 > bytes.len() {
                return Err("truncated JPEG frame header".to_string());
            }
            let height = u16::from_be_bytes([bytes[index + 3], bytes[index + 4]]) as u32;
            let width = u16::from_be_bytes([bytes[index + 5], bytes[index + 6]]) as u32;
            if width == 0 || height == 0 {
                return Err("JPEG has zero dimensions".to_string());
            }
            return Ok(ImageInfo {
                format: HeaderFormat::Jpeg,
                width,
                height,
                has_alpha: false,
                bytes: bytes.len() as u64,
            });
        }
        index += len;
    }
    Err("JPEG has no frame header".to_string())
}

/// Encode a tiny valid PNG for tests and diagnostics.
pub fn tiny_png(width: u32, height: u32, alpha: bool) -> Vec<u8> {
    let colour = if alpha {
        image::ColorType::Rgba8
    } else {
        image::ColorType::Rgb8
    };
    let channels = colour.bytes_per_pixel() as usize;
    let mut pixels = vec![0u8; width as usize * height as usize * channels];
    if alpha {
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
    }
    let mut out = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut out);
    let encoder = image::codecs::png::PngEncoder::new(&mut cursor);
    let _ = image::ImageEncoder::write_image(encoder, &pixels, width, height, colour.into());
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn reads_png_dimensions_and_alpha() {
        let info = inspect_bytes(&tiny_png(12, 34, false)).unwrap();
        assert_eq!((info.width, info.height), (12, 34));
        assert!(!info.has_alpha);
        let info = inspect_bytes(&tiny_png(7, 9, true)).unwrap();
        assert!(info.has_alpha);
    }

    #[test]
    fn rejects_garbage() {
        assert!(inspect_bytes(b"not an image").is_err());
    }

    #[test]
    fn round_trips_through_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.png");
        std::fs::write(&path, tiny_png(2, 3, false)).unwrap();
        let info = inspect(&path).unwrap();
        assert_eq!(info.format, HeaderFormat::Png);
    }
}
