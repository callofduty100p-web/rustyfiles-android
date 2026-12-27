//! ODS reader: streams `content.xml` tables from an OpenDocument spreadsheet.
//!
//! Handles repeated rows/columns without expanding huge runs of empty cells.
//! Cell text comes from `text:p` inside a cell; when empty, the typed value
//! attributes (`office:value`, `office:date-value`, `office:boolean-value`,
//! ...) are used. Non-empty repeated rows are emitted lazily one block per
//! `next_block` call.

use std::collections::VecDeque;
use std::path::Path;

use rfa_api::CancelToken;

use crate::ctx::{Ctx, collapse_ws, push_sep};
use crate::error::DocsError;
use crate::types::{Block, BlockKind, DocumentKind, DocumentMeta};
use crate::xml::{XmlEvent, XmlStream, attr, local, parse_dc_meta};
use crate::zipdoc::ZipDoc;

/// ODS reader.
pub struct OdsReader {
    ctx: Ctx,
    _zip: ZipDoc,
    xml: Option<XmlStream>,
    meta: DocumentMeta,
    done: bool,
    out: VecDeque<BlockKind>,
    sheet_index: usize,
    table_depth: usize,
    in_row: bool,
    in_cell: bool,
    cells: Vec<String>,
    pending_empty: usize,
    cell_text: String,
    cell_repeat: usize,
    cell_attr_value: Option<String>,
    row_repeat: usize,
    rows_emitted: u64,
    cells_emitted: u64,
    repeat_cells: Vec<String>,
    repeat_remaining: usize,
}

impl OdsReader {
    pub(crate) fn new(path: &Path, ctx: Ctx) -> Result<Self, DocsError> {
        let mut zip = ZipDoc::open(path, &ctx)?;
        let index = zip
            .index_of("content.xml")
            .ok_or_else(|| DocsError::Malformed("ods: missing content.xml".into()))?;
        let mut meta = DocumentMeta::new(DocumentKind::Ods);
        if let Err(err) = parse_dc_meta(&mut zip, "meta.xml", &ctx, &mut meta) {
            if err.is_cancelled() {
                return Err(err);
            }
        }
        let stream = zip.open_entry(index)?;
        let xml = XmlStream::new(stream, &ctx.limits, &ctx.cancel);
        Ok(Self {
            ctx,
            _zip: zip,
            xml: Some(xml),
            meta,
            done: false,
            out: VecDeque::new(),
            sheet_index: 0,
            table_depth: 0,
            in_row: false,
            in_cell: false,
            cells: Vec::new(),
            pending_empty: 0,
            cell_text: String::new(),
            cell_repeat: 1,
            cell_attr_value: None,
            row_repeat: 1,
            rows_emitted: 0,
            cells_emitted: 0,
            repeat_cells: Vec::new(),
            repeat_remaining: 0,
        })
    }

    /// Document metadata (`sheets` grows as sheet starts are reached).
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
        self.xml = None;
        self.out.clear();
        self.cells.clear();
        self.cell_text.clear();
        self.repeat_cells.clear();
        self.repeat_remaining = 0;
        self.done = true;
    }

    fn start_tag(&mut self, name: &str, attrs: &[(String, String)]) -> Result<(), DocsError> {
        match local(name) {
            "table" => {
                self.table_depth += 1;
                if self.table_depth == 1 {
                    let index = self.sheet_index;
                    let sheet_name = attr(attrs, "name")
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("Sheet{}", index + 1));
                    self.meta.sheets.push(sheet_name.clone());
                    self.sheet_index += 1;
                    self.rows_emitted = 0;
                    self.out.push_back(BlockKind::SheetStart {
                        index,
                        name: sheet_name,
                    });
                }
            }
            "table-row" => {
                if self.table_depth == 1 && !self.in_row {
                    self.in_row = true;
                    self.cells.clear();
                    self.pending_empty = 0;
                    self.row_repeat = parse_repeat(attr(attrs, "number-rows-repeated"));
                    self.cell_attr_value = None;
                }
            }
            "table-cell" | "covered-table-cell" => {
                if self.table_depth == 1 && self.in_row {
                    self.in_cell = true;
                    self.cell_text.clear();
                    self.cell_repeat = parse_repeat(attr(attrs, "number-columns-repeated"));
                    let typed = attr(attrs, "value")
                        .or_else(|| attr(attrs, "date-value"))
                        .or_else(|| attr(attrs, "time-value"))
                        .or_else(|| attr(attrs, "boolean-value"))
                        .or_else(|| attr(attrs, "string-value"));
                    self.cell_attr_value = typed.map(|v| v.to_string());
                }
            }
            "p" => {
                if self.in_cell {
                    push_sep(&mut self.cell_text, " ");
                }
            }
            "s" => {
                if self.in_cell {
                    let count = attr(attrs, "c")
                        .and_then(|v| v.trim().parse::<u32>().ok())
                        .unwrap_or(1)
                        .clamp(1, 64);
                    let spaces = " ".repeat(count as usize);
                    self.ctx
                        .push_text(&mut self.cell_text, &spaces, "text_bytes")?;
                }
            }
            "tab" => {
                if self.in_cell {
                    self.ctx
                        .push_text(&mut self.cell_text, "\t", "text_bytes")?;
                }
            }
            "line-break" => {
                if self.in_cell {
                    self.ctx
                        .push_text(&mut self.cell_text, "\n", "text_bytes")?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn end_tag(&mut self, name: &str) -> Result<(), DocsError> {
        match local(name) {
            "table-cell" | "covered-table-cell" => self.finish_cell()?,
            "table-row" => self.finish_row()?,
            "table" => {
                if self.table_depth > 0 {
                    if self.table_depth == 1 {
                        self.finish_row()?;
                    }
                    self.table_depth -= 1;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn finish_cell(&mut self) -> Result<(), DocsError> {
        if !self.in_cell {
            return Ok(());
        }
        self.in_cell = false;
        let text = collapse_ws(&std::mem::take(&mut self.cell_text));
        let value = if !text.is_empty() {
            text
        } else {
            self.cell_attr_value.take().unwrap_or_default()
        };
        self.cell_attr_value = None;
        let repeat = self.cell_repeat.max(1);
        self.cell_repeat = 1;
        if value.is_empty() {
            self.pending_empty = self.pending_empty.saturating_add(repeat).min(1_000_000);
            return Ok(());
        }
        let start = self.cells.len().saturating_add(self.pending_empty);
        let end = start.saturating_add(repeat);
        if end as u64 > self.ctx.limits.max_columns {
            return Err(DocsError::limit("columns", self.ctx.limits.max_columns));
        }
        if self.cells.len() < start {
            self.cells.resize(start, String::new());
        }
        for _ in 0..repeat {
            self.cells.push(value.clone());
        }
        self.pending_empty = 0;
        Ok(())
    }

    fn finish_row(&mut self) -> Result<(), DocsError> {
        if !self.in_row {
            return Ok(());
        }
        self.finish_cell()?;
        self.in_row = false;
        self.pending_empty = 0;
        let cells = std::mem::take(&mut self.cells);
        let repeat = self.row_repeat.max(1);
        self.row_repeat = 1;
        if cells.is_empty() {
            return Ok(());
        }
        self.repeat_cells = cells;
        self.repeat_remaining = repeat;
        Ok(())
    }

    fn emit_next_repeat(&mut self) -> Result<bool, DocsError> {
        if self.repeat_remaining == 0 || self.repeat_cells.is_empty() {
            return Ok(false);
        }
        if self.rows_emitted >= self.ctx.limits.max_rows {
            return Err(DocsError::limit("rows", self.ctx.limits.max_rows));
        }
        let count = self.repeat_cells.len() as u64;
        if self.cells_emitted.saturating_add(count) > self.ctx.limits.max_cells {
            return Err(DocsError::limit("cells", self.ctx.limits.max_cells));
        }
        self.rows_emitted += 1;
        self.cells_emitted += count;
        self.repeat_remaining -= 1;
        let cells = if self.repeat_remaining == 0 {
            std::mem::take(&mut self.repeat_cells)
        } else {
            self.repeat_cells.clone()
        };
        self.out.push_back(BlockKind::TableRow { cells });
        Ok(true)
    }

    fn handle_event(&mut self, event: XmlEvent) -> Result<(), DocsError> {
        match event {
            XmlEvent::Start { name, attrs } => self.start_tag(&name, &attrs)?,
            XmlEvent::Empty { name, attrs } => {
                self.start_tag(&name, &attrs)?;
                self.end_tag(&name)?;
            }
            XmlEvent::End { name } => self.end_tag(&name)?,
            XmlEvent::Text(text) => {
                if self.in_cell {
                    self.ctx
                        .push_text(&mut self.cell_text, &text, "text_bytes")?;
                }
            }
        }
        Ok(())
    }

    /// Next sheet start / table row marker.
    pub fn next_block(&mut self) -> Result<Option<Block>, DocsError> {
        loop {
            self.ctx.check_cancel()?;
            if let Some(kind) = self.out.pop_front() {
                return self.ctx.emit_kind(kind);
            }
            if self.emit_next_repeat()? {
                continue;
            }
            if self.done {
                return Ok(None);
            }
            let Some(xml) = self.xml.as_mut() else {
                self.done = true;
                continue;
            };
            let event = xml.next_event()?;
            match event {
                Some(event) => self.handle_event(event)?,
                None => {
                    self.finish_row()?;
                    self.emit_next_repeat()?;
                    self.xml = None;
                    self.done = true;
                }
            }
        }
    }
}

fn parse_repeat(value: Option<&str>) -> usize {
    value
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(|v| v.clamp(1, 1_000_000) as usize)
        .unwrap_or(1)
}
