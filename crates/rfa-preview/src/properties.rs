//! Streaming file hashing and property helpers (P4 §Properties, P7 detection).
//!
//! Provides one-pass MD5/SHA-1/SHA-256/SHA-512 hashing over a [`ReadAt`]
//! source, exact/readable size formatting, basic file-property rows, common
//! MIME/format detection and header-only image dimension hooks. Nothing here
//! loads a whole file into memory or blocks; every streaming loop checks the
//! [`CancelToken`].

use std::fmt::Write as _;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rfa_api::{CancelToken, ReadAt};
use sha1::Sha1;
use sha2::{Sha256, Sha512};

use crate::PreviewError;

/// Chunk size used for streaming hashes and dimension scans (64 KiB).
pub const HASH_CHUNK_BYTES: usize = 64 * 1024;
/// Hard ceiling for image-dimension header scanning (512 KiB).
pub const MAX_IMAGE_DIMENSION_SCAN_BYTES: usize = 512 * 1024;

/// Hash algorithm supported by [`hash_selected`] and [`hash_all`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HashAlgorithm {
    Md5,
    Sha1,
    Sha256,
    Sha512,
}

impl HashAlgorithm {
    pub const ALL: [Self; 4] = [Self::Md5, Self::Sha1, Self::Sha256, Self::Sha512];

    pub fn label(self) -> &'static str {
        match self {
            Self::Md5 => "MD5",
            Self::Sha1 => "SHA-1",
            Self::Sha256 => "SHA-256",
            Self::Sha512 => "SHA-512",
        }
    }
}

/// Hash results for one streamed file. Fields are `None` when the algorithm
/// was not requested.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileHashes {
    pub bytes_hashed: u64,
    pub md5: Option<String>,
    pub sha1: Option<String>,
    pub sha256: Option<String>,
    pub sha512: Option<String>,
}

impl FileHashes {
    pub fn get(&self, algorithm: HashAlgorithm) -> Option<&str> {
        match algorithm {
            HashAlgorithm::Md5 => self.md5.as_deref(),
            HashAlgorithm::Sha1 => self.sha1.as_deref(),
            HashAlgorithm::Sha256 => self.sha256.as_deref(),
            HashAlgorithm::Sha512 => self.sha512.as_deref(),
        }
    }

    /// Compares one selected hash with another value (case-insensitive).
    pub fn matches(&self, algorithm: HashAlgorithm, other: &str) -> Option<bool> {
        self.get(algorithm).map(|mine| compare_hashes(mine, other))
    }
}

/// Case-insensitive hash comparison after trimming whitespace.
pub fn compare_hashes(a: &str, b: &str) -> bool {
    let a = a.trim();
    let b = b.trim();
    !a.is_empty() && a.eq_ignore_ascii_case(b)
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

const MD5_SHIFT: [u32; 64] = [
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9,
    14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15,
    21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
];

const MD5_K: [u32; 64] = [
    0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
    0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
    0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
    0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
    0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
    0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
    0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
    0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
];

/// Small pure-Rust MD5 implementation (RFC 1321) used because `md-5` is not
/// in the workspace dependency lockfile. Not for cryptographic use.
#[derive(Clone)]
pub struct Md5 {
    state: [u32; 4],
    buffer: [u8; 64],
    buffer_len: usize,
    total_len: u64,
}

impl Default for Md5 {
    fn default() -> Self {
        Self::new()
    }
}

impl Md5 {
    pub fn new() -> Self {
        Self {
            state: [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476],
            buffer: [0u8; 64],
            buffer_len: 0,
            total_len: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buffer_len > 0 {
            let need = 64 - self.buffer_len;
            let take = need.min(data.len());
            self.buffer[self.buffer_len..self.buffer_len + take].copy_from_slice(&data[..take]);
            self.buffer_len += take;
            data = &data[take..];
            if self.buffer_len == 64 {
                let block = self.buffer;
                self.process_block(&block);
                self.buffer_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.process_block(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buffer_len = data.len();
        }
    }

    pub fn finalize(mut self) -> [u8; 16] {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buffer[self.buffer_len] = 0x80;
        self.buffer_len += 1;
        if self.buffer_len > 56 {
            for byte in &mut self.buffer[self.buffer_len..] {
                *byte = 0;
            }
            let block = self.buffer;
            self.process_block(&block);
            self.buffer_len = 0;
        }
        for byte in &mut self.buffer[self.buffer_len..56] {
            *byte = 0;
        }
        self.buffer[56..64].copy_from_slice(&bit_len.to_le_bytes());
        let block = self.buffer;
        self.process_block(&block);

        let mut out = [0u8; 16];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
        }
        out
    }

    fn process_block(&mut self, block: &[u8; 64]) {
        let mut m = [0u32; 16];
        for (i, word) in m.iter_mut().enumerate() {
            *word = u32::from_le_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }

        let mut a = self.state[0];
        let mut b = self.state[1];
        let mut c = self.state[2];
        let mut d = self.state[3];

        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | (!b & d), i),
                16..=31 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a
                .wrapping_add(f)
                .wrapping_add(MD5_K[i])
                .wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(MD5_SHIFT[i]));
            a = temp;
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
    }
}

struct Hashers {
    md5: Option<Md5>,
    sha1: Option<Sha1>,
    sha256: Option<Sha256>,
    sha512: Option<Sha512>,
}

impl Hashers {
    fn new(algorithms: &[HashAlgorithm]) -> Self {
        let has = |alg: HashAlgorithm| algorithms.contains(&alg);
        Self {
            md5: has(HashAlgorithm::Md5).then(Md5::new),
            sha1: has(HashAlgorithm::Sha1).then(Sha1::new),
            sha256: has(HashAlgorithm::Sha256).then(Sha256::new),
            sha512: has(HashAlgorithm::Sha512).then(Sha512::new),
        }
    }

    fn update(&mut self, chunk: &[u8]) {
        if let Some(hasher) = self.md5.as_mut() {
            hasher.update(chunk);
        }
        if let Some(hasher) = self.sha1.as_mut() {
            hasher.update(chunk);
        }
        if let Some(hasher) = self.sha256.as_mut() {
            hasher.update(chunk);
        }
        if let Some(hasher) = self.sha512.as_mut() {
            hasher.update(chunk);
        }
    }

    fn finalize(self, bytes_hashed: u64) -> FileHashes {
        FileHashes {
            bytes_hashed,
            md5: self.md5.map(|h| hex_encode(&h.finalize())),
            sha1: self.sha1.map(|h| hex_encode(&h.finalize())),
            sha256: self.sha256.map(|h| hex_encode(&h.finalize())),
            sha512: self.sha512.map(|h| hex_encode(&h.finalize())),
        }
    }
}

/// Streams the reader once and computes every selected hash in a single pass.
///
/// `progress` is called with `(bytes_done, total_size_or_bytes_done)`. The
/// loop checks `cancel` before every read and returns [`PreviewError::Cancelled`].
pub fn hash_selected_with_progress(
    reader: &mut dyn ReadAt,
    total_size: u64,
    algorithms: &[HashAlgorithm],
    cancel: &CancelToken,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<FileHashes, PreviewError> {
    let mut hashers = Hashers::new(algorithms);
    let mut buf = vec![0u8; HASH_CHUNK_BYTES];
    let mut pos = 0u64;
    loop {
        if cancel.is_cancelled() {
            return Err(PreviewError::Cancelled);
        }
        let n = reader.read_at(pos, &mut buf)?;
        if n == 0 {
            break;
        }
        hashers.update(&buf[..n]);
        pos = pos.saturating_add(n as u64);
        progress(pos, total_size.max(pos));
    }
    if cancel.is_cancelled() {
        return Err(PreviewError::Cancelled);
    }
    progress(pos, total_size.max(pos));
    Ok(hashers.finalize(pos))
}

/// Computes the selected hashes in one streaming pass.
pub fn hash_selected(
    reader: &mut dyn ReadAt,
    total_size: u64,
    algorithms: &[HashAlgorithm],
    cancel: &CancelToken,
) -> Result<FileHashes, PreviewError> {
    let mut noop = |_done: u64, _total: u64| {};
    hash_selected_with_progress(reader, total_size, algorithms, cancel, &mut noop)
}

/// Computes MD5, SHA-1, SHA-256 and SHA-512 in one streaming pass.
pub fn hash_all(
    reader: &mut dyn ReadAt,
    total_size: u64,
    cancel: &CancelToken,
) -> Result<FileHashes, PreviewError> {
    hash_selected(reader, total_size, &HashAlgorithm::ALL, cancel)
}

/// Computes one hash algorithm and returns its lowercase hex digest.
pub fn hash_reader(
    reader: &mut dyn ReadAt,
    total_size: u64,
    algorithm: HashAlgorithm,
    cancel: &CancelToken,
) -> Result<String, PreviewError> {
    let hashes = hash_selected(reader, total_size, &[algorithm], cancel)?;
    hashes
        .get(algorithm)
        .map(str::to_string)
        .ok_or(PreviewError::BinaryContent)
}

/// Size display convention.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeFormat {
    /// 1024-based units: KiB, MiB, GiB, ...
    Binary,
    /// 1000-based units: KB, MB, GB, ...
    Decimal,
}

impl Default for SizeFormat {
    fn default() -> Self {
        Self::Binary
    }
}

/// Exact byte count with thousands separators, e.g. `"1,048,576 bytes"`.
pub fn format_exact_bytes(bytes: u64) -> String {
    let digits = bytes.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 6);
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (digits.len() - idx) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.push_str(if bytes == 1 { " byte" } else { " bytes" });
    out
}

/// Human-readable size (one decimal place above the base unit).
pub fn format_readable_size(bytes: u64, format: SizeFormat) -> String {
    let (base, units): (u64, &[&str]) = match format {
        SizeFormat::Binary => (
            1024,
            &["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"],
        ),
        SizeFormat::Decimal => (1000, &["B", "KB", "MB", "GB", "TB", "PB", "EB"]),
    };
    if bytes < base {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit_idx = 0usize;
    while value >= base as f64 && unit_idx + 1 < units.len() {
        value /= base as f64;
        unit_idx += 1;
    }
    format!("{value:.1} {}", units[unit_idx])
}

/// Combines exact and readable size, e.g. `"1,048,576 bytes (1.0 MiB)"`.
/// Values below 1024 are returned as the exact count only.
pub fn format_size_with_exact(bytes: u64, format: SizeFormat) -> String {
    if bytes < 1024 {
        format_exact_bytes(bytes)
    } else {
        format!(
            "{} ({})",
            format_exact_bytes(bytes),
            format_readable_size(bytes, format)
        )
    }
}

/// File format detected from magic bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DetectedFormat {
    Jpeg,
    Png,
    Gif,
    WebP,
    Bmp,
    Tiff,
    Pdf,
    Zip,
    Gzip,
    SevenZip,
    Rar,
    Ogg,
    Mp3,
    Mp4,
    Matroska,
    Sqlite,
    Elf,
    Wasm,
}

impl DetectedFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Jpeg => "JPEG",
            Self::Png => "PNG",
            Self::Gif => "GIF",
            Self::WebP => "WebP",
            Self::Bmp => "BMP",
            Self::Tiff => "TIFF",
            Self::Pdf => "PDF",
            Self::Zip => "ZIP",
            Self::Gzip => "GZIP",
            Self::SevenZip => "7z",
            Self::Rar => "RAR",
            Self::Ogg => "Ogg",
            Self::Mp3 => "MP3",
            Self::Mp4 => "MP4",
            Self::Matroska => "Matroska/WebM",
            Self::Sqlite => "SQLite",
            Self::Elf => "ELF",
            Self::Wasm => "WebAssembly",
        }
    }

    pub fn is_image(self) -> bool {
        matches!(
            self,
            Self::Jpeg | Self::Png | Self::Gif | Self::WebP | Self::Bmp | Self::Tiff
        )
    }
}

/// Detects a common file format from the leading bytes (magic signatures).
pub fn detect_format_from_magic(bytes: &[u8]) -> Option<DetectedFormat> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(DetectedFormat::Jpeg);
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some(DetectedFormat::Png);
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(DetectedFormat::Gif);
    }
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(DetectedFormat::WebP);
    }
    if bytes.starts_with(b"BM") {
        return Some(DetectedFormat::Bmp);
    }
    if bytes.starts_with(&[b'I', b'I', 42, 0]) || bytes.starts_with(&[b'M', b'M', 0, 42]) {
        return Some(DetectedFormat::Tiff);
    }
    if bytes.starts_with(b"%PDF-") {
        return Some(DetectedFormat::Pdf);
    }
    if bytes.starts_with(b"PK\x03\x04")
        || bytes.starts_with(b"PK\x05\x06")
        || bytes.starts_with(b"PK\x07\x08")
    {
        return Some(DetectedFormat::Zip);
    }
    if bytes.starts_with(&[0x1F, 0x8B]) {
        return Some(DetectedFormat::Gzip);
    }
    if bytes.starts_with(&[b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C]) {
        return Some(DetectedFormat::SevenZip);
    }
    if bytes.starts_with(b"Rar!\x1A\x07") {
        return Some(DetectedFormat::Rar);
    }
    if bytes.starts_with(b"OggS") {
        return Some(DetectedFormat::Ogg);
    }
    if bytes.starts_with(b"ID3")
        || (bytes.len() >= 2
            && bytes[0] == 0xFF
            && matches!(bytes[1], 0xFB | 0xF3 | 0xF2 | 0xFA))
    {
        return Some(DetectedFormat::Mp3);
    }
    if bytes.len() >= 8 && &bytes[4..8] == b"ftyp" {
        return Some(DetectedFormat::Mp4);
    }
    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some(DetectedFormat::Matroska);
    }
    if bytes.starts_with(b"SQLite format 3\0") {
        return Some(DetectedFormat::Sqlite);
    }
    if bytes.starts_with(&[0x7F, b'E', b'L', b'F']) {
        return Some(DetectedFormat::Elf);
    }
    if bytes.starts_with(b"\0asm") {
        return Some(DetectedFormat::Wasm);
    }
    None
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice = bytes.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u32_be(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset + 4)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_i32_le(bytes: &[u8], offset: usize) -> Option<i32> {
    let slice = bytes.get(offset..offset + 4)?;
    Some(i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u24_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset + 3)?;
    Some(u32::from(slice[0]) | (u32::from(slice[1]) << 8) | (u32::from(slice[2]) << 16))
}

/// Parses image dimensions from a header prefix without decoding pixels.
///
/// Supports PNG, GIF, BMP, JPEG and WebP (VP8/VP8L/VP8X). TIFF and HEIF/AVIF
/// need deeper box/IFD parsing and are left as a follow-up hook.
pub fn image_dimensions_from_bytes(bytes: &[u8]) -> Option<(u32, u32)> {
    match detect_format_from_magic(bytes)? {
        DetectedFormat::Png => {
            if bytes.len() >= 24 && &bytes[12..16] == b"IHDR" {
                let width = read_u32_be(bytes, 16)?;
                let height = read_u32_be(bytes, 20)?;
                if width > 0 && height > 0 {
                    return Some((width, height));
                }
            }
            None
        }
        DetectedFormat::Gif => {
            let width = u32::from(read_u16_le(bytes, 6)?);
            let height = u32::from(read_u16_le(bytes, 8)?);
            if width > 0 && height > 0 {
                Some((width, height))
            } else {
                None
            }
        }
        DetectedFormat::Bmp => {
            if bytes.len() < 22 {
                return None;
            }
            let dib_size = read_u32_le(bytes, 14)?;
            if dib_size == 12 {
                let width = u32::from(read_u16_le(bytes, 18)?);
                let height = u32::from(read_u16_le(bytes, 20)?);
                return (width > 0 && height > 0).then_some((width, height));
            }
            if dib_size < 40 || bytes.len() < 26 {
                return None;
            }
            let width = read_i32_le(bytes, 18)?;
            let height = read_i32_le(bytes, 22)?;
            let width = u32::try_from(width).ok()?;
            let height = u32::try_from(height.unsigned_abs()).ok()?;
            if width > 0 && height > 0 {
                Some((width, height))
            } else {
                None
            }
        }
        DetectedFormat::Jpeg => jpeg_dimensions(bytes),
        DetectedFormat::WebP => webp_dimensions(bytes),
        _ => None,
    }
}

fn jpeg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut pos = 2usize;
    while pos + 1 < bytes.len() {
        if bytes[pos] != 0xFF {
            pos += 1;
            continue;
        }
        while pos < bytes.len() && bytes[pos] == 0xFF {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let marker = bytes[pos];
        pos += 1;
        match marker {
            // Standalone markers without a length field.
            0xD8 | 0x01 | 0xD0..=0xD7 => continue,
            // Start of scan / end of image: no frame header found.
            0xD9 | 0xDA => break,
            _ => {}
        }
        let seg_len = u16::from_be_bytes([*bytes.get(pos)?, *bytes.get(pos + 1)?]) as usize;
        if seg_len < 2 || pos + seg_len > bytes.len() {
            break;
        }
        let is_sof = matches!(
            marker,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
        );
        if is_sof {
            if seg_len < 7 {
                return None;
            }
            let height = u32::from(u16::from_be_bytes([bytes[pos + 3], bytes[pos + 4]]));
            let width = u32::from(u16::from_be_bytes([bytes[pos + 5], bytes[pos + 6]]));
            if width > 0 && height > 0 {
                return Some((width, height));
            }
            return None;
        }
        pos += seg_len;
    }
    None
}

fn webp_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 16 {
        return None;
    }
    match &bytes[12..16] {
        b"VP8X" => {
            let width = read_u24_le(bytes, 24)?.checked_add(1)?;
            let height = read_u24_le(bytes, 27)?.checked_add(1)?;
            Some((width, height))
        }
        b"VP8L" => {
            if bytes.len() < 25 || bytes[20] != 0x2f {
                return None;
            }
            let bits = read_u32_le(bytes, 21)?;
            let width = (bits & 0x3fff) + 1;
            let height = ((bits >> 14) & 0x3fff) + 1;
            Some((width, height))
        }
        b"VP8 " => {
            if bytes.len() < 30 || bytes[23..26] != [0x9d, 0x01, 0x2a] {
                return None;
            }
            let width = u32::from(read_u16_le(bytes, 26)? & 0x3fff);
            let height = u32::from(read_u16_le(bytes, 28)? & 0x3fff);
            if width > 0 && height > 0 {
                Some((width, height))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Streams up to `max_bytes` (clamped to 64..=`MAX_IMAGE_DIMENSION_SCAN_BYTES`)
/// from the reader and parses image dimensions from the accumulated header.
///
/// Returns `Ok(None)` when the format is unsupported or the header was not
/// found within the bound.
pub fn image_dimensions_from_reader(
    reader: &mut dyn ReadAt,
    max_bytes: usize,
    cancel: &CancelToken,
) -> Result<Option<(u32, u32)>, PreviewError> {
    let limit = max_bytes.clamp(64, MAX_IMAGE_DIMENSION_SCAN_BYTES);
    let mut buf = Vec::with_capacity(limit.min(8 * 1024));
    let mut chunk = [0u8; 4096];
    let mut pos = 0u64;
    while buf.len() < limit {
        if cancel.is_cancelled() {
            return Err(PreviewError::Cancelled);
        }
        let want = chunk.len().min(limit - buf.len());
        let n = reader.read_at(pos, &mut chunk[..want])?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        pos = pos.saturating_add(n as u64);
        if let Some(dims) = image_dimensions_from_bytes(&buf) {
            return Ok(Some(dims));
        }
    }
    Ok(image_dimensions_from_bytes(&buf))
}

/// Guesses a MIME type from a file extension (lowercase, without dot).
pub fn guess_mime(extension: &str) -> Option<&'static str> {
    match extension.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" | "jpe" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "bmp" => Some("image/bmp"),
        "tif" | "tiff" => Some("image/tiff"),
        "svg" => Some("image/svg+xml"),
        "ico" => Some("image/x-icon"),
        "heic" | "heif" => Some("image/heif"),
        "avif" => Some("image/avif"),
        "txt" | "text" | "log" | "nfo" => Some("text/plain"),
        "md" | "markdown" | "mdx" => Some("text/markdown"),
        "html" | "htm" | "xhtml" => Some("text/html"),
        "css" => Some("text/css"),
        "js" | "mjs" | "cjs" => Some("text/javascript"),
        "json" | "jsonl" => Some("application/json"),
        "xml" => Some("application/xml"),
        "yaml" | "yml" => Some("application/yaml"),
        "toml" => Some("application/toml"),
        "csv" => Some("text/csv"),
        "pdf" => Some("application/pdf"),
        "zip" => Some("application/zip"),
        "gz" => Some("application/gzip"),
        "7z" => Some("application/x-7z-compressed"),
        "rar" => Some("application/vnd.rar"),
        "tar" => Some("application/x-tar"),
        "mp3" => Some("audio/mpeg"),
        "wav" => Some("audio/wav"),
        "flac" => Some("audio/flac"),
        "ogg" => Some("audio/ogg"),
        "m4a" => Some("audio/mp4"),
        "mp4" => Some("video/mp4"),
        "mkv" => Some("video/x-matroska"),
        "webm" => Some("video/webm"),
        "mov" => Some("video/quicktime"),
        "apk" => Some("application/vnd.android.package-archive"),
        "epub" => Some("application/epub+zip"),
        "doc" => Some("application/msword"),
        "docx" => Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
        "xls" => Some("application/vnd.ms-excel"),
        "xlsx" => Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
        "ppt" => Some("application/vnd.ms-powerpoint"),
        "pptx" => Some("application/vnd.openxmlformats-officedocument.presentationml.presentation"),
        "odt" => Some("application/vnd.oasis.opendocument.text"),
        "ods" => Some("application/vnd.oasis.opendocument.spreadsheet"),
        "odp" => Some("application/vnd.oasis.opendocument.presentation"),
        _ => None,
    }
}

/// Basic metadata-derived properties for one file, folder or link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileProperties {
    pub name: String,
    pub extension: Option<String>,
    pub path: Option<String>,
    pub size_bytes: u64,
    pub is_dir: bool,
    pub is_readonly: bool,
    pub is_hidden: bool,
    pub modified_unix_ms: Option<i64>,
    pub accessed_unix_ms: Option<i64>,
    pub created_unix_ms: Option<i64>,
    pub permissions_octal: Option<u32>,
    pub mime: Option<&'static str>,
    pub detected_format: Option<DetectedFormat>,
    pub image_dimensions: Option<(u32, u32)>,
}

fn system_time_to_unix_ms(time: SystemTime) -> Option<i64> {
    let duration = time.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(duration.as_millis()).ok()
}

/// Builds basic properties from a path and its metadata (no content read).
pub fn properties_from_metadata(path: &Path, metadata: &std::fs::Metadata) -> FileProperties {
    let path_string = path.to_string_lossy().into_owned();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path_string.clone());
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .filter(|e| !e.is_empty());
    let is_dir = metadata.is_dir();
    let is_hidden = name.starts_with('.') && name != "." && name != "..";

    #[cfg(unix)]
    let (is_readonly, permissions_octal) = {
        use std::os::unix::fs::PermissionsExt;
        let mode = metadata.permissions().mode();
        ((mode & 0o222) == 0, Some(mode & 0o7777))
    };
    #[cfg(not(unix))]
    let (is_readonly, permissions_octal) = (metadata.permissions().readonly(), None);

    FileProperties {
        name,
        mime: if is_dir {
            None
        } else {
            extension.as_deref().and_then(guess_mime)
        },
        extension,
        path: Some(path_string),
        size_bytes: if is_dir { 0 } else { metadata.len() },
        is_dir,
        is_readonly,
        is_hidden,
        modified_unix_ms: metadata.modified().ok().and_then(system_time_to_unix_ms),
        accessed_unix_ms: metadata.accessed().ok().and_then(system_time_to_unix_ms),
        created_unix_ms: metadata.created().ok().and_then(system_time_to_unix_ms),
        permissions_octal,
        detected_format: None,
        image_dimensions: None,
    }
}

/// Reads symlink metadata for `path` and builds basic properties.
pub fn properties_for_path(path: &Path) -> Result<FileProperties, std::io::Error> {
    let metadata = std::fs::symlink_metadata(path)?;
    Ok(properties_from_metadata(path, &metadata))
}

/// One copyable property row for the properties UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropertyRow {
    pub key: &'static str,
    pub value: String,
    pub copyable: bool,
}

impl FileProperties {
    /// Merges content-derived values (detected format and image dimensions).
    pub fn with_content_info(
        mut self,
        detected_format: Option<DetectedFormat>,
        image_dimensions: Option<(u32, u32)>,
    ) -> Self {
        self.detected_format = detected_format;
        self.image_dimensions = image_dimensions;
        self
    }

    /// Builds ordered property rows; absent values are omitted (no fake data).
    /// Date rows expose raw Unix milliseconds until a locale formatter is wired.
    pub fn rows(&self) -> Vec<PropertyRow> {
        let mut rows = vec![PropertyRow {
            key: "Name",
            value: self.name.clone(),
            copyable: true,
        }];
        if let Some(ext) = &self.extension {
            rows.push(PropertyRow {
                key: "Extension",
                value: ext.clone(),
                copyable: true,
            });
        }
        if let Some(mime) = self.mime {
            rows.push(PropertyRow {
                key: "MIME",
                value: mime.to_string(),
                copyable: true,
            });
        }
        if let Some(format) = self.detected_format {
            rows.push(PropertyRow {
                key: "Detected format",
                value: format.label().to_string(),
                copyable: true,
            });
        }
        if let Some(path) = &self.path {
            rows.push(PropertyRow {
                key: "Path",
                value: path.clone(),
                copyable: true,
            });
        }
        if !self.is_dir {
            rows.push(PropertyRow {
                key: "Size (exact)",
                value: format_exact_bytes(self.size_bytes),
                copyable: true,
            });
            rows.push(PropertyRow {
                key: "Size (readable)",
                value: format_readable_size(self.size_bytes, SizeFormat::Binary),
                copyable: true,
            });
        }
        if let Some(ms) = self.modified_unix_ms {
            rows.push(PropertyRow {
                key: "Modified (Unix ms)",
                value: ms.to_string(),
                copyable: true,
            });
        }
        if let Some(ms) = self.accessed_unix_ms {
            rows.push(PropertyRow {
                key: "Accessed (Unix ms)",
                value: ms.to_string(),
                copyable: true,
            });
        }
        if let Some(ms) = self.created_unix_ms {
            rows.push(PropertyRow {
                key: "Created (Unix ms)",
                value: ms.to_string(),
                copyable: true,
            });
        }
        rows.push(PropertyRow {
            key: "Read-only",
            value: if self.is_readonly { "yes" } else { "no" }.to_string(),
            copyable: false,
        });
        rows.push(PropertyRow {
            key: "Hidden",
            value: if self.is_hidden { "yes" } else { "no" }.to_string(),
            copyable: false,
        });
        if let Some(perms) = self.permissions_octal {
            rows.push(PropertyRow {
                key: "Permissions",
                value: format!("{perms:04o}"),
                copyable: true,
            });
        }
        if let Some((width, height)) = self.image_dimensions {
            rows.push(PropertyRow {
                key: "Image dimensions",
                value: format!("{width} × {height}"),
                copyable: true,
            });
        }
        rows
    }

    /// Appends hash rows for whichever algorithms were computed.
    pub fn rows_with_hashes(&self, hashes: &FileHashes) -> Vec<PropertyRow> {
        let mut rows = self.rows();
        for algorithm in HashAlgorithm::ALL {
            if let Some(digest) = hashes.get(algorithm) {
                rows.push(PropertyRow {
                    key: match algorithm {
                        HashAlgorithm::Md5 => "MD5",
                        HashAlgorithm::Sha1 => "SHA-1",
                        HashAlgorithm::Sha256 => "SHA-256",
                        HashAlgorithm::Sha512 => "SHA-512",
                    },
                    value: digest.to_string(),
                    copyable: true,
                });
            }
        }
        rows
    }
}

/// Formats bytes as uppercase hex with a `0x` prefix (small helper for debug
/// panes).
pub fn hex_preview(bytes: &[u8], max_bytes: usize) -> String {
    let mut out = String::new();
    let _ = write!(out, "0x");
    for byte in bytes.iter().take(max_bytes) {
        let _ = write!(out, "{byte:02X}");
    }
    if bytes.len() > max_bytes {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_api::FsError;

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

    struct SyntheticReader {
        size: u64,
        pattern: &'static [u8],
    }

    impl ReadAt for SyntheticReader {
        fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, FsError> {
            if offset >= self.size {
                return Ok(0);
            }
            let avail = (self.size - offset).min(buf.len() as u64) as usize;
            for (i, slot) in buf[..avail].iter_mut().enumerate() {
                let idx = (offset as usize + i) % self.pattern.len();
                *slot = self.pattern[idx];
            }
            Ok(avail)
        }
    }

    #[test]
    fn md5_matches_known_vectors() {
        let vectors: &[(&[u8], &str)] = &[
            (b"", "d41d8cd98f00b204e9800998ecf8427e"),
            (b"a", "0cc175b9c0f1b6a831c399e269772661"),
            (b"abc", "900150983cd24fb0d6963f7d28e17f72"),
            (b"message digest", "f96b697d7cb7938d525a2f31aaf161d0"),
            (
                b"abcdefghijklmnopqrstuvwxyz",
                "c3fcd3d76192e4007dfb496cca67e13b",
            ),
            (
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
                "d174ab98d277d9f5a5611c2c9f419d9f",
            ),
            (
                b"12345678901234567890123456789012345678901234567890123456789012345678901234567890",
                "57edf4a22be3c955ac49da2e2107b67a",
            ),
        ];
        for (input, expected) in vectors {
            let mut hasher = Md5::new();
            hasher.update(input);
            let digest = hasher.finalize();
            assert_eq!(hex_encode(&digest), *expected);
        }

        // Streaming updates in odd-sized pieces produce the same digest.
        let mut hasher = Md5::new();
        for chunk in b"abcdefghijklmnopqrstuvwxyz".chunks(3) {
            hasher.update(chunk);
        }
        assert_eq!(
            hex_encode(&hasher.finalize()),
            "c3fcd3d76192e4007dfb496cca67e13b"
        );
    }

    #[test]
    fn all_hashes_in_one_pass_match_known_vectors() {
        let mut reader = BytesReader(b"abc".to_vec());
        let hashes = hash_all(&mut reader, 3, &CancelToken::new()).unwrap();
        assert_eq!(hashes.bytes_hashed, 3);
        assert_eq!(
            hashes.md5.as_deref(),
            Some("900150983cd24fb0d6963f7d28e17f72")
        );
        assert_eq!(
            hashes.sha1.as_deref(),
            Some("a9993e364706816aba3e25717850c26c9cd0d89d")
        );
        assert_eq!(
            hashes.sha256.as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert_eq!(
            hashes.sha512.as_deref(),
            Some(concat!(
                "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a",
                "2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
            ))
        );
        assert_eq!(
            hashes.matches(
                HashAlgorithm::Sha256,
                "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"
            ),
            Some(true)
        );
        assert_eq!(
            hashes.matches(HashAlgorithm::Md5, "0000"),
            Some(false)
        );

        // Empty input still yields the well-known empty digests.
        let mut empty = BytesReader(Vec::new());
        let hashes = hash_all(&mut empty, 0, &CancelToken::new()).unwrap();
        assert_eq!(hashes.bytes_hashed, 0);
        assert_eq!(
            hashes.md5.as_deref(),
            Some("d41d8cd98f00b204e9800998ecf8427e")
        );

        // Single-algorithm selection leaves other fields empty.
        let mut reader = BytesReader(b"abc".to_vec());
        let only = hash_selected(
            &mut reader,
            3,
            &[HashAlgorithm::Sha1],
            &CancelToken::new(),
        )
        .unwrap();
        assert!(only.md5.is_none());
        assert!(only.sha256.is_none());
        assert!(only.sha512.is_none());
        assert_eq!(
            only.sha1.as_deref(),
            Some("a9993e364706816aba3e25717850c26c9cd0d89d")
        );

        let mut reader = BytesReader(b"abc".to_vec());
        let sha256 = hash_reader(
            &mut reader,
            3,
            HashAlgorithm::Sha256,
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(
            sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn hash_streams_large_synthetic_input_and_cancels() {
        let size = 1024 * 1024;
        let mut reader = SyntheticReader {
            size,
            pattern: b"abc",
        };
        let mut progress_calls = 0u32;
        let mut progress = |done: u64, total: u64| {
            assert!(total >= done);
            progress_calls += 1;
        };
        let hashes = hash_selected_with_progress(
            &mut reader,
            size,
            &[HashAlgorithm::Sha256],
            &CancelToken::new(),
            &mut progress,
        )
        .unwrap();
        assert_eq!(hashes.bytes_hashed, size);
        assert!(progress_calls > 0);
        assert!(hashes.sha256.is_some());

        let cancel = CancelToken::new();
        cancel.cancel();
        let err = hash_all(&mut reader, size, &cancel).unwrap_err();
        assert!(matches!(err, PreviewError::Cancelled));
    }

    #[test]
    fn size_formatting_exact_and_readable() {
        assert_eq!(format_exact_bytes(0), "0 bytes");
        assert_eq!(format_exact_bytes(1), "1 byte");
        assert_eq!(format_exact_bytes(1024), "1,024 bytes");
        assert_eq!(format_exact_bytes(1_048_576), "1,048,576 bytes");
        assert_eq!(format_readable_size(999, SizeFormat::Binary), "999 B");
        assert_eq!(format_readable_size(1024, SizeFormat::Binary), "1.0 KiB");
        assert_eq!(format_readable_size(1536, SizeFormat::Binary), "1.5 KiB");
        assert_eq!(format_readable_size(1024, SizeFormat::Decimal), "1.0 KB");
        assert_eq!(format_readable_size(1_500, SizeFormat::Decimal), "1.5 KB");
        assert_eq!(
            format_size_with_exact(512, SizeFormat::Binary),
            "512 bytes"
        );
        assert_eq!(
            format_size_with_exact(1_048_576, SizeFormat::Binary),
            "1,048,576 bytes (1.0 MiB)"
        );
    }

    #[test]
    fn detects_formats_and_mime_types() {
        assert_eq!(
            detect_format_from_magic(b"\xFF\xD8\xFF\xE0rest"),
            Some(DetectedFormat::Jpeg)
        );
        assert_eq!(
            detect_format_from_magic(b"%PDF-1.7"),
            Some(DetectedFormat::Pdf)
        );
        assert_eq!(
            detect_format_from_magic(b"PK\x03\x04data"),
            Some(DetectedFormat::Zip)
        );
        assert_eq!(
            detect_format_from_magic(b"\x1F\x8B\x08"),
            Some(DetectedFormat::Gzip)
        );
        assert_eq!(
            detect_format_from_magic(b"\0\0\0\x18ftypmp42"),
            Some(DetectedFormat::Mp4)
        );
        assert_eq!(detect_format_from_magic(b"plain text"), None);
        assert!(DetectedFormat::Png.is_image());
        assert!(!DetectedFormat::Pdf.is_image());

        assert_eq!(guess_mime("JPG"), Some("image/jpeg"));
        assert_eq!(guess_mime("rs"), None);
        assert_eq!(guess_mime("md"), Some("text/markdown"));
        assert_eq!(guess_mime("mp4"), Some("video/mp4"));
    }

    fn png_bytes(width: u32, height: u32) -> Vec<u8> {
        let img = image::RgbaImage::new(width, height);
        let mut buf = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut buf);
        img.write_with_encoder(encoder).unwrap();
        buf
    }

    #[test]
    fn parses_image_dimensions_from_common_headers() {
        let png = png_bytes(7, 3);
        assert_eq!(image_dimensions_from_bytes(&png), Some((7, 3)));

        let img = image::RgbImage::from_pixel(5, 2, image::Rgb([10, 20, 30]));
        let mut jpeg = Vec::new();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90);
        img.write_with_encoder(encoder).unwrap();
        assert_eq!(image_dimensions_from_bytes(&jpeg), Some((5, 2)));

        let mut bmp = Vec::new();
        img.write_with_encoder(image::codecs::bmp::BmpEncoder::new(&mut bmp))
            .unwrap();
        assert_eq!(image_dimensions_from_bytes(&bmp), Some((5, 2)));

        // GIF header (GIF89a, width 3, height 2, little-endian).
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&3u16.to_le_bytes());
        gif.extend_from_slice(&2u16.to_le_bytes());
        gif.extend_from_slice(&[0u8; 8]);
        assert_eq!(image_dimensions_from_bytes(&gif), Some((3, 2)));

        // WebP lossy (VP8) header with 320x240 dimensions.
        let mut vp8 = b"RIFF".to_vec();
        vp8.extend_from_slice(&0u32.to_le_bytes());
        vp8.extend_from_slice(b"WEBP");
        vp8.extend_from_slice(b"VP8 ");
        vp8.extend_from_slice(&10u32.to_le_bytes());
        vp8.extend_from_slice(&[0, 0, 0, 0x9d, 0x01, 0x2a]);
        vp8.extend_from_slice(&320u16.to_le_bytes());
        vp8.extend_from_slice(&240u16.to_le_bytes());
        assert_eq!(image_dimensions_from_bytes(&vp8), Some((320, 240)));

        // WebP lossless (VP8L) header: width 100, height 50.
        let bits = 99u32 | (49u32 << 14);
        let mut vp8l = b"RIFF".to_vec();
        vp8l.extend_from_slice(&0u32.to_le_bytes());
        vp8l.extend_from_slice(b"WEBP");
        vp8l.extend_from_slice(b"VP8L");
        vp8l.extend_from_slice(&5u32.to_le_bytes());
        vp8l.push(0x2f);
        vp8l.extend_from_slice(&bits.to_le_bytes());
        assert_eq!(image_dimensions_from_bytes(&vp8l), Some((100, 50)));

        // WebP extended (VP8X): width 400, height 300.
        let mut vp8x = b"RIFF".to_vec();
        vp8x.extend_from_slice(&0u32.to_le_bytes());
        vp8x.extend_from_slice(b"WEBP");
        vp8x.extend_from_slice(b"VP8X");
        vp8x.extend_from_slice(&10u32.to_le_bytes());
        vp8x.extend_from_slice(&[0u8; 4]);
        vp8x.extend_from_slice(&[399u8 & 0xff, (399 >> 8) as u8, (399 >> 16) as u8]);
        vp8x.extend_from_slice(&[299u8 & 0xff, (299 >> 8) as u8, (299 >> 16) as u8]);
        assert_eq!(image_dimensions_from_bytes(&vp8x), Some((400, 300)));

        assert_eq!(image_dimensions_from_bytes(b"not an image"), None);
        assert_eq!(image_dimensions_from_bytes(&png[..12]), None);
    }

    #[test]
    fn image_dimensions_from_reader_stops_at_bound_and_cancels() {
        let png = png_bytes(12, 9);
        let size = png.len() as u64;
        let mut reader = BytesReader(png);
        let dims = image_dimensions_from_reader(&mut reader, 64 * 1024, &CancelToken::new())
            .unwrap();
        assert_eq!(dims, Some((12, 9)));

        let cancel = CancelToken::new();
        cancel.cancel();
        let err = image_dimensions_from_reader(&mut reader, 4096, &cancel).unwrap_err();
        assert!(matches!(err, PreviewError::Cancelled));
    }

    #[test]
    fn properties_rows_include_real_values_only() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("photo.PNG");
        std::fs::write(&file, b"fake-png-content").unwrap();
        let mut props = properties_for_path(&file).unwrap();
        assert_eq!(props.name, "photo.PNG");
        assert_eq!(props.extension.as_deref(), Some("png"));
        assert_eq!(props.mime, Some("image/png"));
        assert_eq!(props.size_bytes, 16);
        assert!(!props.is_hidden);
        assert!(props.modified_unix_ms.is_some());

        props = props.with_content_info(Some(DetectedFormat::Png), Some((12, 9)));
        let rows = props.rows();
        let keys: Vec<&str> = rows.iter().map(|r| r.key).collect();
        assert!(keys.contains(&"Size (exact)"));
        assert!(keys.contains(&"Size (readable)"));
        assert!(keys.contains(&"Image dimensions"));
        assert!(rows
            .iter()
            .any(|r| r.key == "Image dimensions" && r.value == "12 × 9"));
        assert!(rows.iter().any(|r| r.key == "Size (exact)" && r.value == "16 bytes"));

        let hashes = FileHashes {
            bytes_hashed: 16,
            sha256: Some("abc".into()),
            ..Default::default()
        };
        let with_hashes = props.rows_with_hashes(&hashes);
        assert!(with_hashes
            .iter()
            .any(|r| r.key == "SHA-256" && r.value == "abc"));
        assert!(!with_hashes.iter().any(|r| r.key == "MD5"));

        let hidden = dir.path().join(".secret");
        std::fs::write(&hidden, b"").unwrap();
        let hidden_props = properties_for_path(&hidden).unwrap();
        assert!(hidden_props.is_hidden);
        assert_eq!(hidden_props.mime, None);
    }

    #[test]
    fn compare_hashes_and_hex_preview() {
        assert!(compare_hashes(" ABC ", "abc"));
        assert!(!compare_hashes("", ""));
        assert_eq!(hex_preview(&[0x0a, 0xff, 0x10], 2), "0x0AFF…");
        assert_eq!(hex_preview(&[0x0a], 2), "0x0A");
    }
}
