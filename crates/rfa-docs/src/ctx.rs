//! Per-document streaming context: limits, cancellation, byte budget and
//! the bounded reader wrapper used by every format.

use std::io::{self, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rfa_api::CancelToken;

use crate::error::DocsError;
use crate::limits::DocumentLimits;
use crate::types::{Block, BlockKind};

/// Cheap cancellation check.
pub(crate) fn check_cancel(cancel: &CancelToken) -> Result<(), DocsError> {
    if cancel.is_cancelled() {
        Err(DocsError::Cancelled)
    } else {
        Ok(())
    }
}

/// Shared byte budget across every reader created for one open document.
#[derive(Debug, Clone)]
pub(crate) struct ReadBudget {
    total: Arc<AtomicU64>,
    max_total: u64,
}

impl ReadBudget {
    pub(crate) fn new(max_total: u64) -> Self {
        Self {
            total: Arc::new(AtomicU64::new(0)),
            max_total,
        }
    }

    pub(crate) fn charge(&self, n: u64) -> Result<(), DocsError> {
        if n == 0 {
            return Ok(());
        }
        let prev = self.total.fetch_add(n, Ordering::Relaxed);
        if prev.saturating_add(n) > self.max_total {
            return Err(DocsError::limit("total_bytes", self.max_total));
        }
        Ok(())
    }

    #[allow(dead_code)]
    pub(crate) fn used(&self) -> u64 {
        self.total.load(Ordering::Relaxed)
    }
}

/// Context cloned into each format reader.
#[derive(Debug, Clone)]
pub(crate) struct Ctx {
    pub limits: DocumentLimits,
    pub cancel: CancelToken,
    pub budget: ReadBudget,
    pub blocks: usize,
}

impl Ctx {
    pub(crate) fn new(limits: DocumentLimits, cancel: &CancelToken) -> Self {
        let budget = ReadBudget::new(limits.max_total_bytes);
        Self {
            limits,
            cancel: cancel.clone(),
            budget,
            blocks: 0,
        }
    }

    pub(crate) fn check_cancel(&self) -> Result<(), DocsError> {
        check_cancel(&self.cancel)
    }

    /// Emit one block, enforcing the block budget.
    pub(crate) fn emit(&mut self, block: Block) -> Result<Option<Block>, DocsError> {
        self.check_cancel()?;
        if self.blocks as u64 >= self.limits.max_blocks {
            return Err(DocsError::limit("blocks", self.limits.max_blocks));
        }
        self.blocks += 1;
        Ok(Some(block))
    }

    /// Emit one block kind, enforcing the block budget.
    pub(crate) fn emit_kind(&mut self, kind: BlockKind) -> Result<Option<Block>, DocsError> {
        self.emit(Block::new(kind))
    }

    /// Append text to a per-block buffer, bounded by `max_buffer_bytes`.
    pub(crate) fn push_text(
        &self,
        dst: &mut String,
        text: &str,
        what: &'static str,
    ) -> Result<(), DocsError> {
        let new_len = (dst.len() as u64).saturating_add(text.len() as u64);
        if new_len > self.limits.max_buffer_bytes {
            return Err(DocsError::limit(what, self.limits.max_buffer_bytes));
        }
        dst.push_str(text);
        Ok(())
    }

    /// Wrap a reader with a byte limit, cancellation checks and budget
    /// accounting.
    pub(crate) fn limited<R: Read>(
        &self,
        inner: R,
        limit: u64,
        what: &'static str,
    ) -> LimitedRead<R> {
        LimitedRead::new(
            inner,
            limit,
            self.cancel.clone(),
            Some(self.budget.clone()),
            what,
        )
    }
}

/// A `Read` adapter that checks cancellation on every call, enforces a
/// per-stream byte limit, and charges a shared total budget.
pub(crate) struct LimitedRead<R> {
    inner: R,
    remaining: u64,
    limit: u64,
    cancel: CancelToken,
    budget: Option<ReadBudget>,
    what: &'static str,
}

impl<R: Read> LimitedRead<R> {
    pub(crate) fn new(
        inner: R,
        limit: u64,
        cancel: CancelToken,
        budget: Option<ReadBudget>,
        what: &'static str,
    ) -> Self {
        Self {
            inner,
            remaining: limit,
            limit,
            cancel,
            budget,
            what,
        }
    }
}

impl<R: Read> Read for LimitedRead<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.is_cancelled() {
            return Err(io::Error::new(io::ErrorKind::Other, DocsError::Cancelled));
        }
        if buf.is_empty() {
            return Ok(0);
        }
        if self.remaining == 0 {
            // Distinguish clean EOF from exceeding the limit.
            let mut probe = [0u8; 1];
            let n = self.inner.read(&mut probe)?;
            if n == 0 {
                return Ok(0);
            }
            return Err(io::Error::new(
                io::ErrorKind::Other,
                DocsError::limit(self.what, self.limit),
            ));
        }
        let max = (buf.len() as u64).min(self.remaining) as usize;
        let n = self.inner.read(&mut buf[..max])?;
        if n > 0 {
            self.remaining -= n as u64;
            if let Some(budget) = &self.budget {
                if let Err(err) = budget.charge(n as u64) {
                    return Err(io::Error::new(io::ErrorKind::Other, err));
                }
            }
        }
        Ok(n)
    }
}

/// Convert an `io::Error` coming out of a stream back into the precise
/// [`DocsError`] when it wraps one (cancel/limit), otherwise wrap the message.
pub(crate) fn map_io_error(error: io::Error) -> DocsError {
    if let Some(inner) = error.get_ref() {
        if let Some(docs) = inner.downcast_ref::<DocsError>() {
            return docs.clone();
        }
    }
    match error.kind() {
        io::ErrorKind::NotFound => DocsError::NotFound,
        io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof => {
            DocsError::Malformed(error.to_string())
        }
        _ => DocsError::Io(error.to_string()),
    }
}

/// Collapse every whitespace run to one ASCII space and trim (used for XML
/// formats where pretty-printed indentation is not content).
pub(crate) fn collapse_ws(input: &str) -> String {
    let mut out = String::with_capacity(input.len().min(1024));
    let mut pending_space = false;
    for ch in input.chars() {
        if ch.is_whitespace() {
            if !out.is_empty() {
                pending_space = true;
            }
        } else {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            out.push(ch);
        }
    }
    out
}

/// Append a separator space to a cell buffer when needed (for XML cell/paragraph
/// concatenation before [`collapse_ws`]).
pub(crate) fn push_sep(dst: &mut String, sep: &str) {
    if !dst.is_empty() && !dst.ends_with(|c: char| c.is_whitespace()) {
        dst.push_str(sep);
    }
}

/// Normalise a package-internal path relative to `base_dir`, resolving `.`/`..`
/// without ever escaping the archive root. Returns `None` for external URLs
/// or paths that would escape the root.
pub(crate) fn resolve_part_path(base_dir: &str, target: &str) -> Option<String> {
    let mut t = target.trim();
    if let Some(i) = t.find('#') {
        t = &t[..i];
    }
    if let Some(i) = t.find('?') {
        t = &t[..i];
    }
    if t.is_empty() {
        return None;
    }
    let lower = t.to_ascii_lowercase();
    if lower.contains("://")
        || lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("mailto:")
        || lower.starts_with("data:")
        || lower.starts_with("javascript:")
    {
        return None;
    }
    let decoded = percent_decode(t);
    let mut parts: Vec<String> = Vec::new();
    let effective_base = if decoded.starts_with('/') {
        ""
    } else {
        base_dir
    };
    for seg in effective_base.split('/') {
        if !seg.is_empty() && seg != "." {
            parts.push(seg.to_string());
        }
    }
    for seg in decoded.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other.to_string()),
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("/"))
}

/// Directory part of a package path (`""` when at the root).
pub(crate) fn dirname(path: &str) -> &str {
    match path.rfind('/') {
        Some(idx) => &path[..idx],
        None => "",
    }
}

/// Final path component.
pub(crate) fn basename(path: &str) -> &str {
    match path.rfind('/') {
        Some(idx) => &path[idx + 1..],
        None => path,
    }
}

/// Percent-decode `%XX` escapes (lossy UTF-8 for malformed input).
pub(crate) fn percent_decode(input: &str) -> String {
    if !input.contains('%') {
        return input.to_string();
    }
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
