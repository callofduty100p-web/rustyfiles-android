//! Bounded image preview decoder with zoom/pan state and explicit buffer release.

use image::imageops::FilterType;
use rfa_api::{CancelToken, ReadAt};

use crate::PreviewError;

/// Default maximum encoded image bytes read into memory before decoding (24 MiB).
pub const MAX_ENCODED_IMAGE_BYTES: usize = 24 * 1024 * 1024;
/// Default maximum decoded edge length (pixels). Large 4K images are downsampled
/// to fit within this bound so memory stays predictable on mobile devices.
pub const DEFAULT_MAX_EDGE: u32 = 2048;

/// Viewport transform for pinch-zoom and pan gestures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageViewport {
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
}

impl Default for ImageViewport {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
        }
    }
}

// Comparisons against zoom == 1.0 are intentional: zoom is clamped to
// [MIN_ZOOM, MAX_ZOOM] and panning is only enabled above the default zoom.
#[allow(clippy::float_cmp)]
impl ImageViewport {
    pub const MIN_ZOOM: f32 = 1.0;
    pub const MAX_ZOOM: f32 = 6.0;

    pub fn set_zoom(&mut self, zoom: f32) {
        self.zoom = zoom.clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        if (self.zoom - 1.0).abs() < f32::EPSILON {
            self.pan_x = 0.0;
            self.pan_y = 0.0;
        }
    }

    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        if self.zoom > 1.0 {
            self.pan_x += dx;
            self.pan_y += dy;
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Decoded RGBA8 preview buffer that can be explicitly released on dismissal.
#[derive(Debug)]
pub struct ImagePreview {
    pub source_width: u32,
    pub source_height: u32,
    pub width: u32,
    pub height: u32,
    pub viewport: ImageViewport,
    rgba: Option<Vec<u8>>,
}

impl ImagePreview {
    /// Bytes currently held by the decoded pixel buffer.
    pub fn buffer_bytes(&self) -> usize {
        self.rgba.as_ref().map_or(0, Vec::len)
    }

    /// Read-only access to RGBA8 pixels (if not yet released).
    pub fn pixels(&self) -> Option<&[u8]> {
        self.rgba.as_deref()
    }

    /// Release the full decode buffer immediately (called when preview closes).
    pub fn release(&mut self) {
        if let Some(mut buf) = self.rgba.take() {
            buf.clear();
            buf.shrink_to_fit();
        }
    }
}

impl Drop for ImagePreview {
    fn drop(&mut self) {
        self.release();
    }
}

/// Read and decode an image with strict encoded-size and pixel-edge bounds.
pub fn decode_image_preview(
    reader: &mut dyn ReadAt,
    max_encoded_bytes: usize,
    max_edge: u32,
    cancel: &CancelToken,
) -> Result<ImagePreview, PreviewError> {
    if cancel.is_cancelled() {
        return Err(PreviewError::Cancelled);
    }

    let encoded_limit = max_encoded_bytes.min(MAX_ENCODED_IMAGE_BYTES);
    let mut encoded = Vec::new();
    let mut chunk = [0u8; 32 * 1024];
    let mut offset = 0u64;

    loop {
        if cancel.is_cancelled() {
            return Err(PreviewError::Cancelled);
        }
        let n = reader.read_at(offset, &mut chunk)?;
        if n == 0 {
            break;
        }
        if encoded.len() + n > encoded_limit {
            return Err(PreviewError::LimitExceeded {
                limit_bytes: encoded_limit,
            });
        }
        encoded.extend_from_slice(&chunk[..n]);
        offset += n as u64;
    }

    if cancel.is_cancelled() {
        return Err(PreviewError::Cancelled);
    }

    let decoded =
        image::load_from_memory(&encoded).map_err(|e| PreviewError::ImageDecode(e.to_string()))?;
    drop(encoded);

    let source_width = decoded.width();
    let source_height = decoded.height();

    let max_edge = max_edge.max(1);
    let final_img = if source_width > max_edge || source_height > max_edge {
        decoded.resize(max_edge, max_edge, FilterType::Triangle)
    } else {
        decoded
    };

    if cancel.is_cancelled() {
        return Err(PreviewError::Cancelled);
    }

    let rgba = final_img.to_rgba8();
    let (width, height) = rgba.dimensions();

    Ok(ImagePreview {
        source_width,
        source_height,
        width,
        height,
        viewport: ImageViewport::default(),
        rgba: Some(rgba.into_raw()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_api::FsError;
    use std::io::Cursor;

    struct BytesReader(Vec<u8>);

    impl ReadAt for BytesReader {
        fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, FsError> {
            let start = offset as usize;
            if start >= self.0.len() {
                return Ok(0);
            }
            let n = buf.len().min(self.0.len() - start);
            buf[..n].copy_from_slice(&self.0[start..start + n]);
            Ok(n)
        }
    }

    #[test]
    fn downsamples_and_releases_buffer_on_close() {
        let img = image::RgbImage::new(64, 32);
        let dynamic = image::DynamicImage::ImageRgb8(img);
        let mut png = Vec::new();
        dynamic
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();

        let mut reader = BytesReader(png);
        let mut preview = decode_image_preview(
            &mut reader,
            MAX_ENCODED_IMAGE_BYTES,
            32,
            &CancelToken::new(),
        )
        .unwrap();

        assert_eq!((preview.source_width, preview.source_height), (64, 32));
        assert_eq!((preview.width, preview.height), (32, 16));
        assert_eq!(preview.buffer_bytes(), 32 * 16 * 4);

        preview.viewport.set_zoom(2.5);
        preview.viewport.pan_by(10.0, -5.0);
        preview.viewport.reset();
        assert_eq!(preview.viewport, ImageViewport::default());

        preview.release();
        assert_eq!(preview.buffer_bytes(), 0);
        assert!(preview.pixels().is_none());
    }

    #[test]
    fn returns_image_decode_error_on_corrupt_bytes() {
        let mut reader = BytesReader(b"not an image at all".to_vec());
        let err = decode_image_preview(
            &mut reader,
            MAX_ENCODED_IMAGE_BYTES,
            2048,
            &CancelToken::new(),
        )
        .unwrap_err();
        assert!(matches!(err, PreviewError::ImageDecode(_)));
    }
}
