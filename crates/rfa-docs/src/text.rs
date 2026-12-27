//! Incremental text decoding and the plain-text / Markdown reader.

use std::io::Read;

use encoding_rs::{CoderResult, UTF_16BE, UTF_16LE, UTF_8};
use rfa_api::CancelToken;

use crate::ctx::{Ctx, check_cancel, map_io_error};
use crate::error::DocsError;
use crate::types::{Block, BlockKind, DocumentKind, DocumentMeta};

/// Decodes a byte stream into UTF-8 incrementally (BOM-aware) and exposes
/// line- and char-oriented access without holding the whole file.
pub(crate) struct TextStream {
    reader: Box<dyn Read>,
    out: String,
    pos: usize,
    decoder: encoding_rs::Decoder,
    started: bool,
    eof: bool,
    cancel: CancelToken,
    max_line: u64,
    chunk: usize,
}

impl TextStream {
    pub(crate) fn new(reader: Box<dyn Read>, ctx: &Ctx) -> Self {
        Self {
            reader,
            out: String::new(),
            pos: 0,
            decoder: UTF_8.new_decoder_without_bom_handling(),
            started: false,
            eof: false,
            cancel: ctx.cancel.clone(),
            max_line: ctx.limits.max_buffer_bytes,
            chunk: ctx.limits.read_chunk(),
        }
    }

    fn compact(&mut self) {
        if self.pos >= self.out.len() {
            self.out.clear();
            self.pos = 0;
        } else if self.pos >= 8192 && self.pos * 2 >= self.out.len() {
            self.out.drain(..self.pos);
            self.pos = 0;
        }
    }

    fn refill(&mut self) -> Result<(), DocsError> {
        if self.eof {
            return Ok(());
        }
        check_cancel(&self.cancel)?;
        let mut buf = vec![0u8; self.chunk];
        let n = loop {
            match self.reader.read(&mut buf) {
                Ok(n) => break n,
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(err) => return Err(map_io_error(err)),
            }
        };
        if n == 0 {
            self.eof = true;
            self.decode(&[], true)?;
            return Ok(());
        }
        buf.truncate(n);
        if !self.started {
            self.started = true;
            if buf.starts_with(&[0xEF, 0xBB, 0xBF]) {
                buf.drain(..3);
                self.decoder = UTF_8.new_decoder_without_bom_handling();
            } else if buf.starts_with(&[0xFF, 0xFE]) {
                buf.drain(..2);
                self.decoder = UTF_16LE.new_decoder_without_bom_handling();
            } else if buf.starts_with(&[0xFE, 0xFF]) {
                buf.drain(..2);
                self.decoder = UTF_16BE.new_decoder_without_bom_handling();
            } else {
                self.decoder = UTF_8.new_decoder_without_bom_handling();
            }
        }
        self.decode(&buf, false)?;
        Ok(())
    }

    fn decode(&mut self, mut src: &[u8], last: bool) -> Result<(), DocsError> {
        loop {
            let need = self
                .decoder
                .max_utf8_buffer_length(src.len())
                .unwrap_or_else(|| src.len().saturating_mul(4).saturating_add(16))
                .max(16);
            self.out.reserve(need);
            let before_len = self.out.len();
            let (result, read, _had_errors) =
                self.decoder.decode_to_string(src, &mut self.out, last);
            src = &src[read..];
            if result == CoderResult::InputEmpty {
                break;
            }
            // OutputFull: capacity was reserved above; if nothing moved despite
            // that, stop to guarantee progress instead of spinning.
            if read == 0 && self.out.len() == before_len {
                if src.is_empty() {
                    break;
                }
                self.out.reserve(64);
            }
            if src.is_empty() && read == 0 {
                break;
            }
        }
        Ok(())
    }

    /// Next line without its `\n` / `\r\n` terminator.
    pub(crate) fn next_line(&mut self) -> Result<Option<String>, DocsError> {
        loop {
            check_cancel(&self.cancel)?;
            if let Some(rel) = self.out[self.pos..].find('\n') {
                let end = self.pos + rel;
                if (end - self.pos) as u64 > self.max_line {
                    return Err(DocsError::limit("line_bytes", self.max_line));
                }
                let mut line = self.out[self.pos..end].to_string();
                if line.ends_with('\r') {
                    line.pop();
                }
                self.pos = end + 1;
                self.compact();
                return Ok(Some(line));
            }
            if (self.out.len() - self.pos) as u64 > self.max_line {
                return Err(DocsError::limit("line_bytes", self.max_line));
            }
            if self.eof {
                if self.pos < self.out.len() {
                    let mut line = self.out[self.pos..].to_string();
                    if line.ends_with('\r') {
                        line.pop();
                    }
                    self.pos = self.out.len();
                    self.compact();
                    return Ok(Some(line));
                }
                return Ok(None);
            }
            self.refill()?;
        }
    }

    fn ensure_char(&mut self) -> Result<Option<char>, DocsError> {
        loop {
            check_cancel(&self.cancel)?;
            if let Some(ch) = self.out[self.pos..].chars().next() {
                return Ok(Some(ch));
            }
            self.compact();
            if self.eof {
                return Ok(None);
            }
            self.refill()?;
        }
    }

    /// Peek the next decoded character without consuming it.
    pub(crate) fn peek_char(&mut self) -> Result<Option<char>, DocsError> {
        self.ensure_char()
    }

    /// Consume and return the next decoded character.
    pub(crate) fn next_char(&mut self) -> Result<Option<char>, DocsError> {
        match self.ensure_char()? {
            Some(ch) => {
                self.pos += ch.len_utf8();
                Ok(Some(ch))
            }
            None => Ok(None),
        }
    }
}

/// Plain text and Markdown reader (one block per non-empty line).
pub struct PlainTextReader {
    ctx: Ctx,
    kind: DocumentKind,
    text: Option<TextStream>,
    meta: DocumentMeta,
}

impl PlainTextReader {
    pub(crate) fn new(reader: Box<dyn Read>, kind: DocumentKind, ctx: Ctx) -> Self {
        let text = TextStream::new(reader, &ctx);
        let meta = DocumentMeta::new(kind);
        Self {
            ctx,
            kind,
            text: Some(text),
            meta,
        }
    }

    /// Document metadata.
    pub fn meta(&self) -> &DocumentMeta {
        &self.meta
    }

    /// Shared cancellation token.
    pub fn cancel_token(&self) -> &CancelToken {
        &self.ctx.cancel
    }

    /// Number of blocks emitted so far.
    pub fn blocks_emitted(&self) -> usize {
        self.ctx.blocks
    }

    /// Drop buffers and stop reading.
    pub fn release(&mut self) {
        self.text = None;
    }

    /// Next paragraph-like block.
    pub fn next_block(&mut self) -> Result<Option<Block>, DocsError> {
        loop {
            self.ctx.check_cancel()?;
            let next_line = match self.text.as_mut() {
                Some(stream) => stream.next_line()?,
                None => return Ok(None),
            };
            let Some(line) = next_line else {
                self.text = None;
                return Ok(None);
            };
            if line.trim().is_empty() {
                continue;
            }
            let kind = if self.kind == DocumentKind::Markdown {
                markdown_block(&line)
            } else {
                BlockKind::Paragraph(line)
            };
            return self.ctx.emit_kind(kind);
        }
    }
}

/// Map one Markdown line to a heading / list item / paragraph.
fn markdown_block(line: &str) -> BlockKind {
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();
    let hashes = trimmed.chars().take_while(|&ch| ch == '#').count();
    if (1..=6).contains(&hashes) {
        let rest = &trimmed[hashes..];
        if rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t') {
            return BlockKind::Heading {
                level: hashes as u8,
                text: rest.trim().to_string(),
            };
        }
    }
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = trimmed.strip_prefix(marker) {
            let level = ((indent / 2).min(8) + 1) as u8;
            return BlockKind::ListItem {
                ordered: false,
                level,
                text: rest.trim().to_string(),
            };
        }
    }
    let digits = trimmed.chars().take_while(|ch| ch.is_ascii_digit()).count();
    if (1..=9).contains(&digits) {
        let rest = &trimmed[digits..];
        if let Some(text) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            let level = ((indent / 2).min(8) + 1) as u8;
            return BlockKind::ListItem {
                ordered: true,
                level,
                text: text.trim().to_string(),
            };
        }
    }
    BlockKind::Paragraph(line.to_string())
}
