//! Bounded windowed hex + ASCII dump for read-only binary inspection (P7 §Hex).
//!
//! The loader streams only a bounded window from a [`ReadAt`] source, so even a
//! multi-gigabyte file never allocates more than the configured window cap.
//! Row offsets are aligned to the row width; byte search, jump helpers and
//! selection ranges are pure functions over the window or stream the file in
//! bounded chunks.

use std::fmt::Write as _;
use std::ops::Range;

use rfa_api::{CancelToken, ReadAt};

use crate::PreviewError;

/// Default bytes loaded per hex window (4 KiB).
pub const DEFAULT_HEX_WINDOW_BYTES: usize = 4 * 1024;
/// Hard ceiling for a single hex window (64 KiB).
pub const MAX_HEX_WINDOW_BYTES: usize = 64 * 1024;
/// Default bytes shown per row.
pub const DEFAULT_HEX_BYTES_PER_ROW: usize = 16;
/// Hard ceiling for bytes per row (useful for narrow phone layouts).
pub const MAX_HEX_BYTES_PER_ROW: usize = 64;
/// Hard ceiling for a single streaming byte-search scan (16 MiB).
pub const MAX_HEX_SEARCH_SCAN_BYTES: usize = 16 * 1024 * 1024;

/// Options controlling how a hex window is split into rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HexDumpOptions {
    /// Bytes displayed per row (clamped to `1..=MAX_HEX_BYTES_PER_ROW`).
    pub bytes_per_row: usize,
}

impl Default for HexDumpOptions {
    fn default() -> Self {
        Self {
            bytes_per_row: DEFAULT_HEX_BYTES_PER_ROW,
        }
    }
}

impl HexDumpOptions {
    pub fn new(bytes_per_row: usize) -> Self {
        Self { bytes_per_row }.sanitized()
    }

    /// Returns options with the row width clamped to the supported range.
    pub fn sanitized(self) -> Self {
        Self {
            bytes_per_row: self.bytes_per_row.clamp(1, MAX_HEX_BYTES_PER_ROW),
        }
    }
}

/// A single hex dump row. `offset` is the absolute file offset of `bytes[0]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HexRow {
    pub offset: u64,
    pub bytes: Vec<u8>,
}

impl HexRow {
    /// Hex column with two lowercase digits per byte, grouped in pairs of
    /// bytes (spaces between every byte) and padded to `bytes_per_row`.
    pub fn hex_text(&self, bytes_per_row: usize) -> String {
        let width = bytes_per_row.clamp(1, MAX_HEX_BYTES_PER_ROW);
        let mut out = String::with_capacity(width * 3);
        for i in 0..width {
            if i > 0 {
                out.push(' ');
            }
            if let Some(&byte) = self.bytes.get(i) {
                let _ = write!(out, "{byte:02x}");
            } else {
                out.push_str("  ");
            }
        }
        out
    }

    /// ASCII column: printable ASCII (`0x20..=0x7e`) as-is, everything else `.`.
    pub fn ascii_text(&self) -> String {
        let mut out = String::with_capacity(self.bytes.len());
        for &byte in &self.bytes {
            if (0x20..=0x7e).contains(&byte) {
                out.push(byte as char);
            } else {
                out.push('.');
            }
        }
        out
    }
}

/// Bounded hex window returned by [`load_hex_window`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HexWindow {
    /// Total file size reported by the caller.
    pub total_size: u64,
    /// Absolute file offset of the first byte in the window (row aligned).
    pub window_offset: u64,
    /// Row width used to build the rows.
    pub bytes_per_row: usize,
    /// Rows in the window.
    pub rows: Vec<HexRow>,
    /// True when the window ends before `total_size`.
    pub truncated: bool,
}

impl HexWindow {
    /// Number of bytes contained in the window.
    pub fn window_bytes(&self) -> usize {
        self.rows.iter().map(|r| r.bytes.len()).sum()
    }

    /// Absolute offset immediately after the last byte in the window.
    pub fn end_offset(&self) -> u64 {
        self.window_offset.saturating_add(self.window_bytes() as u64)
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Formats one row as `OFFSET  HEX...  |ASCII|`, or `None` if out of range.
    pub fn format_row(&self, row_index: usize) -> Option<String> {
        let row = self.rows.get(row_index)?;
        let hex_width = self.bytes_per_row.clamp(1, MAX_HEX_BYTES_PER_ROW) * 3 - 1;
        let hex = row.hex_text(self.bytes_per_row);
        let ascii = row.ascii_text();
        Some(format!(
            "{:08x}  {hex:<hex_width$}  |{ascii}|",
            row.offset
        ))
    }

    /// Formats the whole window as newline-separated text.
    pub fn format_text(&self) -> String {
        let mut out = String::new();
        for (idx, row) in self.rows.iter().enumerate() {
            if idx > 0 {
                out.push('\n');
            }
            let hex_width = self.bytes_per_row.clamp(1, MAX_HEX_BYTES_PER_ROW) * 3 - 1;
            let hex = row.hex_text(self.bytes_per_row);
            let ascii = row.ascii_text();
            let _ = write!(
                out,
                "{:08x}  {hex:<hex_width$}  |{ascii}|",
                row.offset
            );
        }
        out
    }

    /// Returns the index of the row containing `offset`, if it is displayed.
    pub fn row_for_offset(&self, offset: u64) -> Option<usize> {
        if offset < self.window_offset || offset >= self.end_offset() {
            return None;
        }
        let row_width = self.bytes_per_row.clamp(1, MAX_HEX_BYTES_PER_ROW) as u64;
        let rel = offset - self.window_offset;
        let idx = usize::try_from(rel / row_width).ok()?;
        if idx < self.rows.len() {
            Some(idx)
        } else {
            None
        }
    }

    /// Extracts the bytes inside this window that fall within `selection`.
    pub fn selected_bytes(&self, selection: HexSelection) -> Vec<u8> {
        let mut out = Vec::new();
        for row in &self.rows {
            let row_end = row.offset.saturating_add(row.bytes.len() as u64);
            if row_end <= selection.start || row.offset >= selection.end {
                continue;
            }
            let from = selection.start.saturating_sub(row.offset) as usize;
            let to = selection
                .end
                .min(row_end)
                .saturating_sub(row.offset) as usize;
            if from < to && to <= row.bytes.len() {
                out.extend_from_slice(&row.bytes[from..to]);
            }
        }
        out
    }

    /// Formats the selected bytes shown in this window as space-separated hex.
    pub fn copy_selection(&self, selection: HexSelection) -> String {
        format_hex_bytes(&self.selected_bytes(selection))
    }
}

/// Half-open byte range selected in the hex view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct HexSelection {
    pub start: u64,
    pub end: u64,
}

impl HexSelection {
    /// Builds a normalized selection from an anchor and focus offset.
    pub fn new(anchor: u64, focus: u64) -> Self {
        if anchor <= focus {
            Self {
                start: anchor,
                end: focus,
            }
        } else {
            Self {
                start: focus,
                end: anchor,
            }
        }
    }

    /// Builds a selection of `len` bytes starting at `start`, saturating.
    pub fn from_len(start: u64, len: u64) -> Self {
        Self {
            start,
            end: start.saturating_add(len),
        }
    }

    pub fn len(self) -> u64 {
        self.end.saturating_sub(self.start)
    }

    pub fn is_empty(self) -> bool {
        self.start >= self.end
    }

    /// Half-open containment test (`start <= offset < end`).
    pub fn contains(self, offset: u64) -> bool {
        offset >= self.start && offset < self.end
    }

    /// Clips the selection to `[0, total_size)`.
    pub fn clamp_to(self, total_size: u64) -> Self {
        let start = self.start.min(total_size);
        let end = self.end.min(total_size).max(start);
        Self { start, end }
    }
}

/// Clamps `offset` into `[0, total_size]`.
pub fn clamp_offset(offset: u64, total_size: u64) -> u64 {
    offset.min(total_size)
}

/// Rounds `offset` down to the start of its row.
pub fn aligned_offset(offset: u64, bytes_per_row: usize) -> u64 {
    let width = bytes_per_row.clamp(1, MAX_HEX_BYTES_PER_ROW) as u64;
    offset - (offset % width)
}

/// Absolute offset of a zero-based row and column.
pub fn offset_of(row_index: u64, column: u64, bytes_per_row: usize) -> u64 {
    let width = bytes_per_row.clamp(1, MAX_HEX_BYTES_PER_ROW) as u64;
    row_index
        .saturating_mul(width)
        .saturating_add(column.min(width.saturating_sub(1)))
}

/// Computes the previous/next page (window) offset for page-up/page-down jumps.
pub fn next_window_offset(
    current_offset: u64,
    cap_bytes: usize,
    total_size: u64,
    forward: bool,
) -> u64 {
    let cap = cap_bytes.clamp(1, MAX_HEX_WINDOW_BYTES) as u64;
    if forward {
        let next = current_offset.saturating_add(cap);
        if next >= total_size {
            // Keep the last page aligned so the view does not scroll past EOF.
            total_size.saturating_sub(cap)
        } else {
            next
        }
    } else {
        current_offset.saturating_sub(cap)
    }
}

/// Formats bytes as lowercase, space-separated hex pairs.
pub fn format_hex_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 3);
    for (i, byte) in bytes.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Streams a bounded, row-aligned hex window starting at `offset`.
///
/// At most `cap_bytes.clamp(1, MAX_HEX_WINDOW_BYTES)` bytes are read from the
/// reader. `offset` is clamped to `total_size` and aligned down to a row
/// boundary. Cancellation is checked before every read.
pub fn load_hex_window(
    reader: &mut dyn ReadAt,
    total_size: u64,
    offset: u64,
    cap_bytes: usize,
    bytes_per_row: usize,
    cancel: &CancelToken,
) -> Result<HexWindow, PreviewError> {
    if cancel.is_cancelled() {
        return Err(PreviewError::Cancelled);
    }

    let row_width = bytes_per_row.clamp(1, MAX_HEX_BYTES_PER_ROW);
    let limit = cap_bytes.clamp(1, MAX_HEX_WINDOW_BYTES);

    let start = aligned_offset(clamp_offset(offset, total_size), row_width);

    let mut buf = Vec::with_capacity(limit.min(64 * 1024));
    let mut chunk = [0u8; 16 * 1024];
    let mut pos = start;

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
    }

    let mut rows = Vec::with_capacity(buf.len().div_ceil(row_width));
    for (idx, part) in buf.chunks(row_width).enumerate() {
        let row_offset = start.saturating_add((idx * row_width) as u64);
        rows.push(HexRow {
            offset: row_offset,
            bytes: part.to_vec(),
        });
    }

    let end = start.saturating_add(buf.len() as u64);
    Ok(HexWindow {
        total_size,
        window_offset: start,
        bytes_per_row: row_width,
        rows,
        truncated: end < total_size,
    })
}

/// Result of a streaming byte search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HexSearchResult {
    /// Absolute file offset of the first matching byte.
    pub offset: u64,
    /// Length of the matched needle in bytes.
    pub length: usize,
    /// True when the match was found by wrapping around to the file start.
    pub wrapped: bool,
}

/// Streams the file in bounded chunks looking for `needle` starting at
/// `start_offset`, scanning at most `max_scan_bytes` (capped at
/// [`MAX_HEX_SEARCH_SCAN_BYTES`]).
///
/// Returns `Ok(None)` when the needle is empty or not found. Overlapping
/// matches across chunk boundaries are detected with a `needle.len() - 1`
/// carry buffer. The scan is cancellable between reads.
pub fn find_bytes(
    reader: &mut dyn ReadAt,
    total_size: u64,
    needle: &[u8],
    start_offset: u64,
    max_scan_bytes: usize,
    cancel: &CancelToken,
) -> Result<Option<u64>, PreviewError> {
    if needle.is_empty() || start_offset >= total_size || max_scan_bytes == 0 {
        return Ok(None);
    }
    if cancel.is_cancelled() {
        return Err(PreviewError::Cancelled);
    }

    let scan_limit = max_scan_bytes.min(MAX_HEX_SEARCH_SCAN_BYTES) as u64;
    let scan_end = start_offset
        .saturating_add(scan_limit)
        .min(total_size);

    let overlap = needle.len().saturating_sub(1);
    let mut carry: Vec<u8> = Vec::with_capacity(overlap);
    let mut chunk = [0u8; 32 * 1024];
    let mut pos = start_offset;

    'scan: while pos < scan_end {
        if cancel.is_cancelled() {
            return Err(PreviewError::Cancelled);
        }
        let want = chunk
            .len()
            .min(usize::try_from(scan_end - pos).unwrap_or(usize::MAX));
        let n = reader.read_at(pos, &mut chunk[..want])?;
        if n == 0 {
            break;
        }

        let mut window = Vec::with_capacity(carry.len() + n);
        window.extend_from_slice(&carry);
        window.extend_from_slice(&chunk[..n]);

        if let Some(idx) = find_subslice(&window, needle) {
            let match_offset = pos
                .saturating_sub(carry.len() as u64)
                .saturating_add(idx as u64);
            if match_offset >= start_offset {
                return Ok(Some(match_offset));
            }
        }

        if overlap > 0 {
            let keep = overlap.min(window.len());
            carry.clear();
            carry.extend_from_slice(&window[window.len() - keep..]);
        }
        pos = pos.saturating_add(n as u64);
        if pos >= scan_end {
            break 'scan;
        }
    }

    Ok(None)
}

/// Like [`find_bytes`], but wraps around to offset 0 when no match is found in
/// `[start_offset, total_size)`. The wrapped scan starts at 0 and is bounded by
/// `max_scan_bytes` as well; matches that start at or after `start_offset` are
/// ignored to avoid returning the same region twice.
pub fn find_bytes_wrapped(
    reader: &mut dyn ReadAt,
    total_size: u64,
    needle: &[u8],
    start_offset: u64,
    max_scan_bytes: usize,
    cancel: &CancelToken,
) -> Result<Option<HexSearchResult>, PreviewError> {
    if needle.is_empty() || total_size == 0 {
        return Ok(None);
    }
    let start = clamp_offset(start_offset, total_size);
    let length = needle.len();

    if let Some(offset) = find_bytes(reader, total_size, needle, start, max_scan_bytes, cancel)? {
        return Ok(Some(HexSearchResult {
            offset,
            length,
            wrapped: false,
        }));
    }

    if start == 0 || total_size <= length as u64 {
        return Ok(None);
    }

    let wrap_scan = max_scan_bytes
        .min(MAX_HEX_SEARCH_SCAN_BYTES)
        .min(usize::try_from(start).unwrap_or(usize::MAX));
    let Some(offset) = find_bytes(reader, total_size, needle, 0, wrap_scan, cancel)? else {
        return Ok(None);
    };
    if offset < start {
        Ok(Some(HexSearchResult {
            offset,
            length,
            wrapped: true,
        }))
    } else {
        Ok(None)
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Copies `range` bytes from the reader into memory with a hard byte cap.
pub fn read_hex_range(
    reader: &mut dyn ReadAt,
    range: Range<u64>,
    max_bytes: usize,
    cancel: &CancelToken,
) -> Result<Vec<u8>, PreviewError> {
    let limit = max_bytes.min(MAX_HEX_WINDOW_BYTES);
    let len = range.end.saturating_sub(range.start);
    if len > limit as u64 {
        return Err(PreviewError::LimitExceeded {
            limit_bytes: limit,
        });
    }
    if cancel.is_cancelled() {
        return Err(PreviewError::Cancelled);
    }

    let mut out = Vec::with_capacity(usize::try_from(len).unwrap_or(0).min(limit));
    let mut chunk = [0u8; 16 * 1024];
    let mut pos = range.start;
    while pos < range.end {
        if cancel.is_cancelled() {
            return Err(PreviewError::Cancelled);
        }
        let want = chunk
            .len()
            .min(usize::try_from(range.end - pos).unwrap_or(usize::MAX));
        let n = reader.read_at(pos, &mut chunk[..want])?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&chunk[..n]);
        pos = pos.saturating_add(n as u64);
    }
    Ok(out)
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
                let idx = ((offset as usize + i) % self.pattern.len()) as usize;
                *slot = self.pattern[idx];
            }
            Ok(avail)
        }
    }

    #[test]
    fn formats_rows_with_ascii_and_offsets() {
        let data = b"Hello, world!\n\x00\xffABC".to_vec();
        let mut reader = BytesReader(data);
        let window = load_hex_window(
            &mut reader,
            20,
            0,
            16,
            DEFAULT_HEX_BYTES_PER_ROW,
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(window.rows.len(), 2);
        assert_eq!(window.rows[0].offset, 0);
        assert_eq!(window.rows[0].hex_text(16), "48 65 6c 6c 6f 2c 20 77 6f 72 6c 64 21 0a 00 ff");
        assert_eq!(window.rows[0].ascii_text(), "Hello, world!...");
        assert_eq!(window.rows[1].offset, 16);
        assert_eq!(window.rows[1].bytes, b"ABC");
        assert_eq!(window.rows[1].ascii_text(), "ABC");
        assert_eq!(window.rows[1].hex_text(16), "41 42 43 00 00 00 00 00 00 00 00 00 00 00 00 00");
        assert!(window.truncated);
        assert_eq!(window.window_bytes(), 19);
        assert!(window.format_row(0).unwrap().starts_with("00000000  "));
        assert!(window.format_row(0).unwrap().ends_with("|Hello, world!...|"));
        assert!(window.format_row(2).is_none());
        assert_eq!(window.row_for_offset(17), Some(1));
        assert_eq!(window.row_for_offset(19), None);
    }

    #[test]
    fn aligns_window_offset_and_respects_cap() {
        let mut reader = SyntheticReader {
            size: 10_000,
            pattern: b"0123456789abcdef",
        };
        let window = load_hex_window(
            &mut reader,
            10_000,
            21,
            64,
            16,
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(window.window_offset, 16);
        assert_eq!(window.rows.len(), 4);
        assert_eq!(window.rows[0].offset, 16);
        assert_eq!(window.rows[0].bytes.len(), 16);
        assert_eq!(window.window_bytes(), 64);
        assert!(window.truncated);
        assert_eq!(window.end_offset(), 80);
    }

    #[test]
    fn window_offset_past_eof_is_empty() {
        let mut reader = BytesReader(b"short".to_vec());
        let window = load_hex_window(
            &mut reader,
            5,
            5,
            16,
            16,
            &CancelToken::new(),
        )
        .unwrap();
        assert!(window.rows.is_empty());
        assert_eq!(window.window_offset, 0);
        assert!(!window.truncated);
    }

    #[test]
    fn clamps_window_and_row_limits() {
        let mut reader = SyntheticReader {
            size: MAX_HEX_WINDOW_BYTES as u64 * 2,
            pattern: b"x",
        };
        let options = HexDumpOptions::new(1000);
        assert_eq!(options.bytes_per_row, MAX_HEX_BYTES_PER_ROW);

        let window = load_hex_window(
            &mut reader,
            MAX_HEX_WINDOW_BYTES as u64 * 2,
            0,
            usize::MAX,
            options.bytes_per_row,
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(window.window_bytes(), MAX_HEX_WINDOW_BYTES);
        assert_eq!(window.bytes_per_row, MAX_HEX_BYTES_PER_ROW);
        assert!(window.truncated);
    }

    #[test]
    fn respects_cancel_token() {
        let mut reader = SyntheticReader {
            size: 1024,
            pattern: b"a",
        };
        let cancel = CancelToken::new();
        cancel.cancel();
        let err = load_hex_window(&mut reader, 1024, 0, 64, 16, &cancel).unwrap_err();
        assert!(matches!(err, PreviewError::Cancelled));

        let err = find_bytes(&mut reader, 1024, b"a", 0, 1024, &cancel).unwrap_err();
        assert!(matches!(err, PreviewError::Cancelled));
    }

    #[test]
    fn finds_needle_across_chunk_boundary() {
        let mut data = vec![b'.'; 40_000];
        // Crosses the 32 KiB read chunk boundary.
        data[32_760..32_766].copy_from_slice(b"NEEDLE");
        let size = data.len() as u64;
        let mut reader = BytesReader(data);
        let found = find_bytes(
            &mut reader,
            size,
            b"NEEDLE",
            0,
            10_000_000,
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(found, Some(32_760));

        // Starting after the match (and an overlapping pattern) yields None.
        let found = find_bytes(
            &mut reader,
            size,
            b"NEEDLE",
            32_761,
            10_000_000,
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(found, None);
    }

    #[test]
    fn find_respects_start_and_scan_limit() {
        let mut reader = BytesReader(b"abcabcabc".to_vec());
        let cancel = CancelToken::new();
        assert_eq!(
            find_bytes(&mut reader, 9, b"abc", 0, 9, &cancel).unwrap(),
            Some(0)
        );
        assert_eq!(
            find_bytes(&mut reader, 9, b"abc", 1, 9, &cancel).unwrap(),
            Some(3)
        );
        assert_eq!(
            find_bytes(&mut reader, 9, b"abc", 4, 2, &cancel).unwrap(),
            None
        );
        assert_eq!(
            find_bytes(&mut reader, 9, b"zzz", 0, 9, &cancel).unwrap(),
            None
        );
        assert_eq!(
            find_bytes(&mut reader, 9, b"", 0, 9, &cancel).unwrap(),
            None
        );
    }

    #[test]
    fn wrapped_search_wraps_to_file_start() {
        let mut reader = BytesReader(b"abc---abc".to_vec());
        let cancel = CancelToken::new();
        let hit = find_bytes_wrapped(&mut reader, 9, b"abc", 4, 100, &cancel)
            .unwrap()
            .unwrap();
        assert_eq!(hit.offset, 0);
        assert!(hit.wrapped);
        assert_eq!(hit.length, 3);

        let hit = find_bytes_wrapped(&mut reader, 9, b"abc", 1, 100, &cancel)
            .unwrap()
            .unwrap();
        assert_eq!(hit.offset, 6);
        assert!(!hit.wrapped);
        // Nothing before start_offset -> None when wrapped scan only sees the
        // same later match.
        let none = find_bytes_wrapped(&mut reader, 9, b"zz", 4, 100, &cancel).unwrap();
        assert!(none.is_none());
    }

    #[test]
    fn selection_and_jump_helpers() {
        let sel = HexSelection::new(20, 4);
        assert_eq!(sel.start, 4);
        assert_eq!(sel.end, 20);
        assert_eq!(sel.len(), 16);
        assert!(!sel.is_empty());
        assert!(sel.contains(4));
        assert!(sel.contains(19));
        assert!(!sel.contains(20));

        let clamped = HexSelection::new(10, 999).clamp_to(100);
        assert_eq!((clamped.start, clamped.end), (10, 100));

        assert_eq!(aligned_offset(21, 16), 16);
        assert_eq!(clamp_offset(500, 100), 100);
        assert_eq!(offset_of(3, 2, 16), 50);
        assert_eq!(
            next_window_offset(0, 64, 1000, true),
            64
        );
        assert_eq!(
            next_window_offset(1000, 64, 1000, true),
            936
        );
        assert_eq!(next_window_offset(64, 64, 1000, false), 0);

        let mut reader = BytesReader(b"0123456789abcdefghij".to_vec());
        let window = load_hex_window(&mut reader, 20, 0, 16, 16, &CancelToken::new())
            .unwrap();
        let selected = window.selected_bytes(HexSelection::new(2, 8));
        assert_eq!(selected, b"234567");
        assert_eq!(window.copy_selection(HexSelection::new(2, 5)), "32 33 34");
    }

    #[test]
    fn read_hex_range_enforces_limit() {
        let mut reader = BytesReader(b"abcdef".to_vec());
        let cancel = CancelToken::new();
        assert_eq!(read_hex_range(&mut reader, 1..4, 8, &cancel).unwrap(), b"bcd");
        let err = read_hex_range(&mut reader, 0..6, 4, &cancel).unwrap_err();
        assert!(matches!(err, PreviewError::LimitExceeded { limit_bytes: 4 }));
    }
}
