//! Streaming CSV / TSV reader with quoted fields and embedded newlines.
//!
//! Parser state is kept in the reader, so one record (row) is produced per
//! `next_block` call without loading the file. Rows respect `max_rows`,
//! `max_cells`, `max_columns` and the per-block text budget.

use std::io::Read;

use rfa_api::CancelToken;

use crate::ctx::Ctx;
use crate::error::DocsError;
use crate::text::TextStream;
use crate::types::{Block, BlockKind, DocumentKind, DocumentMeta};

/// CSV / TSV reader.
pub struct CsvReader {
    ctx: Ctx,
    delimiter: char,
    text: Option<TextStream>,
    meta: DocumentMeta,
    field: String,
    cells: Vec<String>,
    in_quotes: bool,
    just_closed_quote: bool,
    row_started: bool,
    rows_emitted: u64,
    cells_emitted: u64,
}

impl CsvReader {
    pub(crate) fn new(
        reader: Box<dyn Read>,
        kind: DocumentKind,
        delimiter: char,
        ctx: Ctx,
    ) -> Self {
        let text = TextStream::new(reader, &ctx);
        let meta = DocumentMeta::new(kind);
        Self {
            ctx,
            delimiter,
            text: Some(text),
            meta,
            field: String::new(),
            cells: Vec::new(),
            in_quotes: false,
            just_closed_quote: false,
            row_started: false,
            rows_emitted: 0,
            cells_emitted: 0,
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
        self.field = String::new();
        self.cells = Vec::new();
    }

    fn next_char(&mut self) -> Result<Option<char>, DocsError> {
        match self.text.as_mut() {
            Some(stream) => stream.next_char(),
            None => Ok(None),
        }
    }

    fn peek_char(&mut self) -> Result<Option<char>, DocsError> {
        match self.text.as_mut() {
            Some(stream) => stream.peek_char(),
            None => Ok(None),
        }
    }

    fn push_field(&mut self, ch: char) -> Result<(), DocsError> {
        let mut buf = [0u8; 4];
        self.ctx
            .push_text(&mut self.field, ch.encode_utf8(&mut buf), "text_bytes")
    }

    fn end_field(&mut self) -> Result<(), DocsError> {
        if self.cells.len() as u64 >= self.ctx.limits.max_columns {
            return Err(DocsError::limit("columns", self.ctx.limits.max_columns));
        }
        let field = std::mem::take(&mut self.field);
        self.cells.push(field);
        self.just_closed_quote = false;
        Ok(())
    }

    fn finish_row(&mut self) -> Result<Option<BlockKind>, DocsError> {
        if self.cells.is_empty() {
            return Ok(None);
        }
        let cells = std::mem::take(&mut self.cells);
        if self.rows_emitted >= self.ctx.limits.max_rows {
            return Err(DocsError::limit("rows", self.ctx.limits.max_rows));
        }
        let count = cells.len() as u64;
        if self.cells_emitted.saturating_add(count) > self.ctx.limits.max_cells {
            return Err(DocsError::limit("cells", self.ctx.limits.max_cells));
        }
        self.cells_emitted += count;
        self.rows_emitted += 1;
        Ok(Some(BlockKind::TableRow { cells }))
    }

    /// Next row as [`BlockKind::TableRow`].
    pub fn next_block(&mut self) -> Result<Option<Block>, DocsError> {
        loop {
            self.ctx.check_cancel()?;
            if self.text.is_none() {
                return Ok(None);
            }
            let Some(ch) = self.next_char()? else {
                // End of input.
                if self.in_quotes {
                    self.text = None;
                    return Err(DocsError::Malformed(
                        "csv: unterminated quoted field".into(),
                    ));
                }
                self.text = None;
                if self.row_started || !self.field.is_empty() || !self.cells.is_empty() {
                    self.end_field()?;
                    self.row_started = false;
                    if let Some(kind) = self.finish_row()? {
                        return self.ctx.emit_kind(kind);
                    }
                }
                return Ok(None);
            };

            if self.in_quotes {
                if ch == '"' {
                    if self.peek_char()? == Some('"') {
                        let _ = self.next_char()?;
                        self.push_field('"')?;
                    } else {
                        self.in_quotes = false;
                        self.just_closed_quote = true;
                    }
                } else {
                    self.row_started = true;
                    self.push_field(ch)?;
                }
                continue;
            }

            if ch == self.delimiter {
                self.row_started = true;
                self.end_field()?;
                continue;
            }

            if ch == '\r' || ch == '\n' {
                if ch == '\r' && self.peek_char()? == Some('\n') {
                    let _ = self.next_char()?;
                }
                if self.row_started || !self.cells.is_empty() || !self.field.is_empty() {
                    self.row_started = true;
                    self.end_field()?;
                    self.row_started = false;
                    if let Some(kind) = self.finish_row()? {
                        return self.ctx.emit_kind(kind);
                    }
                }
                continue;
            }

            if ch == '"' && self.field.is_empty() && !self.just_closed_quote {
                self.row_started = true;
                self.in_quotes = true;
                self.just_closed_quote = false;
                continue;
            }

            if self.just_closed_quote {
                if ch == ' ' || ch == '\t' {
                    continue;
                }
                return Err(DocsError::Malformed(format!(
                    "csv: unexpected character {ch:?} after closing quote"
                )));
            }

            self.row_started = true;
            self.push_field(ch)?;
        }
    }
}
