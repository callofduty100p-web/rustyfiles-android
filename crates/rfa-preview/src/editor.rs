//! Text editing model for the source editor (P7 §Editor) with no UI code.
//!
//! Provides:
//! - A text buffer with a byte-offset line index and line/column lookup.
//! - Literal and regular-expression find / replace-all with whole-word and
//!   case options.
//! - A bounded undo/redo history storing only changed ranges (not whole
//!   documents).
//! - Encoding helpers (UTF-8, UTF-8 BOM, UTF-16 LE/BE, Windows-1252) and
//!   LF/CRLF conversion.
//! - Crash-recovery / autosave snapshots with a versioned, checksummed binary
//!   format and an on-disk [`SnapshotStore`].
//! - Atomic Save As: encode to a temporary file in the destination directory,
//!   fsync, then rename/link so a failed save never truncates the original and
//!   an existing file is never silently overwritten.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use encoding_rs::{UTF_16BE, UTF_16LE, WINDOWS_1252};
use regex::{Regex, RegexBuilder};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::encoding::DetectedEncoding;

/// Default hard cap for editable document size (16 MiB). The UI should use a
/// device-measured limit for edit mode; this is the engine backstop.
pub const MAX_EDITOR_BYTES: usize = 16 * 1024 * 1024;
/// Default cap for undo history memory (4 MiB).
pub const DEFAULT_MAX_UNDO_BYTES: usize = 4 * 1024 * 1024;
/// Maximum number of undo entries retained.
pub const MAX_UNDO_ENTRIES: usize = 256;
/// Default maximum number of find results returned.
pub const DEFAULT_MAX_FIND_RESULTS: usize = 10_000;
/// Default maximum number of replacements applied by replace-all.
pub const DEFAULT_MAX_REPLACEMENTS: usize = 10_000;
/// Magic bytes at the start of a snapshot file.
pub const SNAPSHOT_MAGIC: &[u8; 8] = b"RFAESNP1";
/// Current snapshot format version.
pub const SNAPSHOT_VERSION: u16 = 1;
/// Maximum snapshot content size (32 MiB).
pub const MAX_SNAPSHOT_BYTES: usize = 32 * 1024 * 1024;
/// Maximum original-path length stored in a snapshot (64 KiB).
pub const MAX_SNAPSHOT_PATH_BYTES: usize = 64 * 1024;

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

/// Errors from the editing model, save helpers and snapshot store.
#[derive(Debug, Error)]
pub enum EditorError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid offset {offset} (buffer length {len})")]
    InvalidOffset { offset: usize, len: usize },
    #[error("offset {0} is not on a UTF-8 character boundary")]
    NotCharBoundary(usize),
    #[error("document is read-only")]
    ReadOnly,
    #[error("document exceeds editor byte limit ({limit} bytes)")]
    TooLarge { limit: usize },
    #[error("file already exists: {0}")]
    AlreadyExists(PathBuf),
    #[error("invalid regular expression: {0}")]
    InvalidRegex(String),
    #[error("empty search pattern")]
    EmptyPattern,
    #[error("invalid line or column")]
    InvalidPosition,
    #[error("text contains characters that cannot be represented in {encoding}")]
    UnmappableCharacters { encoding: &'static str },
    #[error("invalid snapshot: {0}")]
    InvalidSnapshot(String),
    #[error("snapshot exceeds limit ({limit} bytes)")]
    SnapshotTooLarge { limit: usize },
}

/// Character encoding supported for opening and saving text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextEncoding {
    #[default]
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Windows1252,
}

impl TextEncoding {
    pub fn from_detected(encoding: DetectedEncoding) -> Self {
        match encoding {
            DetectedEncoding::Utf8 => Self::Utf8,
            DetectedEncoding::Utf8Bom => Self::Utf8Bom,
            DetectedEncoding::Utf16Le => Self::Utf16Le,
            DetectedEncoding::Utf16Be => Self::Utf16Be,
            DetectedEncoding::Windows1252 => Self::Windows1252,
        }
    }

    /// Detects the encoding of raw bytes (BOM, UTF-8 validity, Windows-1252).
    pub fn detect(bytes: &[u8]) -> Self {
        Self::from_detected(crate::encoding::detect_encoding(bytes))
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 (BOM)",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
            Self::Windows1252 => "Windows-1252",
        }
    }

    /// Decodes bytes with this encoding. The boolean reports replacement
    /// characters introduced for invalid or unmappable input.
    pub fn decode(self, bytes: &[u8]) -> (String, bool) {
        match self {
            Self::Utf8 => match std::str::from_utf8(bytes) {
                Ok(text) => (text.to_string(), false),
                Err(_) => (String::from_utf8_lossy(bytes).into_owned(), true),
            },
            Self::Utf8Bom => {
                let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
                match std::str::from_utf8(body) {
                    Ok(text) => (text.to_string(), false),
                    Err(_) => (String::from_utf8_lossy(body).into_owned(), true),
                }
            }
            Self::Utf16Le => {
                let body = bytes.strip_prefix(&[0xFF, 0xFE]).unwrap_or(bytes);
                let (text, _, had_errors) = UTF_16LE.decode(body);
                (text.into_owned(), had_errors)
            }
            Self::Utf16Be => {
                let body = bytes.strip_prefix(&[0xFE, 0xFF]).unwrap_or(bytes);
                let (text, _, had_errors) = UTF_16BE.decode(body);
                (text.into_owned(), had_errors)
            }
            Self::Windows1252 => {
                let (text, _, had_errors) = WINDOWS_1252.decode(bytes);
                (text.into_owned(), had_errors)
            }
        }
    }

    /// Encodes text with this encoding. The boolean reports characters that
    /// could not be represented and were replaced.
    pub fn encode(self, text: &str) -> (Vec<u8>, bool) {
        match self {
            Self::Utf8 => (text.as_bytes().to_vec(), false),
            Self::Utf8Bom => {
                let mut out = Vec::with_capacity(text.len() + 3);
                out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
                out.extend_from_slice(text.as_bytes());
                (out, false)
            }
            Self::Utf16Le => {
                let (encoded, _, had_errors) = UTF_16LE.encode(text);
                let mut out = Vec::with_capacity(encoded.len() + 2);
                out.extend_from_slice(&[0xFF, 0xFE]);
                out.extend_from_slice(&encoded);
                (out, had_errors)
            }
            Self::Utf16Be => {
                let (encoded, _, had_errors) = UTF_16BE.encode(text);
                let mut out = Vec::with_capacity(encoded.len() + 2);
                out.extend_from_slice(&[0xFE, 0xFF]);
                out.extend_from_slice(&encoded);
                (out, had_errors)
            }
            Self::Windows1252 => {
                let (encoded, _, had_errors) = WINDOWS_1252.encode(text);
                (encoded.into_owned(), had_errors)
            }
        }
    }

    fn code(self) -> u8 {
        match self {
            Self::Utf8 => 0,
            Self::Utf8Bom => 1,
            Self::Utf16Le => 2,
            Self::Utf16Be => 3,
            Self::Windows1252 => 4,
        }
    }

    fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Utf8),
            1 => Some(Self::Utf8Bom),
            2 => Some(Self::Utf16Le),
            3 => Some(Self::Utf16Be),
            4 => Some(Self::Windows1252),
            _ => None,
        }
    }
}

/// Line terminator style for saving text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LineEnding {
    #[default]
    Lf,
    CrLf,
}

impl LineEnding {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
        }
    }

    fn code(self) -> u8 {
        match self {
            Self::Lf => 0,
            Self::CrLf => 1,
        }
    }

    fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Lf),
            1 => Some(Self::CrLf),
            _ => None,
        }
    }
}

/// Detects the dominant line ending in `text` (CRLF wins ties when present).
pub fn detect_line_ending(text: &str) -> LineEnding {
    let bytes = text.as_bytes();
    let mut crlf = 0usize;
    let mut bare_lf = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' && i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
            crlf += 1;
            i += 2;
        } else {
            if bytes[i] == b'\n' {
                bare_lf += 1;
            }
            i += 1;
        }
    }
    if crlf > 0 && crlf >= bare_lf {
        LineEnding::CrLf
    } else {
        LineEnding::Lf
    }
}

/// Converts all `\r\n`, `\r` and `\n` sequences in `text` to `ending`.
pub fn normalize_newlines(text: &str, ending: LineEnding) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 32);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push_str(ending.as_str());
        } else if c == '\n' {
            out.push_str(ending.as_str());
        } else {
            out.push(c);
        }
    }
    out
}

/// Encodes editor text with the selected line ending and character encoding.
/// Returns `(bytes, had_unmappable_characters)`.
pub fn encode_text(
    text: &str,
    encoding: TextEncoding,
    line_ending: LineEnding,
) -> (Vec<u8>, bool) {
    let normalized = normalize_newlines(text, line_ending);
    encoding.encode(&normalized)
}

/// Text buffer with a byte-offset line index.
#[derive(Clone, Debug, Default)]
pub struct TextBuffer {
    text: String,
    line_starts: Vec<usize>,
}

impl TextBuffer {
    pub fn new(text: impl Into<String>) -> Self {
        let mut buffer = Self {
            text: text.into(),
            line_starts: Vec::new(),
        };
        buffer.rebuild_lines();
        buffer
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn into_string(self) -> String {
        self.text
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// Byte offsets where each line starts (always begins with 0).
    pub fn line_starts(&self) -> &[usize] {
        &self.line_starts
    }

    /// Heap bytes used by the line index (for memory accounting).
    pub fn line_index_bytes(&self) -> usize {
        self.line_starts.capacity() * std::mem::size_of::<usize>()
    }

    /// Returns the line content without its trailing `\n` (or `\r\n`).
    pub fn line(&self, line_index: usize) -> Option<&str> {
        let range = self.line_range(line_index)?;
        Some(&self.text[range])
    }

    /// Byte range of a line's content excluding its line terminator.
    pub fn line_range(&self, line_index: usize) -> Option<Range<usize>> {
        let start = *self.line_starts.get(line_index)?;
        let raw_end = self
            .line_starts
            .get(line_index + 1)
            .copied()
            .unwrap_or(self.text.len());
        let mut end = raw_end;
        if end > start && self.text.as_bytes()[end - 1] == b'\n' {
            end -= 1;
        }
        if end > start && self.text.as_bytes()[end - 1] == b'\r' {
            end -= 1;
        }
        Some(start..end)
    }

    pub fn is_char_boundary(&self, offset: usize) -> bool {
        self.text.is_char_boundary(offset)
    }

    pub fn validate_offset(&self, offset: usize) -> Result<(), EditorError> {
        if offset > self.text.len() {
            return Err(EditorError::InvalidOffset {
                offset,
                len: self.text.len(),
            });
        }
        if !self.text.is_char_boundary(offset) {
            return Err(EditorError::NotCharBoundary(offset));
        }
        Ok(())
    }

    pub fn validate_range(&self, range: &Range<usize>) -> Result<(), EditorError> {
        if range.start > range.end || range.end > self.text.len() {
            return Err(EditorError::InvalidOffset {
                offset: range.end,
                len: self.text.len(),
            });
        }
        if !self.text.is_char_boundary(range.start) {
            return Err(EditorError::NotCharBoundary(range.start));
        }
        if !self.text.is_char_boundary(range.end) {
            return Err(EditorError::NotCharBoundary(range.end));
        }
        Ok(())
    }

    /// Zero-based line index containing `offset`.
    pub fn line_of_offset(&self, offset: usize) -> Result<usize, EditorError> {
        self.validate_offset(offset)?;
        let idx = self.line_starts.partition_point(|&start| start <= offset);
        Ok(idx.saturating_sub(1))
    }

    /// Zero-based `(line, character column)` for `offset`.
    pub fn line_col(&self, offset: usize) -> Result<(usize, usize), EditorError> {
        let line = self.line_of_offset(offset)?;
        let start = self.line_starts[line];
        let column = self.text[start..offset].chars().count();
        Ok((line, column))
    }

    /// Byte offset of a zero-based `(line, character column)`.
    pub fn offset_of(&self, line: usize, column: usize) -> Result<usize, EditorError> {
        let range = self.line_range(line).ok_or(EditorError::InvalidPosition)?;
        if column == 0 {
            return Ok(range.start);
        }
        let line_text = &self.text[range.clone()];
        for (chars, (byte_idx, _)) in line_text.char_indices().enumerate() {
            if chars == column {
                return Ok(range.start + byte_idx);
            }
        }
        if column == line_text.chars().count() {
            Ok(range.end)
        } else {
            Err(EditorError::InvalidPosition)
        }
    }

    /// Inserts `text` at `offset`, keeping the line index in sync.
    pub fn insert(&mut self, offset: usize, text: &str) -> Result<(), EditorError> {
        self.validate_offset(offset)?;
        if !text.is_empty() {
            self.text.insert_str(offset, text);
            self.rebuild_lines();
        }
        Ok(())
    }

    /// Deletes `range`, returning the removed text.
    pub fn delete(&mut self, range: Range<usize>) -> Result<String, EditorError> {
        self.replace(range, "")
    }

    /// Replaces `range` with `replacement`, returning the removed text.
    pub fn replace(
        &mut self,
        range: Range<usize>,
        replacement: &str,
    ) -> Result<String, EditorError> {
        self.validate_range(&range)?;
        if &self.text[range.clone()] == replacement {
            return Ok(replacement.to_string());
        }
        let removed = self.text[range.clone()].to_string();
        self.text.replace_range(range, replacement);
        self.rebuild_lines();
        Ok(removed)
    }

    fn rebuild_lines(&mut self) {
        self.line_starts.clear();
        self.line_starts.push(0);
        for (idx, byte) in self.text.bytes().enumerate() {
            if byte == b'\n' {
                self.line_starts.push(idx + 1);
            }
        }
    }
}

/// Search options shared by find and replace-all.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct FindOptions {
    /// Match case exactly (default: case-insensitive).
    pub case_sensitive: bool,
    /// Match only whole words.
    pub whole_word: bool,
    /// Treat `query` as a regular expression.
    pub use_regex: bool,
    /// Wrap to the start of the document for `find_next`.
    pub wrap: bool,
}

/// A single search hit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextMatch {
    pub range: Range<usize>,
    /// Zero-based line number of the match start.
    pub line: usize,
}

fn build_search_regex(query: &str, options: FindOptions) -> Result<Regex, EditorError> {
    if query.is_empty() {
        return Err(EditorError::EmptyPattern);
    }
    let pattern = if options.use_regex {
        if options.whole_word {
            format!(r"\b(?:{query})\b")
        } else {
            query.to_string()
        }
    } else {
        let escaped = regex::escape(query);
        if options.whole_word {
            format!(r"\b{escaped}\b")
        } else {
            escaped
        }
    };
    RegexBuilder::new(&pattern)
        .case_insensitive(!options.case_sensitive)
        .multi_line(true)
        .build()
        .map_err(|e| EditorError::InvalidRegex(e.to_string()))
}

fn line_number_at(text: &str, offset: usize) -> usize {
    let end = offset.min(text.len());
    text.as_bytes()[..end]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
}

fn match_from_regex(text: &str, m: regex::Match<'_>) -> TextMatch {
    TextMatch {
        range: m.start()..m.end(),
        line: line_number_at(text, m.start()),
    }
}

/// Finds the next match in `text` at or after byte offset `from`.
pub fn find_next_in_text(
    text: &str,
    query: &str,
    from: usize,
    options: FindOptions,
) -> Result<Option<TextMatch>, EditorError> {
    let re = build_search_regex(query, options)?;
    if from > text.len() {
        return Err(EditorError::InvalidOffset {
            offset: from,
            len: text.len(),
        });
    }
    let mut start = from;
    while start < text.len() && !text.is_char_boundary(start) {
        start += 1;
    }
    if let Some(m) = re.find_at(text, start) {
        return Ok(Some(match_from_regex(text, m)));
    }
    if options.wrap
        && start > 0
        && let Some(m) = re.find(text)
    {
        return Ok(Some(match_from_regex(text, m)));
    }
    Ok(None)
}

/// Finds up to `max_results` non-overlapping matches in `text`.
pub fn find_all_in_text(
    text: &str,
    query: &str,
    options: FindOptions,
    max_results: usize,
) -> Result<Vec<TextMatch>, EditorError> {
    let re = build_search_regex(query, options)?;
    if max_results == 0 {
        return Ok(Vec::new());
    }
    Ok(re
        .find_iter(text)
        .take(max_results)
        .map(|m| match_from_regex(text, m))
        .collect())
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RangeEdit {
    range: Range<usize>,
    old_text: String,
    new_text: String,
}

impl RangeEdit {
    fn byte_size(&self) -> usize {
        self.old_text.len() + self.new_text.len() + 32
    }
}

fn entries_byte_size(edits: &[RangeEdit]) -> usize {
    edits.iter().map(RangeEdit::byte_size).sum()
}

fn apply_edits(
    buffer: &mut TextBuffer,
    edits: &[RangeEdit],
    forward: bool,
) -> Result<(), EditorError> {
    // Ranges are recorded in original coordinates; applying them from the end
    // keeps earlier offsets valid while lengths change.
    for edit in edits.iter().rev() {
        if forward {
            buffer.replace(edit.range.clone(), &edit.new_text)?;
        } else {
            let start = edit.range.start;
            let end = start.saturating_add(edit.new_text.len());
            buffer.replace(start..end, &edit.old_text)?;
        }
    }
    Ok(())
}

/// Editable text document with undo/redo history and search helpers.
#[derive(Clone, Debug)]
pub struct TextEditor {
    buffer: TextBuffer,
    undo_stack: Vec<Vec<RangeEdit>>,
    redo_stack: Vec<Vec<RangeEdit>>,
    undo_bytes: usize,
    redo_bytes: usize,
    revision: u64,
    saved_revision: u64,
    read_only: bool,
    max_bytes: usize,
    max_undo_bytes: usize,
}

impl TextEditor {
    /// Creates an editor with default limits.
    pub fn new(text: impl Into<String>) -> Self {
        Self::with_limits(text, MAX_EDITOR_BYTES, DEFAULT_MAX_UNDO_BYTES)
    }

    /// Creates an editor with explicit byte and undo-memory limits. The byte
    /// limit is raised to the initial text length if necessary.
    pub fn with_limits(text: impl Into<String>, max_bytes: usize, max_undo_bytes: usize) -> Self {
        let buffer = TextBuffer::new(text);
        let max_bytes = max_bytes.max(buffer.len());
        Self {
            buffer,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            undo_bytes: 0,
            redo_bytes: 0,
            revision: 0,
            saved_revision: 0,
            read_only: false,
            max_bytes,
            max_undo_bytes,
        }
    }

    pub fn text(&self) -> &str {
        self.buffer.as_str()
    }

    pub fn buffer(&self) -> &TextBuffer {
        &self.buffer
    }

    pub fn into_text(self) -> String {
        self.buffer.into_string()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// True when there are changes since the last [`mark_saved`](Self::mark_saved).
    pub fn is_dirty(&self) -> bool {
        self.revision != self.saved_revision
    }

    /// Marks the current revision as saved/clean.
    pub fn mark_saved(&mut self) {
        self.saved_revision = self.revision;
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    pub fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
    }

    pub fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    pub fn undo_bytes(&self) -> usize {
        self.undo_bytes
    }

    pub fn redo_bytes(&self) -> usize {
        self.redo_bytes
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_depth(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_depth(&self) -> usize {
        self.redo_stack.len()
    }

    pub fn clear_history(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.undo_bytes = 0;
        self.redo_bytes = 0;
    }

    pub fn line_count(&self) -> usize {
        self.buffer.line_count()
    }

    pub fn line(&self, line_index: usize) -> Option<&str> {
        self.buffer.line(line_index)
    }

    pub fn find_next(
        &self,
        query: &str,
        from: usize,
        options: FindOptions,
    ) -> Result<Option<TextMatch>, EditorError> {
        find_next_in_text(self.text(), query, from, options)
    }

    pub fn find_all(
        &self,
        query: &str,
        options: FindOptions,
        max_results: usize,
    ) -> Result<Vec<TextMatch>, EditorError> {
        find_all_in_text(self.text(), query, options, max_results)
    }

    /// Byte offset of a 1-based line start (go-to-line).
    pub fn goto_line(&self, line_one_based: usize) -> Result<usize, EditorError> {
        if line_one_based == 0 || line_one_based > self.buffer.line_count() {
            return Err(EditorError::InvalidPosition);
        }
        Ok(self.buffer.line_starts()[line_one_based - 1])
    }

    fn check_editable(&self) -> Result<(), EditorError> {
        if self.read_only {
            Err(EditorError::ReadOnly)
        } else {
            Ok(())
        }
    }

    fn check_size(&self, new_len: usize) -> Result<(), EditorError> {
        if new_len > self.max_bytes {
            Err(EditorError::TooLarge {
                limit: self.max_bytes,
            })
        } else {
            Ok(())
        }
    }

    fn record(&mut self, edits: Vec<RangeEdit>) {
        if edits.is_empty() {
            return;
        }
        let added = entries_byte_size(&edits);
        self.undo_bytes = self.undo_bytes.saturating_add(added);
        self.undo_stack.push(edits);
        self.redo_stack.clear();
        self.redo_bytes = 0;
        while self.undo_stack.len() > 1
            && (self.undo_bytes > self.max_undo_bytes
                || self.undo_stack.len() > MAX_UNDO_ENTRIES)
        {
            let removed = self.undo_stack.remove(0);
            self.undo_bytes = self.undo_bytes.saturating_sub(entries_byte_size(&removed));
        }
        self.revision = self.revision.saturating_add(1);
    }

    /// Inserts `text` at `offset`.
    pub fn insert(&mut self, offset: usize, text: &str) -> Result<(), EditorError> {
        self.check_editable()?;
        self.buffer.validate_offset(offset)?;
        if text.is_empty() {
            return Ok(());
        }
        let new_len = self.buffer.len().saturating_add(text.len());
        self.check_size(new_len)?;
        self.buffer.insert(offset, text)?;
        self.record(vec![RangeEdit {
            range: offset..offset,
            old_text: String::new(),
            new_text: text.to_string(),
        }]);
        Ok(())
    }

    /// Deletes `range`.
    pub fn delete(&mut self, range: Range<usize>) -> Result<(), EditorError> {
        self.replace_range(range, "")
    }

    /// Replaces `range` with `replacement`.
    pub fn replace_range(
        &mut self,
        range: Range<usize>,
        replacement: &str,
    ) -> Result<(), EditorError> {
        self.check_editable()?;
        self.buffer.validate_range(&range)?;
        let removed_len = range.end - range.start;
        let new_len = self
            .buffer
            .len()
            .saturating_sub(removed_len)
            .saturating_add(replacement.len());
        self.check_size(new_len)?;
        if &self.buffer.as_str()[range.clone()] == replacement {
            return Ok(());
        }
        let old_text = self.buffer.replace(range.clone(), replacement)?;
        self.record(vec![RangeEdit {
            range,
            old_text,
            new_text: replacement.to_string(),
        }]);
        Ok(())
    }

    /// Replaces every match of `query`, up to `max_replacements` matches, as a
    /// single undoable step. Returns the number of replacements applied.
    ///
    /// When `options.use_regex` is set, `replacement` may use capture
    /// references such as `$1`; for literal searches the replacement text is
    /// inserted verbatim (`$` has no special meaning).
    pub fn replace_all(
        &mut self,
        query: &str,
        replacement: &str,
        options: FindOptions,
        max_replacements: usize,
    ) -> Result<usize, EditorError> {
        self.check_editable()?;
        let re = build_search_regex(query, options)?;
        if max_replacements == 0 {
            return Ok(0);
        }

        let mut edits = Vec::new();
        for caps in re.captures_iter(self.buffer.as_str()) {
            let Some(m) = caps.get(0) else {
                continue;
            };
            let new_text = if options.use_regex {
                let mut expanded = String::new();
                caps.expand(replacement, &mut expanded);
                expanded
            } else {
                replacement.to_string()
            };
            if m.as_str() == new_text {
                continue;
            }
            edits.push(RangeEdit {
                range: m.start()..m.end(),
                old_text: m.as_str().to_string(),
                new_text,
            });
            if edits.len() >= max_replacements {
                break;
            }
        }

        if edits.is_empty() {
            return Ok(0);
        }

        let removed_total: usize = edits.iter().map(|e| e.old_text.len()).sum();
        let added_total: usize = edits.iter().map(|e| e.new_text.len()).sum();
        let new_len = self
            .buffer
            .len()
            .saturating_sub(removed_total)
            .saturating_add(added_total);
        self.check_size(new_len)?;

        apply_edits(&mut self.buffer, &edits, true)?;
        let count = edits.len();
        self.record(edits);
        Ok(count)
    }

    /// Undoes the last edit. Returns false when history is empty or read-only.
    pub fn undo(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let Some(entry) = self.undo_stack.pop() else {
            return false;
        };
        let size = entries_byte_size(&entry);
        if apply_edits(&mut self.buffer, &entry, false).is_err() {
            self.undo_stack.push(entry);
            return false;
        }
        self.undo_bytes = self.undo_bytes.saturating_sub(size);
        self.redo_bytes = self.redo_bytes.saturating_add(size);
        self.redo_stack.push(entry);
        self.revision = self.revision.saturating_add(1);
        true
    }

    /// Re-applies the last undone edit. Returns false when redo is empty.
    pub fn redo(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let Some(entry) = self.redo_stack.pop() else {
            return false;
        };
        let size = entries_byte_size(&entry);
        if apply_edits(&mut self.buffer, &entry, true).is_err() {
            self.redo_stack.push(entry);
            return false;
        }
        self.redo_bytes = self.redo_bytes.saturating_sub(size);
        self.undo_bytes = self.undo_bytes.saturating_add(size);
        self.undo_stack.push(entry);
        self.revision = self.revision.saturating_add(1);
        true
    }

    /// Encodes the current text for saving with the chosen encoding/line ending.
    pub fn encode(&self, encoding: TextEncoding, line_ending: LineEnding) -> (Vec<u8>, bool) {
        encode_text(self.text(), encoding, line_ending)
    }

    /// Atomically saves the current text to `path` as Save As/Save.
    ///
    /// Refuses to overwrite an existing file unless `options.overwrite` is
    /// true, never truncates the original when encoding or I/O fails, and
    /// marks the editor clean only after the save commits.
    pub fn save_as(&mut self, path: &Path, options: SaveOptions) -> Result<usize, EditorError> {
        let written = save_text_atomic(self.text(), path, options)?;
        self.mark_saved();
        Ok(written)
    }

    /// Rebuilds an editor from a recovery snapshot. Restored documents start
    /// dirty (unsaved) so the UI can ask before overwriting the original.
    pub fn from_snapshot(snapshot: &EditorSnapshot) -> Self {
        let mut editor = TextEditor::new(snapshot.content.clone());
        editor.revision = snapshot.revision.max(1);
        editor.saved_revision = 0;
        editor
    }
}

/// Options for saving a text file atomically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveOptions {
    pub encoding: TextEncoding,
    pub line_ending: LineEnding,
    /// When false (default for Save As), an existing destination is an error.
    pub overwrite: bool,
}

impl Default for SaveOptions {
    fn default() -> Self {
        Self {
            encoding: TextEncoding::Utf8,
            line_ending: LineEnding::Lf,
            overwrite: false,
        }
    }
}

/// A document loaded from raw bytes, ready for editing.
#[derive(Clone, Debug)]
pub struct LoadedDocument {
    pub editor: TextEditor,
    pub encoding: TextEncoding,
    pub line_ending: LineEnding,
    pub had_encoding_errors: bool,
}

/// Decodes raw bytes, detects encoding and line ending, and normalizes the
/// editing buffer to LF while remembering the original line ending for saves.
pub fn load_document(bytes: &[u8], read_only: bool) -> LoadedDocument {
    let encoding = TextEncoding::detect(bytes);
    let (decoded, had_encoding_errors) = encoding.decode(bytes);
    let line_ending = detect_line_ending(&decoded);
    let normalized = normalize_newlines(&decoded, LineEnding::Lf);
    let mut editor = TextEditor::new(normalized);
    editor.set_read_only(read_only);
    editor.mark_saved();
    LoadedDocument {
        editor,
        encoding,
        line_ending,
        had_encoding_errors,
    }
}

struct TempFileGuard {
    path: PathBuf,
    armed: bool,
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn create_temp_file(parent: &Path, base_name: &str) -> Result<(File, PathBuf), EditorError> {
    for _ in 0..8 {
        let counter = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let tmp_path = parent.join(format!(
            ".{}.{}.{}.tmp",
            base_name,
            std::process::id(),
            counter
        ));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
        {
            Ok(file) => return Ok((file, tmp_path)),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(EditorError::Io(err)),
        }
    }
    Err(EditorError::Io(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not allocate a temporary save file",
    )))
}

/// Writes `bytes` to `path` via a temporary file in the same directory.
///
/// With `overwrite == false` an existing file is never replaced: the commit
/// step uses a hard link (atomic no-replace) where supported, falling back to
/// a checked rename on filesystems without hard links. Temporary files are
/// removed on every error path.
pub fn write_file_atomic(path: &Path, bytes: &[u8], overwrite: bool) -> Result<(), EditorError> {
    if !overwrite && path.exists() {
        return Err(EditorError::AlreadyExists(path.to_path_buf()));
    }

    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let base_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("document");

    let (mut file, tmp_path) = create_temp_file(parent, base_name)?;
    let mut guard = TempFileGuard {
        path: tmp_path.clone(),
        armed: true,
    };

    file.write_all(bytes)?;
    file.flush()?;
    file.sync_all()?;
    drop(file);

    if overwrite {
        fs::rename(&tmp_path, path)?;
        guard.armed = false;
    } else {
        match fs::hard_link(&tmp_path, path) {
            Ok(()) => {
                let _ = fs::remove_file(&tmp_path);
                guard.armed = false;
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err(EditorError::AlreadyExists(path.to_path_buf()));
            }
            Err(_) => {
                // Filesystems such as FAT may not support hard links. Re-check
                // for an existing destination before the rename fallback.
                if path.exists() {
                    return Err(EditorError::AlreadyExists(path.to_path_buf()));
                }
                fs::rename(&tmp_path, path)?;
                guard.armed = false;
            }
        }
    }

    // Best-effort directory fsync so the rename survives power loss.
    if let Ok(dir) = File::open(parent) {
        let _ = dir.sync_all();
    }
    Ok(())
}

/// Encodes `text` and saves it atomically to `path`.
pub fn save_text_atomic(
    text: &str,
    path: &Path,
    options: SaveOptions,
) -> Result<usize, EditorError> {
    let (bytes, had_errors) = encode_text(text, options.encoding, options.line_ending);
    if had_errors {
        return Err(EditorError::UnmappableCharacters {
            encoding: options.encoding.label(),
        });
    }
    write_file_atomic(path, &bytes, options.overwrite)?;
    Ok(bytes.len())
}

/// Crash-recovery / autosave snapshot for one document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorSnapshot {
    /// Original file path, or `None` for an untitled document.
    pub original_path: Option<String>,
    pub encoding: TextEncoding,
    pub line_ending: LineEnding,
    pub revision: u64,
    pub saved_unix_ms: u64,
    /// Buffer content (LF-normalized text).
    pub content: String,
}

impl EditorSnapshot {
    pub fn from_editor(
        editor: &TextEditor,
        original_path: Option<&Path>,
        encoding: TextEncoding,
        line_ending: LineEnding,
        saved_unix_ms: u64,
    ) -> Self {
        Self {
            original_path: original_path.map(|p| p.to_string_lossy().into_owned()),
            encoding,
            line_ending,
            revision: editor.revision(),
            saved_unix_ms,
            content: editor.text().to_string(),
        }
    }

    /// Serializes the snapshot into the versioned binary format:
    /// magic(8) | version u16 | encoding u8 | line_ending u8 | reserved u16 |
    /// saved_unix_ms u64 | revision u64 | path_len u32 (u32::MAX = none) |
    /// path bytes | content_len u64 | content bytes | SHA-256(32).
    pub fn to_bytes(&self) -> Result<Vec<u8>, EditorError> {
        if self.content.len() > MAX_SNAPSHOT_BYTES {
            return Err(EditorError::SnapshotTooLarge {
                limit: MAX_SNAPSHOT_BYTES,
            });
        }
        let path_bytes = self.original_path.as_deref().map(str::as_bytes);
        if let Some(path) = path_bytes
            && path.len() > MAX_SNAPSHOT_PATH_BYTES
        {
            return Err(EditorError::InvalidSnapshot(
                "original path is too long".into(),
            ));
        }

        let header_len = 8 + 2 + 1 + 1 + 2 + 8 + 8 + 4;
        let mut out = Vec::with_capacity(
            header_len + path_bytes.map_or(0, <[u8]>::len) + 8 + self.content.len() + 32,
        );
        out.extend_from_slice(SNAPSHOT_MAGIC);
        out.extend_from_slice(&SNAPSHOT_VERSION.to_le_bytes());
        out.push(self.encoding.code());
        out.push(self.line_ending.code());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&self.saved_unix_ms.to_le_bytes());
        out.extend_from_slice(&self.revision.to_le_bytes());
        match path_bytes {
            Some(path) => {
                let len = u32::try_from(path.len()).map_err(|_| {
                    EditorError::InvalidSnapshot("original path is too long".into())
                })?;
                out.extend_from_slice(&len.to_le_bytes());
                out.extend_from_slice(path);
            }
            None => out.extend_from_slice(&u32::MAX.to_le_bytes()),
        }
        out.extend_from_slice(&(self.content.len() as u64).to_le_bytes());
        out.extend_from_slice(self.content.as_bytes());

        let digest = Sha256::digest(&out);
        out.extend_from_slice(&digest);
        Ok(out)
    }

    /// Parses and verifies a snapshot produced by [`to_bytes`](Self::to_bytes).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, EditorError> {
        const MIN_LEN: usize = 8 + 2 + 1 + 1 + 2 + 8 + 8 + 4 + 8 + 32;
        if bytes.len() < MIN_LEN {
            return Err(EditorError::InvalidSnapshot("snapshot too short".into()));
        }
        if &bytes[..8] != SNAPSHOT_MAGIC {
            return Err(EditorError::InvalidSnapshot("bad magic".into()));
        }
        let (body, digest_bytes) = bytes.split_at(bytes.len() - 32);
        let computed = Sha256::digest(body);
        if computed.as_slice() != digest_bytes {
            return Err(EditorError::InvalidSnapshot("checksum mismatch".into()));
        }

        let mut reader = SnapshotReader::new(body);
        reader.skip(8)?;
        let version = reader.u16()?;
        if version != SNAPSHOT_VERSION {
            return Err(EditorError::InvalidSnapshot(format!(
                "unsupported version {version}"
            )));
        }
        let encoding = TextEncoding::from_code(reader.u8()?)
            .ok_or_else(|| EditorError::InvalidSnapshot("unknown encoding".into()))?;
        let line_ending = LineEnding::from_code(reader.u8()?)
            .ok_or_else(|| EditorError::InvalidSnapshot("unknown line ending".into()))?;
        let _reserved = reader.u16()?;
        let saved_unix_ms = reader.u64()?;
        let revision = reader.u64()?;
        let path_len = reader.u32()?;
        let original_path = if path_len == u32::MAX {
            None
        } else {
            let len = path_len as usize;
            if len > MAX_SNAPSHOT_PATH_BYTES {
                return Err(EditorError::InvalidSnapshot(
                    "original path is too long".into(),
                ));
            }
            let raw = reader.take(len)?;
            Some(
                String::from_utf8(raw.to_vec())
                    .map_err(|_| EditorError::InvalidSnapshot("path is not UTF-8".into()))?,
            )
        };
        let content_len = reader.u64()?;
        if content_len > MAX_SNAPSHOT_BYTES as u64 {
            return Err(EditorError::SnapshotTooLarge {
                limit: MAX_SNAPSHOT_BYTES,
            });
        }
        let content_bytes = reader.take(usize::try_from(content_len).map_err(|_| {
            EditorError::SnapshotTooLarge {
                limit: MAX_SNAPSHOT_BYTES,
            }
        })?)?;
        if !reader.is_empty() {
            return Err(EditorError::InvalidSnapshot("trailing bytes".into()));
        }
        let content = String::from_utf8(content_bytes.to_vec())
            .map_err(|_| EditorError::InvalidSnapshot("content is not UTF-8".into()))?;

        Ok(Self {
            original_path,
            encoding,
            line_ending,
            revision,
            saved_unix_ms,
            content,
        })
    }
}

struct SnapshotReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> SnapshotReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn is_empty(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], EditorError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| EditorError::InvalidSnapshot("size overflow".into()))?;
        if end > self.bytes.len() {
            return Err(EditorError::InvalidSnapshot(
                "unexpected end of snapshot".into(),
            ));
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn skip(&mut self, len: usize) -> Result<(), EditorError> {
        self.take(len)?;
        Ok(())
    }

    fn u8(&mut self) -> Result<u8, EditorError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, EditorError> {
        let raw = self.take(2)?;
        let mut buf = [0u8; 2];
        buf.copy_from_slice(raw);
        Ok(u16::from_le_bytes(buf))
    }

    fn u32(&mut self) -> Result<u32, EditorError> {
        let raw = self.take(4)?;
        let mut buf = [0u8; 4];
        buf.copy_from_slice(raw);
        Ok(u32::from_le_bytes(buf))
    }

    fn u64(&mut self) -> Result<u64, EditorError> {
        let raw = self.take(8)?;
        let mut buf = [0u8; 8];
        buf.copy_from_slice(raw);
        Ok(u64::from_le_bytes(buf))
    }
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

fn snapshot_file_name(original_path: Option<&str>) -> String {
    let key = original_path.unwrap_or("<untitled>");
    let digest = Sha256::digest(key.as_bytes());
    let hash = hex_encode(&digest[..16]);
    format!("edit-{hash}.snap")
}

/// Stores crash-recovery snapshots in a dedicated directory.
#[derive(Clone, Debug)]
pub struct SnapshotStore {
    dir: PathBuf,
}

impl SnapshotStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Snapshot file path for an original path (or untitled document).
    pub fn snapshot_path(&self, original_path: Option<&str>) -> PathBuf {
        self.dir.join(snapshot_file_name(original_path))
    }

    /// Atomically writes a snapshot for its `original_path`.
    pub fn write(&self, snapshot: &EditorSnapshot) -> Result<PathBuf, EditorError> {
        fs::create_dir_all(&self.dir)?;
        let bytes = snapshot.to_bytes()?;
        let path = self.snapshot_path(snapshot.original_path.as_deref());
        write_file_atomic(&path, &bytes, true)?;
        Ok(path)
    }

    /// Reads the snapshot for `original_path`, or `None` when none exists.
    pub fn read(&self, original_path: Option<&str>) -> Result<Option<EditorSnapshot>, EditorError> {
        let path = self.snapshot_path(original_path);
        match fs::read(&path) {
            Ok(bytes) => Ok(Some(EditorSnapshot::from_bytes(&bytes)?)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(EditorError::Io(err)),
        }
    }

    /// Removes a snapshot after a successful save or explicit discard.
    pub fn remove(&self, original_path: Option<&str>) -> Result<(), EditorError> {
        let path = self.snapshot_path(original_path);
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(EditorError::Io(err)),
        }
    }

    /// Lists snapshot files currently in the store directory.
    pub fn list(&self) -> Result<Vec<PathBuf>, EditorError> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(EditorError::Io(err)),
        };
        let mut paths = Vec::new();
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("snap") {
                paths.push(path);
            }
        }
        paths.sort();
        Ok(paths)
    }
}

/// Autosave cadence and snapshot size policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutosavePolicy {
    /// Minimum time between autosave snapshots.
    pub interval_ms: u64,
    /// Maximum snapshot content size written automatically.
    pub max_snapshot_bytes: usize,
}

impl Default for AutosavePolicy {
    fn default() -> Self {
        Self {
            interval_ms: 15_000,
            max_snapshot_bytes: 4 * 1024 * 1024,
        }
    }
}

impl AutosavePolicy {
    /// True when a dirty document has not been snapshotted within `interval_ms`.
    pub fn is_due(&self, now_ms: u64, last_save_ms: Option<u64>, dirty: bool) -> bool {
        if !dirty {
            return false;
        }
        match last_save_ms {
            None => true,
            Some(last) => now_ms.saturating_sub(last) >= self.interval_ms,
        }
    }

    /// Builds a snapshot respecting this policy's size limit.
    pub fn snapshot(
        &self,
        editor: &TextEditor,
        original_path: Option<&Path>,
        encoding: TextEncoding,
        line_ending: LineEnding,
        now_ms: u64,
    ) -> Result<EditorSnapshot, EditorError> {
        if editor.text().len() > self.max_snapshot_bytes {
            return Err(EditorError::SnapshotTooLarge {
                limit: self.max_snapshot_bytes,
            });
        }
        Ok(EditorSnapshot::from_editor(
            editor,
            original_path,
            encoding,
            line_ending,
            now_ms,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn line_index_and_positions() {
        let buffer = TextBuffer::new("alpha\nbeta\r\ngamma");
        assert_eq!(buffer.line_count(), 3);
        assert_eq!(buffer.line(0), Some("alpha"));
        assert_eq!(buffer.line(1), Some("beta"));
        assert_eq!(buffer.line(2), Some("gamma"));
        assert_eq!(buffer.line(3), None);
        assert_eq!(buffer.line_range(0), Some(0..5));
        assert_eq!(buffer.line_range(1), Some(6..10));
        assert_eq!(buffer.line_range(2), Some(12..17));

        assert_eq!(buffer.line_of_offset(0).unwrap(), 0);
        assert_eq!(buffer.line_of_offset(6).unwrap(), 1);
        assert_eq!(buffer.line_of_offset(17).unwrap(), 2);
        assert_eq!(buffer.line_col(7).unwrap(), (1, 1));
        assert_eq!(buffer.offset_of(1, 2).unwrap(), 8);
        assert_eq!(buffer.offset_of(2, 5).unwrap(), 17);
        assert!(buffer.offset_of(2, 6).is_err());
        assert!(buffer.line_of_offset(18).is_err());

        let unicode = TextBuffer::new("héllo\n🌍x");
        assert_eq!(unicode.line_col(1).unwrap(), (0, 1));
        assert_eq!(unicode.line_col(3).unwrap(), (0, 2));
        assert_eq!(unicode.offset_of(0, 1).unwrap(), 1);
        assert_eq!(unicode.offset_of(1, 1).unwrap(), 11);
        assert!(unicode.validate_offset(2).is_err());
        assert!(unicode.validate_offset(3).is_ok());
    }

    #[test]
    fn buffer_insert_delete_replace() {
        let mut buffer = TextBuffer::new("hello world");
        buffer.insert(5, ",").unwrap();
        assert_eq!(buffer.as_str(), "hello, world");
        assert_eq!(buffer.line_count(), 1);
        let removed = buffer.delete(0..6).unwrap();
        assert_eq!(removed, "hello,");
        assert_eq!(buffer.as_str(), " world");
        buffer.insert(0, "one\ntwo\n").unwrap();
        assert_eq!(buffer.line_count(), 3);
        assert_eq!(buffer.line(1), Some("two"));
        let removed = buffer.replace(0..3, "1").unwrap();
        assert_eq!(removed, "one");
        assert_eq!(buffer.line(0), Some("1"));
        assert!(buffer.insert(999, "x").is_err());
    }

    #[test]
    fn editor_undo_redo_and_dirty_tracking() {
        let mut editor = TextEditor::new("hello");
        assert!(!editor.is_dirty());
        assert!(!editor.can_undo());

        editor.insert(5, " world").unwrap();
        assert_eq!(editor.text(), "hello world");
        assert!(editor.is_dirty());
        assert!(editor.can_undo());

        editor.replace_range(0..5, "goodbye").unwrap();
        assert_eq!(editor.text(), "goodbye world");
        editor.delete(7..13).unwrap();
        assert_eq!(editor.text(), "goodbye");
        assert_eq!(editor.undo_depth(), 3);

        assert!(editor.undo());
        assert_eq!(editor.text(), "goodbye world");
        assert!(editor.undo());
        assert_eq!(editor.text(), "hello world");
        assert!(editor.redo());
        assert_eq!(editor.text(), "goodbye world");

        // A new edit clears the redo stack.
        editor.insert(0, "> ").unwrap();
        assert!(!editor.can_redo());
        assert!(!editor.redo());

        editor.mark_saved();
        assert!(!editor.is_dirty());
        editor.undo();
        assert!(editor.is_dirty());

        editor.set_read_only(true);
        assert!(editor.insert(0, "x").is_err());
        assert!(!editor.undo());
        assert!(!editor.redo());
    }

    #[test]
    fn editor_byte_limit_and_undo_memory_bound() {
        let mut editor = TextEditor::with_limits("abc", 8, 64);
        let err = editor.replace_range(0..3, "123456789").unwrap_err();
        assert!(matches!(err, EditorError::TooLarge { limit: 8 }));
        assert_eq!(editor.text(), "abc");

        for i in 0..20 {
            editor.insert(0, &format!("{i}")).unwrap();
        }
        assert!(
            editor.undo_bytes() <= 64 + 64,
            "undo memory should stay bounded"
        );
        assert!(editor.undo_depth() < 20);
    }

    #[test]
    fn find_helpers_and_replace_all() {
        let mut editor = TextEditor::new("Foo foo food\nfoo bar");
        let opts = FindOptions::default();
        let first = editor.find_next("foo", 0, opts).unwrap().unwrap();
        assert_eq!(first.range, 0..3);
        assert_eq!(first.line, 0);

        let case_opts = FindOptions {
            case_sensitive: true,
            ..Default::default()
        };
        let hit = editor.find_next("Foo", 0, case_opts).unwrap().unwrap();
        assert_eq!(hit.range, 0..3);
        assert!(editor.find_next("Foo", 1, case_opts).unwrap().is_none());
        let wrapped = FindOptions {
            case_sensitive: true,
            wrap: true,
            ..Default::default()
        };
        assert_eq!(
            editor.find_next("Foo", 1, wrapped).unwrap().unwrap().range,
            0..3
        );

        let word_opts = FindOptions {
            whole_word: true,
            ..Default::default()
        };
        let all = editor.find_all("foo", word_opts, 10).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[2].line, 1);

        let regex_opts = FindOptions {
            use_regex: true,
            ..Default::default()
        };
        let all = editor.find_all(r"fo+", regex_opts, 10).unwrap();
        assert_eq!(all.len(), 4);
        assert!(matches!(
            editor.find_all("(", regex_opts, 10),
            Err(EditorError::InvalidRegex(_))
        ));
        assert!(matches!(
            editor.find_all("", opts, 10),
            Err(EditorError::EmptyPattern)
        ));

        // Literal replace-all treats `$` literally and undoes as one step.
        let mut literal = TextEditor::new("foo and foo");
        let replaced = literal
            .replace_all("foo", "$1", FindOptions::default(), 10)
            .unwrap();
        assert_eq!(replaced, 2);
        assert_eq!(literal.text(), "$1 and $1");
        assert!(literal.undo());
        assert_eq!(literal.text(), "foo and foo");
        assert!(literal.redo());
        assert_eq!(literal.text(), "$1 and $1");

        // Regex replace-all expands capture groups.
        let mut regex_editor = TextEditor::new("a1 b2");
        let count = regex_editor
            .replace_all(r"([a-z])(\d)", "$2$1", regex_opts, 10)
            .unwrap();
        assert_eq!(count, 2);
        assert_eq!(regex_editor.text(), "1a 2b");
        assert!(regex_editor.undo());
        assert_eq!(regex_editor.text(), "a1 b2");

        // Respects max_replacements.
        let mut limited = TextEditor::new("foo foo foo");
        assert_eq!(
            limited
                .replace_all("foo", "x", FindOptions::default(), 2)
                .unwrap(),
            2
        );
        assert_eq!(limited.text(), "x x foo");
    }

    #[test]
    fn goto_line_helpers() {
        let editor = TextEditor::new("one\ntwo\nthree");
        assert_eq!(editor.goto_line(1).unwrap(), 0);
        assert_eq!(editor.goto_line(2).unwrap(), 4);
        assert_eq!(editor.goto_line(3).unwrap(), 8);
        assert!(editor.goto_line(0).is_err());
        assert!(editor.goto_line(4).is_err());
    }

    #[test]
    fn encodings_roundtrip_and_lossy_detection() {
        let text = "héllo 🌍\nline 2";
        for encoding in [
            TextEncoding::Utf8,
            TextEncoding::Utf8Bom,
            TextEncoding::Utf16Le,
            TextEncoding::Utf16Be,
        ] {
            let (bytes, had_errors) = encoding.encode(text);
            assert!(!had_errors, "{encoding:?}");
            let detected = TextEncoding::detect(&bytes);
            assert_eq!(detected, encoding, "{encoding:?}");
            let (decoded, errors) = detected.decode(&bytes);
            assert!(!errors);
            assert_eq!(decoded, text);
        }

        let (bytes, had_errors) = TextEncoding::Windows1252.encode("école");
        assert!(!had_errors);
        assert_eq!(TextEncoding::detect(&bytes), TextEncoding::Windows1252);
        assert_eq!(
            TextEncoding::Windows1252.decode(&bytes),
            ("école".to_string(), false)
        );

        let (_, had_errors) = TextEncoding::Windows1252.encode("🌍");
        assert!(had_errors);
    }

    #[test]
    fn line_ending_detection_and_normalization() {
        assert_eq!(detect_line_ending("a\nb\n"), LineEnding::Lf);
        assert_eq!(detect_line_ending("a\r\nb\r\n"), LineEnding::CrLf);
        assert_eq!(detect_line_ending("a\r\nb\nc\r\n"), LineEnding::CrLf);
        assert_eq!(detect_line_ending("no newlines"), LineEnding::Lf);
        assert_eq!(
            normalize_newlines("a\r\nb\rc\nd", LineEnding::Lf),
            "a\nb\nc\nd"
        );
        assert_eq!(
            normalize_newlines("a\nb\nc", LineEnding::CrLf),
            "a\r\nb\r\nc"
        );
        let (bytes, errors) = encode_text("a\nb", TextEncoding::Utf8, LineEnding::CrLf);
        assert!(!errors);
        assert_eq!(bytes, b"a\r\nb");
    }

    #[test]
    fn load_document_normalizes_and_marks_clean() {
        let loaded = load_document(b"\xEF\xBB\xBFone\r\ntwo\r\n", false);
        assert_eq!(loaded.encoding, TextEncoding::Utf8Bom);
        assert_eq!(loaded.line_ending, LineEnding::CrLf);
        assert!(!loaded.had_encoding_errors);
        assert_eq!(loaded.editor.text(), "one\ntwo\n");
        assert!(!loaded.editor.is_dirty());
        let (bytes, errors) = loaded
            .editor
            .encode(loaded.encoding, loaded.line_ending);
        assert!(!errors);
        assert_eq!(bytes, b"\xEF\xBB\xBFone\r\ntwo\r\n");

        let read_only = load_document(b"data", true);
        assert!(read_only.editor.is_read_only());
    }

    #[test]
    fn snapshot_roundtrip_tamper_and_store() {
        let dir = tempdir().unwrap();
        let mut editor = TextEditor::new("first\nsecond\n");
        editor.insert(0, "// edited\n").unwrap();
        let snapshot = EditorSnapshot::from_editor(
            &editor,
            Some(Path::new("/tmp/notes.txt")),
            TextEncoding::Utf16Le,
            LineEnding::CrLf,
            1_700_000_000_000,
        );
        let bytes = snapshot.to_bytes().unwrap();
        assert_eq!(&bytes[..8], SNAPSHOT_MAGIC);
        let decoded = EditorSnapshot::from_bytes(&bytes).unwrap();
        assert_eq!(decoded, snapshot);

        // Tampering with content fails the checksum.
        let mut tampered = bytes.clone();
        let idx = tampered.len() - 33;
        tampered[idx] ^= 0x01;
        assert!(matches!(
            EditorSnapshot::from_bytes(&tampered),
            Err(EditorError::InvalidSnapshot(_))
        ));
        assert!(matches!(
            EditorSnapshot::from_bytes(&bytes[..10]),
            Err(EditorError::InvalidSnapshot(_))
        ));

        let store = SnapshotStore::new(dir.path().join("recovery"));
        assert!(store.list().unwrap().is_empty());
        let path = store.write(&snapshot).unwrap();
        assert!(path.exists());
        assert_eq!(store.list().unwrap(), vec![path]);
        let loaded = store.read(Some("/tmp/notes.txt")).unwrap().unwrap();
        assert_eq!(loaded, snapshot);
        assert!(store.read(Some("/tmp/other.txt")).unwrap().is_none());
        store.remove(Some("/tmp/notes.txt")).unwrap();
        assert!(store.read(Some("/tmp/notes.txt")).unwrap().is_none());

        let restored = TextEditor::from_snapshot(&snapshot);
        assert_eq!(restored.text(), editor.text());
        assert!(restored.is_dirty());
    }

    #[test]
    fn autosave_policy_checks_interval_and_size() {
        let policy = AutosavePolicy::default();
        assert!(!policy.is_due(1_000, None, false));
        assert!(policy.is_due(1_000, None, true));
        assert!(!policy.is_due(1_000, Some(0), true));
        assert!(policy.is_due(15_000, Some(0), true));
        assert!(policy.is_due(20_000, Some(1_000), true));

        let small = AutosavePolicy {
            interval_ms: 10,
            max_snapshot_bytes: 4,
        };
        let editor = TextEditor::new("abcdef");
        let err = small
            .snapshot(&editor, None, TextEncoding::Utf8, LineEnding::Lf, 100)
            .unwrap_err();
        assert!(matches!(err, EditorError::SnapshotTooLarge { limit: 4 }));
    }

    #[test]
    fn atomic_save_as_never_overwrites_or_truncates() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("note.txt");
        let mut editor = TextEditor::new("line1\nline2\n");
        editor.insert(0, "top\n").unwrap();

        let written = editor
            .save_as(
                &target,
                SaveOptions {
                    encoding: TextEncoding::Utf8,
                    line_ending: LineEnding::CrLf,
                    overwrite: false,
                },
            )
            .unwrap();
        assert_eq!(written, b"top\r\nline1\r\nline2\r\n".len());
        assert_eq!(fs::read(&target).unwrap(), b"top\r\nline1\r\nline2\r\n");
        assert!(!editor.is_dirty());

        // No temporary files are left behind.
        let tmp_leftovers = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("tmp"))
            .count();
        assert_eq!(tmp_leftovers, 0);

        // Save As without overwrite keeps the existing file untouched.
        editor.insert(0, "changed\n").unwrap();
        let err = editor
            .save_as(&target, SaveOptions::default())
            .unwrap_err();
        assert!(matches!(err, EditorError::AlreadyExists(_)));
        assert_eq!(fs::read(&target).unwrap(), b"top\r\nline1\r\nline2\r\n");
        assert!(editor.is_dirty());

        // Overwrite replaces atomically and marks the editor clean.
        editor
            .save_as(
                &target,
                SaveOptions {
                    overwrite: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"changed\ntop\nline1\nline2\n");
        assert!(!editor.is_dirty());

        // Unmappable characters fail before touching the destination.
        editor.insert(0, "🌍").unwrap();
        let err = editor
            .save_as(
                &target,
                SaveOptions {
                    encoding: TextEncoding::Windows1252,
                    overwrite: true,
                    ..Default::default()
                },
            )
            .unwrap_err();
        assert!(matches!(
            err,
            EditorError::UnmappableCharacters {
                encoding: "Windows-1252"
            }
        ));
        assert_eq!(fs::read(&target).unwrap(), b"changed\ntop\nline1\nline2\n");
    }

    #[test]
    fn atomic_write_supports_unicode_and_overwrite_false_new_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("ünïcode.txt");
        write_file_atomic(&path, b"one", false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"one");
        let err = write_file_atomic(&path, b"two", false).unwrap_err();
        assert!(matches!(err, EditorError::AlreadyExists(_)));
        assert_eq!(fs::read(&path).unwrap(), b"one");
        write_file_atomic(&path, b"three", true).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"three");
    }
}
