//! Failure placeholders for when thumbnail decoding fails.

use crate::decode::DecodeError;
use crate::request::ThumbSource;
use image::{ImageBuffer, Rgba};
use rfa_api::Bitmap;

/// Kind of placeholder to generate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceholderKind {
    /// Generic image placeholder (corrupt/unsupported image).
    Image,
    /// Video placeholder (video thumbnail extraction failed).
    Video,
    /// Audio placeholder (cover art extraction failed).
    Audio,
    /// APK placeholder (icon extraction failed).
    Apk,
    /// Archive entry placeholder.
    Archive,
    /// Cancelled request.
    Cancelled,
    /// Unknown/other error.
    Unknown,
}

impl PlaceholderKind {
    /// Determines placeholder kind from source and error.
    pub fn from_source(source: &ThumbSource, error: &DecodeError) -> Self {
        match source {
            ThumbSource::FilePath { .. } => match error {
                DecodeError::UnsupportedFormat => PlaceholderKind::Image,
                DecodeError::DimensionsTooLarge(_, _, _) => PlaceholderKind::Image,
                DecodeError::OutputTooLarge(_, _) => PlaceholderKind::Image,
                DecodeError::ExifError(_) => PlaceholderKind::Image,
                DecodeError::ImageFormat(_) => PlaceholderKind::Image,
                DecodeError::Io(_) => PlaceholderKind::Image,
                DecodeError::EmptyInput => PlaceholderKind::Image,
            },
            ThumbSource::MediaBridge { uri } => {
                if uri.starts_with("video://")
                    || uri.ends_with(".mp4")
                    || uri.ends_with(".mov")
                    || uri.ends_with(".avi")
                    || uri.ends_with(".mkv")
                {
                    PlaceholderKind::Video
                } else if uri.starts_with("audio://")
                    || uri.ends_with(".mp3")
                    || uri.ends_with(".flac")
                    || uri.ends_with(".ogg")
                    || uri.ends_with(".m4a")
                {
                    PlaceholderKind::Audio
                } else if uri.starts_with("apk://") || uri.ends_with(".apk") {
                    PlaceholderKind::Apk
                } else {
                    PlaceholderKind::Unknown
                }
            }
            ThumbSource::ArchiveEntry { .. } => PlaceholderKind::Archive,
            ThumbSource::Synthetic { .. } => PlaceholderKind::Unknown,
        }
    }

    /// Returns the base color for this placeholder kind (R, G, B).
    pub fn base_color(&self) -> (u8, u8, u8) {
        match self {
            PlaceholderKind::Image => (0x88, 0x88, 0x88),   // Gray
            PlaceholderKind::Video => (0x2C, 0x62, 0xE8),   // Blue
            PlaceholderKind::Audio => (0x2C, 0xE8, 0x62),   // Green
            PlaceholderKind::Apk => (0xE8, 0x62, 0x2C),     // Orange
            PlaceholderKind::Archive => (0xA0, 0x52, 0x2D), // Brown
            PlaceholderKind::Cancelled => (0x66, 0x66, 0x66), // Dark gray
            PlaceholderKind::Unknown => (0x99, 0x99, 0x99), // Light gray
        }
    }

    /// Returns an optional icon identifier for UI overlay.
    pub fn icon_name(&self) -> Option<&'static str> {
        match self {
            PlaceholderKind::Image => Some("image-broken"),
            PlaceholderKind::Video => Some("video"),
            PlaceholderKind::Audio => Some("music"),
            PlaceholderKind::Apk => Some("android"),
            PlaceholderKind::Archive => Some("archive"),
            PlaceholderKind::Cancelled => Some("cancel"),
            PlaceholderKind::Unknown => Some("help"),
        }
    }
}

/// Generates a placeholder bitmap for the given kind and size.
pub fn generate_placeholder(kind: PlaceholderKind, max_dimension: u32) -> Bitmap {
    // Cap placeholder size; clamp to at least 1px so a zero max dimension never
    // produces an invalid (0x0) bitmap.
    let size = max_dimension.clamp(1, 128);
    let (r, g, b) = kind.base_color();

    let mut img = ImageBuffer::new(size, size);

    // Fill with base color
    for y in 0..size {
        for x in 0..size {
            // Add a subtle pattern for visual distinction
            let pattern = if (x / 8 + y / 8) % 2 == 0 { 0x10 } else { 0 };
            let pr = r.saturating_add(pattern);
            let pg = g.saturating_add(pattern);
            let pb = b.saturating_add(pattern);
            img.put_pixel(x, y, Rgba([pr, pg, pb, 0xFF]));
        }
    }

    // Draw a simple icon indicator in the center
    draw_kind_indicator(&mut img, kind, size);

    let pixels = img.into_raw();
    // `size` is in 1..=128 and `img` always yields size*size*4 bytes, so this
    // cannot fail; fall back to a 1x1 opaque pixel if that invariant changes.
    Bitmap::new_rgba8(size, size, pixels)
        .or_else(|| Bitmap::new_rgba8(1, 1, vec![0, 0, 0, 255]))
        .expect("1x1 RGBA bitmap is always valid")
}

/// Draws a simple visual indicator for the placeholder kind.
fn draw_kind_indicator(img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>, kind: PlaceholderKind, size: u32) {
    let center_x = size / 2;
    let center_y = size / 2;
    let indicator_size = (size / 4).max(8);

    let (r, g, b) = match kind {
        PlaceholderKind::Image => (0xFF, 0xFF, 0xFF), // White cross
        PlaceholderKind::Video => (0xFF, 0xFF, 0xFF), // White triangle
        PlaceholderKind::Audio => (0xFF, 0xFF, 0xFF), // White note
        PlaceholderKind::Apk => (0xFF, 0xFF, 0xFF),   // White robot-ish
        PlaceholderKind::Archive => (0xFF, 0xFF, 0xFF), // White box
        PlaceholderKind::Cancelled => (0xFF, 0x00, 0x00), // Red X
        PlaceholderKind::Unknown => (0xFF, 0xFF, 0x00), // Yellow ?
    };

    match kind {
        PlaceholderKind::Image => {
            // Draw an X (broken image)
            let half = indicator_size / 2;
            for i in 0..indicator_size {
                let x1 = center_x.saturating_sub(half) + i;
                let y1 = center_y.saturating_sub(half) + i;
                let x2 = center_x.saturating_sub(half) + i;
                let y2 = center_y + half - i;
                if x1 < size && y1 < size {
                    img.put_pixel(x1, y1, Rgba([r, g, b, 0xFF]));
                }
                if x2 < size && y2 < size {
                    img.put_pixel(x2, y2, Rgba([r, g, b, 0xFF]));
                }
            }
        }
        PlaceholderKind::Video => {
            // Draw a play triangle
            let half = indicator_size / 2;
            for dy in 0..=half {
                let width = half - dy;
                for dx in 0..=width {
                    let x = center_x.saturating_sub(half) + dy;
                    let y1 = center_y.saturating_sub(width) + dx;
                    let y2 = center_y + width - dx;
                    if x < size && y1 < size {
                        img.put_pixel(x, y1, Rgba([r, g, b, 0xFF]));
                    }
                    if x < size && y2 < size {
                        img.put_pixel(x, y2, Rgba([r, g, b, 0xFF]));
                    }
                }
            }
        }
        PlaceholderKind::Audio => {
            // Draw a music note (simplified)
            let half = indicator_size / 2;
            let x = center_x;
            for y in center_y.saturating_sub(half)..=center_y + half {
                if x < size && y < size {
                    img.put_pixel(x, y, Rgba([r, g, b, 0xFF]));
                }
            }
            // Note head
            for dy in 0..=2 {
                for dx in 0..=2 {
                    let x = center_x + half - 2 + dx;
                    let y = center_y + half - 2 + dy;
                    if x < size && y < size {
                        img.put_pixel(x, y, Rgba([r, g, b, 0xFF]));
                    }
                }
            }
        }
        PlaceholderKind::Apk => {
            // Draw a simple Android-ish shape (robot head)
            let half = indicator_size / 2;
            for dy in 0..=half {
                let width = half - dy / 2;
                for dx in 0..=width {
                    let x1 = center_x.saturating_sub(width) + dx;
                    let x2 = center_x + width - dx;
                    let y = center_y.saturating_sub(half) + dy;
                    if x1 < size && y < size {
                        img.put_pixel(x1, y, Rgba([r, g, b, 0xFF]));
                    }
                    if x2 < size && y < size {
                        img.put_pixel(x2, y, Rgba([r, g, b, 0xFF]));
                    }
                }
            }
            // Antennae
            for i in 0..3 {
                let x = center_x.saturating_sub(2) + i;
                let y = center_y.saturating_sub(half).saturating_sub(2 + i);
                if x < size && y < size {
                    img.put_pixel(x, y, Rgba([r, g, b, 0xFF]));
                }
            }
        }
        PlaceholderKind::Archive => {
            // Draw a box
            let half = indicator_size / 2;
            let x1 = center_x.saturating_sub(half);
            let x2 = center_x + half;
            let y1 = center_y.saturating_sub(half);
            let y2 = center_y + half;
            for x in x1..=x2 {
                if x < size && y1 < size {
                    img.put_pixel(x, y1, Rgba([r, g, b, 0xFF]));
                }
                if x < size && y2 < size {
                    img.put_pixel(x, y2, Rgba([r, g, b, 0xFF]));
                }
            }
            for y in y1..=y2 {
                if x1 < size && y < size {
                    img.put_pixel(x1, y, Rgba([r, g, b, 0xFF]));
                }
                if x2 < size && y < size {
                    img.put_pixel(x2, y, Rgba([r, g, b, 0xFF]));
                }
            }
        }
        PlaceholderKind::Cancelled => {
            // Draw an X (red)
            let half = indicator_size / 2;
            for i in 0..indicator_size {
                let x1 = center_x.saturating_sub(half) + i;
                let y1 = center_y.saturating_sub(half) + i;
                let x2 = center_x.saturating_sub(half) + i;
                let y2 = center_y + half - i;
                if x1 < size && y1 < size {
                    img.put_pixel(x1, y1, Rgba([r, g, b, 0xFF]));
                }
                if x2 < size && y2 < size {
                    img.put_pixel(x2, y2, Rgba([r, g, b, 0xFF]));
                }
            }
        }
        PlaceholderKind::Unknown => {
            // Draw a question mark
            let half = indicator_size / 2;
            let x = center_x;
            for y in center_y.saturating_sub(half)..=center_y {
                if x < size && y < size {
                    img.put_pixel(x, y, Rgba([r, g, b, 0xFF]));
                }
            }
            // Dot
            let x = center_x;
            let y = center_y + half + 2;
            if x < size && y < size {
                img.put_pixel(x, y, Rgba([r, g, b, 0xFF]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::DecodeError;

    #[test]
    fn placeholder_kind_from_source() {
        assert_eq!(
            PlaceholderKind::from_source(
                &ThumbSource::FilePath {
                    path: "test.jpg".into()
                },
                &DecodeError::UnsupportedFormat
            ),
            PlaceholderKind::Image
        );
        assert_eq!(
            PlaceholderKind::from_source(
                &ThumbSource::MediaBridge {
                    uri: "video://test.mp4".into()
                },
                &DecodeError::UnsupportedFormat
            ),
            PlaceholderKind::Video
        );
        assert_eq!(
            PlaceholderKind::from_source(
                &ThumbSource::MediaBridge {
                    uri: "audio://test.mp3".into()
                },
                &DecodeError::UnsupportedFormat
            ),
            PlaceholderKind::Audio
        );
        assert_eq!(
            PlaceholderKind::from_source(
                &ThumbSource::MediaBridge {
                    uri: "apk://test.apk".into()
                },
                &DecodeError::UnsupportedFormat
            ),
            PlaceholderKind::Apk
        );
        assert_eq!(
            PlaceholderKind::from_source(
                &ThumbSource::ArchiveEntry {
                    archive_path: "a.zip".into(),
                    entry_path: "b.jpg".into()
                },
                &DecodeError::UnsupportedFormat
            ),
            PlaceholderKind::Archive
        );
    }

    #[test]
    fn placeholder_base_colors() {
        assert_eq!(PlaceholderKind::Image.base_color(), (0x88, 0x88, 0x88));
        assert_eq!(PlaceholderKind::Video.base_color(), (0x2C, 0x62, 0xE8));
        assert_eq!(PlaceholderKind::Audio.base_color(), (0x2C, 0xE8, 0x62));
        assert_eq!(PlaceholderKind::Apk.base_color(), (0xE8, 0x62, 0x2C));
        assert_eq!(PlaceholderKind::Archive.base_color(), (0xA0, 0x52, 0x2D));
        assert_eq!(PlaceholderKind::Cancelled.base_color(), (0x66, 0x66, 0x66));
        assert_eq!(PlaceholderKind::Unknown.base_color(), (0x99, 0x99, 0x99));
    }

    #[test]
    fn placeholder_icon_names() {
        assert_eq!(PlaceholderKind::Image.icon_name(), Some("image-broken"));
        assert_eq!(PlaceholderKind::Video.icon_name(), Some("video"));
        assert_eq!(PlaceholderKind::Audio.icon_name(), Some("music"));
        assert_eq!(PlaceholderKind::Apk.icon_name(), Some("android"));
        assert_eq!(PlaceholderKind::Archive.icon_name(), Some("archive"));
        assert_eq!(PlaceholderKind::Cancelled.icon_name(), Some("cancel"));
        assert_eq!(PlaceholderKind::Unknown.icon_name(), Some("help"));
    }

    #[test]
    fn generate_placeholder_valid_bitmap() {
        let bmp = generate_placeholder(PlaceholderKind::Image, 64);
        assert_eq!(bmp.width(), 64);
        assert_eq!(bmp.height(), 64);
        assert_eq!(bmp.byte_len(), 64 * 64 * 4);
    }

    #[test]
    fn generate_placeholder_capped_size() {
        let bmp = generate_placeholder(PlaceholderKind::Video, 512);
        assert_eq!(bmp.width(), 128); // Capped at 128
        assert_eq!(bmp.height(), 128);
    }

    #[test]
    fn placeholder_has_pattern() {
        let bmp = generate_placeholder(PlaceholderKind::Image, 32);
        let rgba = match bmp.data() {
            rfa_api::BitmapData::Rgba8(bytes) => bytes,
            _ => panic!("Expected RGBA8"),
        };
        // Should have variation due to pattern
        let first = rgba[0];
        let has_diff = rgba.iter().any(|&b| b != first);
        assert!(has_diff);
    }
}
