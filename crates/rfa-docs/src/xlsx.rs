//! XLSX reader: streams sheet XML row by row.
//!
//! `xl/workbook.xml` + `xl/_rels/workbook.xml.rels` give the ordered sheet
//! list; `xl/sharedStrings.xml` is loaded lazily (bounded by
//! `max_shared_bytes`) when the first sheet is opened. Cells accept shared
//! strings (`t="s"`), inline strings (`t="inlineStr"`), booleans (`t="b"`)
//! and raw values (`<v>`). Formulas are ignored; their cached value in `<v>`
//! is shown.

use std::collections::VecDeque;
use std::path::Path;

use rfa_api::CancelToken;

use crate::ctx::{Ctx, resolve_part_path};
use crate::error::DocsError;
use crate::types::{Block, BlockKind, DocumentKind, DocumentMeta};
use crate::xml::{XmlEvent, XmlStream, attr, attr_exact, local, parse_dc_meta};
use crate::zipdoc::{ZipDoc, load_rels};

struct SheetRef {
    name: String,
    path: String,
}

/// XLSX reader.
pub struct XlsxReader {
    ctx: Ctx,
    zip: ZipDoc,
    meta: DocumentMeta,
    sheets: Vec<SheetRef>,
    shared: Vec<String>,
    shared_loaded: bool,
    sheet_idx: usize,
    xml: Option<XmlStream>,
    out: VecDeque<BlockKind>,
    done: bool,
    rows_emitted: u64,
    total_cells: u64,
    in_row: bool,
    has_cell: bool,
    cells: Vec<String>,
    next_col: usize,
    cur_col: usize,
    cur_type: Option<String>,
    cur_value: String,
    cur_inline: String,
    in_value: bool,
    in_inline_t: bool,
}

impl XlsxReader {
    pub(crate) fn new(path: &Path, ctx: Ctx) -> Result<Self, DocsError> {
        let mut zip = ZipDoc::open(path, &ctx)?;
        let mut meta = DocumentMeta::new(DocumentKind::Xlsx);
        if let Err(err) = parse_dc_meta(&mut zip, "docProps/core.xml", &ctx, &mut meta) {
            if err.is_cancelled() {
                return Err(err);
            }
        }
        let sheet_entries = parse_workbook(&mut zip, &ctx)?;
        if sheet_entries.is_empty() {
            return Err(DocsError::Malformed("xlsx: workbook has no sheets".into()));
        }
        let rels = load_rels(&mut zip, "xl/_rels/workbook.xml.rels", &ctx)?;
        let mut sheets = Vec::with_capacity(sheet_entries.len());
        for (i, (name, rid)) in sheet_entries.into_iter().enumerate() {
            let resolved = rels
                .get(&rid)
                .and_then(|target| resolve_part_path("xl", target))
                .or_else(|| {
                    let fallback = format!("xl/worksheets/sheet{}.xml", i + 1);
                    if zip.has_entry(&fallback) {
                        Some(fallback)
                    } else {
                        None
                    }
                })
                .ok_or_else(|| {
                    DocsError::Malformed(format!("xlsx: cannot resolve worksheet '{name}'"))
                })?;
            if !zip.has_entry(&resolved) {
                return Err(DocsError::Malformed(format!(
                    "xlsx: missing worksheet part '{resolved}'"
                )));
            }
            meta.sheets.push(name.clone());
            sheets.push(SheetRef {
                name,
                path: resolved,
            });
        }
        Ok(Self {
            ctx,
            zip,
            meta,
            sheets,
            shared: Vec::new(),
            shared_loaded: false,
            sheet_idx: 0,
            xml: None,
            out: VecDeque::new(),
            done: false,
            rows_emitted: 0,
            total_cells: 0,
            in_row: false,
            has_cell: false,
            cells: Vec::new(),
            next_col: 0,
            cur_col: 0,
            cur_type: None,
            cur_value: String::new(),
            cur_inline: String::new(),
            in_value: false,
            in_inline_t: false,
        })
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
        self.xml = None;
        self.out.clear();
        self.shared.clear();
        self.shared.shrink_to_fit();
        self.cells.clear();
        self.cur_value.clear();
        self.cur_inline.clear();
        self.done = true;
    }

    fn load_shared(&mut self) -> Result<(), DocsError> {
        let Some(stream) = self.zip.open_entry_by_name("xl/sharedStrings.xml")? else {
            return Ok(());
        };
        let mut xml = XmlStream::new(stream, &self.ctx.limits, &self.ctx.cancel);
        let mut total_bytes: u64 = 0;
        let mut current: Option<String> = None;
        let mut in_t = false;
        let mut in_rph = 0usize;
        loop {
            self.ctx.check_cancel()?;
            let Some(event) = xml.next_event()? else {
                break;
            };
            match event {
                XmlEvent::Start { name, .. } => match local(&name) {
                    "si" => current = Some(String::new()),
                    "t" => in_t = true,
                    "rPh" => in_rph += 1,
                    _ => {}
                },
                XmlEvent::End { name } => match local(&name) {
                    "si" => {
                        if let Some(text) = current.take() {
                            total_bytes = total_bytes.saturating_add(text.len() as u64 + 24);
                            if total_bytes > self.ctx.limits.max_shared_bytes {
                                return Err(DocsError::limit(
                                    "shared_bytes",
                                    self.ctx.limits.max_shared_bytes,
                                ));
                            }
                            if self.shared.len() as u64 >= self.ctx.limits.max_cells {
                                return Err(DocsError::limit(
                                    "cells",
                                    self.ctx.limits.max_cells,
                                ));
                            }
                            self.shared.push(text);
                        }
                    }
                    "t" => in_t = false,
                    "rPh" => in_rph = in_rph.saturating_sub(1),
                    _ => {}
                },
                XmlEvent::Text(text) => {
                    if in_t && in_rph == 0 {
                        if let Some(current) = current.as_mut() {
                            self.ctx.push_text(current, &text, "text_bytes")?;
                        }
                    }
                }
                XmlEvent::Empty { .. } => {}
            }
        }
        Ok(())
    }

    fn open_sheet(&mut self) -> Result<bool, DocsError> {
        if self.sheet_idx >= self.sheets.len() {
            return Ok(false);
        }
        let index = self.sheet_idx;
        let name = self.sheets[index].name.clone();
        let path = self.sheets[index].path.clone();
        let Some(stream) = self.zip.open_entry_by_name(&path)? else {
            return Err(DocsError::Malformed(format!(
                "xlsx: missing worksheet part '{path}'"
            )));
        };
        self.xml = Some(XmlStream::new(stream, &self.ctx.limits, &self.ctx.cancel));
        self.rows_emitted = 0;
        self.in_row = false;
        self.has_cell = false;
        self.in_value = false;
        self.in_inline_t = false;
        self.cells.clear();
        self.cur_value.clear();
        self.cur_inline.clear();
        self.out.push_back(BlockKind::SheetStart { index, name });
        Ok(true)
    }

    fn finish_cell(&mut self) -> Result<(), DocsError> {
        if !self.has_cell {
            return Ok(());
        }
        self.has_cell = false;
        self.in_value = false;
        self.in_inline_t = false;
        let value = match self.cur_type.as_deref() {
            Some("s") => {
                let trimmed = self.cur_value.trim();
                if trimmed.is_empty() {
                    String::new()
                } else {
                    let index = trimmed.parse::<usize>().map_err(|_| {
                        DocsError::Malformed(format!("xlsx: invalid shared string index '{trimmed}'"))
                    })?;
                    self.shared.get(index).cloned().ok_or_else(|| {
                        DocsError::Malformed(format!(
                            "xlsx: shared string index {index} out of range"
                        ))
                    })?
                }
            }
            Some("inlineStr") => self.cur_inline.trim().to_string(),
            Some("b") => match self.cur_value.trim() {
                "1" | "true" | "TRUE" => "TRUE".to_string(),
                "0" | "false" | "FALSE" => "FALSE".to_string(),
                other => other.to_string(),
            },
            _ => self.cur_value.trim().to_string(),
        };
        let col = self.cur_col;
        if self.cells.len() < col {
            let pad = col - self.cells.len();
            if (self.cells.len() as u64).saturating_add(pad as u64)
                > self.ctx.limits.max_columns
            {
                return Err(DocsError::limit("columns", self.ctx.limits.max_columns));
            }
            self.cells.resize(col, String::new());
        }
        if self.cells.len() == col {
            self.cells.push(value);
        } else {
            self.cells[col] = value;
        }
        self.next_col = col.saturating_add(1);
        self.cur_value.clear();
        self.cur_inline.clear();
        self.cur_type = None;
        Ok(())
    }

    fn finish_row(&mut self) -> Result<(), DocsError> {
        if !self.in_row {
            return Ok(());
        }
        self.finish_cell()?;
        self.in_row = false;
        let mut cells = std::mem::take(&mut self.cells);
        while cells.last().is_some_and(|cell| cell.is_empty()) {
            cells.pop();
        }
        if !cells.is_empty() {
            if self.rows_emitted >= self.ctx.limits.max_rows {
                return Err(DocsError::limit("rows", self.ctx.limits.max_rows));
            }
            let count = cells.len() as u64;
            if self.total_cells.saturating_add(count) > self.ctx.limits.max_cells {
                return Err(DocsError::limit("cells", self.ctx.limits.max_cells));
            }
            self.rows_emitted += 1;
            self.total_cells += count;
            self.out.push_back(BlockKind::TableRow { cells });
        }
        Ok(())
    }

    fn start_tag(&mut self, name: &str, attrs: &[(String, String)]) -> Result<(), DocsError> {
        match local(name) {
            "row" => {
                if !self.in_row {
                    self.in_row = true;
                    self.has_cell = false;
                    self.cells.clear();
                    self.next_col = 0;
                    self.cur_col = 0;
                }
            }
            "c" => {
                if self.in_row {
                    self.has_cell = true;
                    self.cur_type = attr(attrs, "t").map(|t| t.to_string());
                    self.cur_value.clear();
                    self.cur_inline.clear();
                    self.in_value = false;
                    self.in_inline_t = false;
                    let col = attr(attrs, "r")
                        .and_then(col_from_ref)
                        .unwrap_or(self.next_col);
                    if col as u64 >= self.ctx.limits.max_columns {
                        return Err(DocsError::limit("columns", self.ctx.limits.max_columns));
                    }
                    self.cur_col = col;
                }
            }
            "v" => {
                if self.has_cell {
                    self.in_value = true;
                }
            }
            "t" => {
                if self.has_cell {
                    self.in_inline_t = true;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn end_tag(&mut self, name: &str) -> Result<(), DocsError> {
        match local(name) {
            "v" => self.in_value = false,
            "t" => self.in_inline_t = false,
            "c" => self.finish_cell()?,
            "row" => self.finish_row()?,
            _ => {}
        }
        Ok(())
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
                if self.has_cell {
                    if self.in_value {
                        self.ctx.push_text(&mut self.cur_value, &text, "text_bytes")?;
                    } else if self.in_inline_t {
                        self.ctx
                            .push_text(&mut self.cur_inline, &text, "text_bytes")?;
                    }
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
            if self.done {
                return Ok(None);
            }
            if !self.shared_loaded {
                self.shared_loaded = true;
                self.load_shared()?;
            }
            if self.xml.is_none() && !self.open_sheet()? {
                self.done = true;
                return Ok(None);
            }
            let event = match self.xml.as_mut() {
                Some(xml) => xml.next_event()?,
                None => None,
            };
            match event {
                Some(event) => self.handle_event(event)?,
                None => {
                    self.finish_row()?;
                    self.xml = None;
                    self.sheet_idx += 1;
                }
            }
        }
    }
}

fn parse_workbook(zip: &mut ZipDoc, ctx: &Ctx) -> Result<Vec<(String, String)>, DocsError> {
    let Some(stream) = zip.open_entry_by_name("xl/workbook.xml")? else {
        return Err(DocsError::Malformed("xlsx: missing xl/workbook.xml".into()));
    };
    let mut xml = XmlStream::new(stream, &ctx.limits, &ctx.cancel);
    let mut sheets = Vec::new();
    loop {
        ctx.check_cancel()?;
        let Some(event) = xml.next_event()? else {
            break;
        };
        if let XmlEvent::Start { name, attrs } | XmlEvent::Empty { name, attrs } = event {
            if local(&name) == "sheet" {
                if sheets.len() as u64 >= ctx.limits.max_entries {
                    return Err(DocsError::limit("entries", ctx.limits.max_entries));
                }
                let sheet_name = attr(&attrs, "name").unwrap_or("").to_string();
                let rid = attr_exact(&attrs, "r:id")
                    .or_else(|| attr(&attrs, "id"))
                    .unwrap_or("")
                    .to_string();
                sheets.push((sheet_name, rid));
            }
        }
    }
    Ok(sheets)
}

/// Convert an A1-style cell reference to a zero-based column index.
fn col_from_ref(reference: &str) -> Option<usize> {
    let mut col: usize = 0;
    let mut saw_letter = false;
    for ch in reference.chars() {
        if ch.is_ascii_alphabetic() {
            saw_letter = true;
            let digit = ch.to_ascii_uppercase() as u8 - b'A' + 1;
            col = col
                .saturating_mul(26)
                .saturating_add(digit as usize);
            if col > 100_000 {
                return Some(col);
            }
        } else {
            break;
        }
    }
    if saw_letter {
        Some(col.saturating_sub(1))
    } else {
        None
    }
}

