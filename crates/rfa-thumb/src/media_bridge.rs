//! MediaBridge integration for video thumbnails, audio covers, and APK icons.

use rfa_api::{Bitmap, MAX_BITMAP_BYTES, MediaBridge};

/// Extension trait for MediaBridge to provide typed thumbnail sources.
pub trait MediaBridgeExt {
    /// Gets a video thumbnail at the given timestamp.
    fn video_thumbnail(&self, uri: &str, max_px: u32, timestamp_ms: u64) -> Option<Bitmap>;

    /// Gets an audio cover/album art.
    fn audio_cover(&self, uri: &str, max_px: u32) -> Option<Bitmap>;

    /// Gets an APK icon.
    fn apk_icon(&self, uri: &str, max_px: u32) -> Option<Bitmap>;
}

/// Source type for media thumbnails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaThumbnailSource {
    Video,
    Audio,
    Apk,
    Generic,
}

/// Gets a thumbnail from MediaBridge based on source type.
pub fn get_media_thumbnail(
    bridge: &dyn MediaBridge,
    uri: &str,
    max_px: u32,
) -> Result<Option<Bitmap>, crate::decode::DecodeError> {
    // Try generic thumbnail first
    if let Some(bitmap) = bridge.thumbnail(uri, max_px) {
        return Ok(Some(bitmap));
    }

    // Try with type-specific prefixes
    let prefixes = ["video://", "audio://", "apk://"];
    for prefix in &prefixes {
        let prefixed_uri = format!("{}{}", prefix, uri);
        if let Some(bitmap) = bridge.thumbnail(&prefixed_uri, max_px) {
            return Ok(Some(bitmap));
        }
    }

    Ok(None)
}

/// Validates that a bitmap meets size constraints.
pub fn validate_bitmap(bitmap: &Bitmap, max_dimension: u32) -> bool {
    if bitmap.width() == 0 || bitmap.height() == 0 {
        return false;
    }
    if bitmap.width() > max_dimension || bitmap.height() > max_dimension {
        return false;
    }
    if bitmap.byte_len() > MAX_BITMAP_BYTES {
        return false;
    }
    true
}

/// Scales a bitmap down if it exceeds max_dimension.
pub fn scale_bitmap_if_needed(bitmap: Bitmap, max_dimension: u32) -> Bitmap {
    if bitmap.width() <= max_dimension && bitmap.height() <= max_dimension {
        return bitmap;
    }

    let (target_width, target_height) =
        compute_target_size(bitmap.width(), bitmap.height(), max_dimension);
    let rgba = match bitmap.data() {
        rfa_api::BitmapData::Rgba8(bytes) => bytes.clone(),
        rfa_api::BitmapData::Encoded(_) => {
            // Can't scale encoded without decoding; return original
            return bitmap;
        }
    };

    let Some(img) =
        image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(bitmap.width(), bitmap.height(), rgba)
    else {
        // Defensive: malformed RGBA buffer (dimension/byte-count mismatch).
        // Return the original bitmap instead of panicking.
        return bitmap;
    };
    let resized = image::imageops::resize(
        &img,
        target_width,
        target_height,
        image::imageops::FilterType::Triangle,
    );
    let pixels = resized.into_raw();
    Bitmap::new_rgba8(target_width, target_height, pixels).unwrap_or(bitmap)
}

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

/// Fake MediaBridge for testing that returns video/audio/APK thumbnails.
#[derive(Clone, Default)]
pub struct FakeMediaBridgeExt {
    // Simple implementation without external dependencies
}

impl FakeMediaBridgeExt {
    pub fn new() -> Self {
        Self::default()
    }
}

impl MediaBridge for FakeMediaBridgeExt {
    fn thumbnail(&self, uri: &str, max_px: u32) -> Option<Bitmap> {
        if max_px == 0 || uri.contains("missing") {
            return None;
        }
        let edge = if max_px >= 2 { 2u32 } else { 1u32 };
        let mut pixels = Vec::with_capacity((edge * edge * 4) as usize);
        for y in 0..edge {
            for x in 0..edge {
                pixels.extend_from_slice(&[
                    (0xE8u32 + x * 16) as u8,
                    (0x62u32 + y * 16) as u8,
                    0x2C,
                    0xFF,
                ]);
            }
        }
        Bitmap::new_rgba8(edge, edge, pixels)
    }
}

impl MediaBridgeExt for FakeMediaBridgeExt {
    fn video_thumbnail(&self, _uri: &str, max_px: u32, _timestamp_ms: u64) -> Option<Bitmap> {
        // Return a distinctive video placeholder (blue-ish)
        let edge = if max_px >= 4 { 4 } else { 2 };
        let mut pixels = Vec::with_capacity((edge * edge * 4) as usize);
        for _y in 0..edge {
            for _x in 0..edge {
                pixels.extend_from_slice(&[0x2C, 0x62, 0xE8, 0xFF]);
            }
        }
        Bitmap::new_rgba8(edge, edge, pixels)
    }

    fn audio_cover(&self, _uri: &str, max_px: u32) -> Option<Bitmap> {
        // Green-ish for audio
        let edge = if max_px >= 4 { 4 } else { 2 };
        let mut pixels = Vec::with_capacity((edge * edge * 4) as usize);
        for _y in 0..edge {
            for _x in 0..edge {
                pixels.extend_from_slice(&[0x2C, 0xE8, 0x62, 0xFF]);
            }
        }
        Bitmap::new_rgba8(edge, edge, pixels)
    }

    fn apk_icon(&self, _uri: &str, max_px: u32) -> Option<Bitmap> {
        // Orange-ish for APK
        let edge = if max_px >= 4 { 4 } else { 2 };
        let mut pixels = Vec::with_capacity((edge * edge * 4) as usize);
        for _y in 0..edge {
            for _x in 0..edge {
                pixels.extend_from_slice(&[0xE8, 0x62, 0x2C, 0xFF]);
            }
        }
        Bitmap::new_rgba8(edge, edge, pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_api::Bitmap;

    #[test]
    fn media_bridge_ext_basic() {
        let bridge = FakeMediaBridgeExt::new();
        let bitmap = bridge.thumbnail("test://video.mp4", 128).unwrap();
        assert_eq!(bitmap.width(), 2);
        assert_eq!(bitmap.height(), 2);
    }

    #[test]
    fn video_thumbnail_distinct_color() {
        let bridge = FakeMediaBridgeExt::new();
        let bitmap = bridge.video_thumbnail("test.mp4", 128, 0).unwrap();
        // Should be blue-ish
        let rgba = match bitmap.data() {
            rfa_api::BitmapData::Rgba8(bytes) => bytes,
            _ => panic!("Expected RGBA8"),
        };
        assert_eq!(rgba[0], 0x2C); // R
        assert_eq!(rgba[1], 0x62); // G
        assert_eq!(rgba[2], 0xE8); // B
        assert_eq!(rgba[3], 0xFF); // A
    }

    #[test]
    fn audio_cover_distinct_color() {
        let bridge = FakeMediaBridgeExt::new();
        let bitmap = bridge.audio_cover("test.mp3", 128).unwrap();
        let rgba = match bitmap.data() {
            rfa_api::BitmapData::Rgba8(bytes) => bytes,
            _ => panic!("Expected RGBA8"),
        };
        assert_eq!(rgba[0], 0x2C);
        assert_eq!(rgba[1], 0xE8);
        assert_eq!(rgba[2], 0x62);
    }

    #[test]
    fn apk_icon_distinct_color() {
        let bridge = FakeMediaBridgeExt::new();
        let bitmap = bridge.apk_icon("test.apk", 128).unwrap();
        let rgba = match bitmap.data() {
            rfa_api::BitmapData::Rgba8(bytes) => bytes,
            _ => panic!("Expected RGBA8"),
        };
        assert_eq!(rgba[0], 0xE8);
        assert_eq!(rgba[1], 0x62);
        assert_eq!(rgba[2], 0x2C);
    }

    #[test]
    fn validate_bitmap_checks() {
        let bitmap = Bitmap::new_rgba8(100, 100, vec![255; 40000]).unwrap();
        assert!(validate_bitmap(&bitmap, 256));
        assert!(!validate_bitmap(&bitmap, 50)); // Too large
        // Zero width returns None from constructor
        let zero_width = Bitmap::new_rgba8(0, 100, vec![]);
        assert!(zero_width.is_none());
        // Or test with valid bitmap but zero width check
        let small = Bitmap::new_rgba8(1, 1, vec![255; 4]).unwrap();
        assert!(!validate_bitmap(&small, 0)); // Zero max_dimension
    }

    #[test]
    fn scale_bitmap_down() {
        let bitmap = Bitmap::new_rgba8(512, 256, vec![128; 512 * 256 * 4]).unwrap();
        let scaled = scale_bitmap_if_needed(bitmap, 256);
        assert_eq!(scaled.width(), 256);
        assert_eq!(scaled.height(), 128);
    }

    #[test]
    fn scale_bitmap_unchanged_if_small() {
        let bitmap = Bitmap::new_rgba8(128, 128, vec![128; 128 * 128 * 4]).unwrap();
        let scaled = scale_bitmap_if_needed(bitmap, 256);
        assert_eq!(scaled.width(), 128);
        assert_eq!(scaled.height(), 128);
    }
}
