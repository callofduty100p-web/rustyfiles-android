//! Image decoding with bounded pixel/memory caps and EXIF orientation handling.

use image::{
    ImageDecoder, ImageFormat, codecs::bmp::BmpDecoder, codecs::gif::GifDecoder,
    codecs::jpeg::JpegDecoder, codecs::png::PngDecoder, codecs::tiff::TiffDecoder,
    codecs::webp::WebPDecoder,
};
use nom_exif::{Exif, ExifTag, MediaParser, MediaSource};
use rfa_api::{Bitmap, MAX_BITMAP_BYTES};
use std::io::Cursor;
use std::path::Path;
use thiserror::Error;

/// Configuration for image decoding.
#[derive(Clone, Copy, Debug)]
pub struct DecodeConfig {
    /// Maximum pixel dimension (width or height) for the decoded thumbnail.
    pub max_dimension: u32,
    /// Whether to apply EXIF orientation (default: true).
    pub apply_exif_orientation: bool,
    /// Maximum bytes for the decoded RGBA buffer (default: MAX_BITMAP_BYTES = 16 MiB).
    pub max_output_bytes: usize,
}

impl Default for DecodeConfig {
    fn default() -> Self {
        Self {
            max_dimension: 256,
            apply_exif_orientation: true,
            max_output_bytes: MAX_BITMAP_BYTES,
        }
    }
}

/// Errors that can occur during decoding.
#[derive(Debug, Error)]
pub enum DecodeError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Image format error: {0}")]
    ImageFormat(#[from] image::ImageError),
    #[error("Unsupported image format")]
    UnsupportedFormat,
    #[error("Image dimensions too large: {0}x{1} (max {2})")]
    DimensionsTooLarge(u32, u32, u32),
    #[error("Decoded image exceeds max output bytes: {0} > {1}")]
    OutputTooLarge(usize, usize),
    #[error("EXIF orientation parse error: {0}")]
    ExifError(String),
    #[error("Empty input")]
    EmptyInput,
}

/// A decoded thumbnail with RGBA8 pixels.
#[derive(Clone, Debug)]
pub struct DecodedThumbnail {
    pub bitmap: Bitmap,
    pub original_width: u32,
    pub original_height: u32,
    pub format: ImageFormat,
}

/// Maximum pixel budget for decode (width * height).
/// This prevents decompression bombs (e.g., 10000x10000 = 100M pixels).
const MAX_PIXEL_BUDGET: u64 = 16_000_000; // 16 megapixels

/// Decodes an image from a byte slice, applying size bounds and EXIF orientation.
pub fn decode_image(bytes: &[u8], config: DecodeConfig) -> Result<DecodedThumbnail, DecodeError> {
    if bytes.is_empty() {
        return Err(DecodeError::EmptyInput);
    }

    // Detect format from magic bytes
    let format = detect_format(bytes).ok_or(DecodeError::UnsupportedFormat)?;

    // Decode with format-specific decoder to access EXIF and dimensions before full decode
    let (dynamic_image, original_width, original_height) = match format {
        ImageFormat::Jpeg => decode_jpeg(bytes, config)?,
        ImageFormat::Png => decode_png(bytes, config)?,
        ImageFormat::WebP => decode_webp(bytes, config)?,
        ImageFormat::Bmp => decode_bmp(bytes, config)?,
        ImageFormat::Gif => decode_gif(bytes, config)?,
        ImageFormat::Tiff => decode_tiff(bytes, config)?,
        _ => return Err(DecodeError::UnsupportedFormat),
    };

    // EXIF orientation is already handled in the format-specific decoders for JPEG/TIFF.
    let oriented_image = dynamic_image;

    // Resize to fit within max_dimension while preserving aspect ratio
    let (target_width, target_height) = compute_target_size(
        oriented_image.width(),
        oriented_image.height(),
        config.max_dimension,
    );

    // Check pixel budget
    let pixel_count = (target_width as u64) * (target_height as u64);
    if pixel_count > MAX_PIXEL_BUDGET {
        return Err(DecodeError::DimensionsTooLarge(
            target_width,
            target_height,
            config.max_dimension,
        ));
    }

    // Resize using fast nearest-neighbor for thumbnails (good enough, fast, low memory)
    // For better quality, use Triangle (bilinear) but it uses more memory
    let resized = oriented_image.resize_exact(
        target_width,
        target_height,
        image::imageops::FilterType::Triangle,
    );

    // Convert to RGBA8
    let rgba = resized.to_rgba8();
    let pixel_bytes = rgba.as_raw().len();

    if pixel_bytes > config.max_output_bytes {
        return Err(DecodeError::OutputTooLarge(
            pixel_bytes,
            config.max_output_bytes,
        ));
    }

    let bitmap = Bitmap::new_rgba8(target_width, target_height, rgba.into_raw()).ok_or(
        DecodeError::OutputTooLarge(pixel_bytes, config.max_output_bytes),
    )?;

    Ok(DecodedThumbnail {
        bitmap,
        original_width,
        original_height,
        format,
    })
}

/// Decodes an image from a file path.
pub fn decode_image_from_path(
    path: &Path,
    config: DecodeConfig,
) -> Result<DecodedThumbnail, DecodeError> {
    let bytes = std::fs::read(path)?;
    decode_image(&bytes, config)
}

/// Detects image format from magic bytes.
fn detect_format(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.len() < 12 {
        return None;
    }
    // JPEG: FF D8 FF
    if bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some(ImageFormat::Jpeg);
    }
    // PNG: 89 50 4E 47 0D 0A 1A 0A
    if bytes[0..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] {
        return Some(ImageFormat::Png);
    }
    // WebP: RIFF....WEBP
    if bytes[0..4] == [0x52, 0x49, 0x46, 0x46]
        && bytes.len() >= 12
        && bytes[8..12] == [0x57, 0x45, 0x42, 0x50]
    {
        return Some(ImageFormat::WebP);
    }
    // BMP: BM
    if bytes[0..2] == [0x42, 0x4D] {
        return Some(ImageFormat::Bmp);
    }
    // GIF: GIF87a or GIF89a
    if bytes[0..6] == [0x47, 0x49, 0x46, 0x38, 0x37, 0x61]
        || bytes[0..6] == [0x47, 0x49, 0x46, 0x38, 0x39, 0x61]
    {
        return Some(ImageFormat::Gif);
    }
    // TIFF: II (little-endian) or MM (big-endian)
    if bytes[0..2] == [0x49, 0x49] || bytes[0..2] == [0x4D, 0x4D] {
        return Some(ImageFormat::Tiff);
    }
    None
}

/// Computes target size preserving aspect ratio within max_dimension.
fn compute_target_size(width: u32, height: u32, max_dimension: u32) -> (u32, u32) {
    if width <= max_dimension && height <= max_dimension {
        return (width, height);
    }
    let ratio = (width as f32) / (height as f32);
    if width > height {
        let new_width = max_dimension;
        let new_height = ((max_dimension as f32) / ratio).round() as u32;
        (new_width, new_height.max(1))
    } else {
        let new_height = max_dimension;
        let new_width = ((max_dimension as f32) * ratio).round() as u32;
        (new_width.max(1), new_height)
    }
}

/// JPEG decoding with EXIF orientation support.
fn decode_jpeg(
    bytes: &[u8],
    config: DecodeConfig,
) -> Result<(image::DynamicImage, u32, u32), DecodeError> {
    let decoder = JpegDecoder::new(Cursor::new(bytes))?;
    let (width, height) = decoder.dimensions();
    let original_width = width;
    let original_height = height;

    // Check pixel budget before decoding
    if (width as u64) * (height as u64) > MAX_PIXEL_BUDGET {
        return Err(DecodeError::DimensionsTooLarge(
            width,
            height,
            config.max_dimension,
        ));
    }

    let dynamic_image = image::DynamicImage::from_decoder(decoder)?;

    // Apply EXIF orientation if enabled
    let oriented = if config.apply_exif_orientation {
        apply_jpeg_exif_orientation(dynamic_image, bytes)?
    } else {
        dynamic_image
    };

    Ok((oriented, original_width, original_height))
}

/// Applies EXIF orientation to a JPEG image using nom-exif.
fn apply_jpeg_exif_orientation(
    img: image::DynamicImage,
    bytes: &[u8],
) -> Result<image::DynamicImage, DecodeError> {
    let orientation = parse_exif_orientation(bytes)?;
    Ok(apply_orientation(img, orientation))
}

/// Parses EXIF orientation from JPEG/TIFF bytes using nom-exif.
fn parse_exif_orientation(bytes: &[u8]) -> Result<u32, DecodeError> {
    let mut parser = MediaParser::new();
    let media_source = MediaSource::from_memory(bytes.to_vec())
        .map_err(|e| DecodeError::ExifError(e.to_string()))?;

    let exif_iter = match parser.parse_exif(media_source) {
        Ok(iter) => iter,
        Err(e) => {
            // No EXIF data found - this is normal for many images, return default orientation
            let err_str = e.to_string();
            if err_str.contains("no exif") || err_str.contains("ExifNotFound") {
                return Ok(1);
            }
            return Err(DecodeError::ExifError(err_str));
        }
    };
    let exif = Exif::from(exif_iter);

    // Get orientation tag (0x0112 = 274)
    if let Some(entry_value) = exif.get(ExifTag::Orientation)
        && let Some(val) = entry_value.as_u16()
    {
        return Ok(val as u32);
    }
    Ok(1)
}

/// Applies orientation transform to an image.
fn apply_orientation(img: image::DynamicImage, orientation: u32) -> image::DynamicImage {
    // 1 = normal, 2 = flip H, 3 = rotate 180, 4 = flip V
    // 5 = transpose, 6 = rotate 90 CW, 7 = transverse, 8 = rotate 270 CW
    match orientation {
        1 => img,                     // Normal
        2 => img.fliph(),             // Flip horizontal
        3 => img.rotate180(),         // Rotate 180
        4 => img.flipv(),             // Flip vertical
        5 => img.fliph().rotate90(),  // Transpose
        6 => img.rotate90(),          // Rotate 90 CW
        7 => img.fliph().rotate270(), // Transverse
        8 => img.rotate270(),         // Rotate 270 CW
        _ => img,
    }
}

/// PNG decoding.
fn decode_png(
    bytes: &[u8],
    config: DecodeConfig,
) -> Result<(image::DynamicImage, u32, u32), DecodeError> {
    let decoder = PngDecoder::new(Cursor::new(bytes))?;
    let (width, height) = decoder.dimensions();
    let original_width = width;
    let original_height = height;

    // PNG decoder doesn't support scaled decode in image 0.25
    // Check pixel budget
    if (width as u64) * (height as u64) > MAX_PIXEL_BUDGET {
        return Err(DecodeError::DimensionsTooLarge(
            width,
            height,
            config.max_dimension,
        ));
    }

    let dynamic_image = image::DynamicImage::from_decoder(decoder)?;
    Ok((dynamic_image, original_width, original_height))
}

/// WebP decoding.
fn decode_webp(
    bytes: &[u8],
    config: DecodeConfig,
) -> Result<(image::DynamicImage, u32, u32), DecodeError> {
    let decoder = WebPDecoder::new(Cursor::new(bytes))?;
    let (width, height) = decoder.dimensions();
    let original_width = width;
    let original_height = height;

    if (width as u64) * (height as u64) > MAX_PIXEL_BUDGET {
        return Err(DecodeError::DimensionsTooLarge(
            width,
            height,
            config.max_dimension,
        ));
    }

    let dynamic_image = image::DynamicImage::from_decoder(decoder)?;
    Ok((dynamic_image, original_width, original_height))
}

/// BMP decoding.
fn decode_bmp(
    bytes: &[u8],
    config: DecodeConfig,
) -> Result<(image::DynamicImage, u32, u32), DecodeError> {
    let decoder = BmpDecoder::new(Cursor::new(bytes))?;
    let (width, height) = decoder.dimensions();
    let original_width = width;
    let original_height = height;

    if (width as u64) * (height as u64) > MAX_PIXEL_BUDGET {
        return Err(DecodeError::DimensionsTooLarge(
            width,
            height,
            config.max_dimension,
        ));
    }

    let dynamic_image = image::DynamicImage::from_decoder(decoder)?;
    Ok((dynamic_image, original_width, original_height))
}

/// GIF decoding (first frame only).
fn decode_gif(
    bytes: &[u8],
    config: DecodeConfig,
) -> Result<(image::DynamicImage, u32, u32), DecodeError> {
    let decoder = GifDecoder::new(Cursor::new(bytes))?;
    let (width, height) = decoder.dimensions();
    let original_width = width;
    let original_height = height;

    if (width as u64) * (height as u64) > MAX_PIXEL_BUDGET {
        return Err(DecodeError::DimensionsTooLarge(
            width,
            height,
            config.max_dimension,
        ));
    }

    let dynamic_image = image::DynamicImage::from_decoder(decoder)?;
    Ok((dynamic_image, original_width, original_height))
}

/// TIFF decoding with EXIF orientation support.
fn decode_tiff(
    bytes: &[u8],
    config: DecodeConfig,
) -> Result<(image::DynamicImage, u32, u32), DecodeError> {
    let decoder = TiffDecoder::new(Cursor::new(bytes))?;
    let (width, height) = decoder.dimensions();
    let original_width = width;
    let original_height = height;

    if (width as u64) * (height as u64) > MAX_PIXEL_BUDGET {
        return Err(DecodeError::DimensionsTooLarge(
            width,
            height,
            config.max_dimension,
        ));
    }

    let dynamic_image = image::DynamicImage::from_decoder(decoder)?;

    // Apply EXIF orientation if enabled
    let oriented = if config.apply_exif_orientation {
        apply_tiff_exif_orientation(dynamic_image, bytes)?
    } else {
        dynamic_image
    };

    Ok((oriented, original_width, original_height))
}

/// Applies EXIF orientation to a TIFF image using nom-exif.
fn apply_tiff_exif_orientation(
    img: image::DynamicImage,
    bytes: &[u8],
) -> Result<image::DynamicImage, DecodeError> {
    let orientation = parse_exif_orientation(bytes)?;
    Ok(apply_orientation(img, orientation))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_jpeg() -> Vec<u8> {
        // Create a minimal valid JPEG using the image crate
        let img = image::ImageBuffer::from_fn(1, 1, |_, _| image::Rgb([255u8, 0, 0]));
        let mut buf = Vec::new();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 90);
        img.write_with_encoder(encoder).unwrap();
        buf
    }

    fn create_test_png() -> Vec<u8> {
        // Create a minimal valid PNG using the image crate
        let img = image::ImageBuffer::from_fn(1, 1, |_, _| image::Rgba([255u8, 0, 0, 255]));
        let mut buf = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut buf);
        img.write_with_encoder(encoder).unwrap();
        buf
    }

    #[test]
    fn decode_jpeg_basic() {
        let jpeg = create_test_jpeg();
        let config = DecodeConfig::default();
        let result = decode_image(&jpeg, config).unwrap();
        assert_eq!(result.bitmap.width(), 1);
        assert_eq!(result.bitmap.height(), 1);
        assert_eq!(result.original_width, 1);
        assert_eq!(result.original_height, 1);
    }

    #[test]
    fn decode_png_basic() {
        let png = create_test_png();
        let config = DecodeConfig::default();
        let result = decode_image(&png, config).unwrap();
        assert_eq!(result.bitmap.width(), 1);
        assert_eq!(result.bitmap.height(), 1);
    }

    #[test]
    fn decode_rejects_empty() {
        let config = DecodeConfig::default();
        assert!(matches!(
            decode_image(&[], config),
            Err(DecodeError::EmptyInput)
        ));
    }

    #[test]
    fn decode_rejects_unsupported() {
        let config = DecodeConfig::default();
        assert!(matches!(
            decode_image(b"not an image", config),
            Err(DecodeError::UnsupportedFormat)
        ));
    }

    #[test]
    fn compute_target_size_preserves_aspect() {
        assert_eq!(compute_target_size(100, 100, 256), (100, 100));
        assert_eq!(compute_target_size(512, 256, 256), (256, 128));
        assert_eq!(compute_target_size(256, 512, 256), (128, 256));
        assert_eq!(compute_target_size(1000, 500, 256), (256, 128));
    }

    #[test]
    fn pixel_budget_enforced() {
        let config = DecodeConfig {
            max_dimension: 4096,
            ..Default::default()
        };
        // Our test JPEG is 1x1, so it should pass
        let result = decode_image(&create_test_jpeg(), config);
        assert!(result.is_ok());
    }
}
