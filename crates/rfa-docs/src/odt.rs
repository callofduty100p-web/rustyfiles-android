//! ODT reader: streams `content.xml` from an OpenDocument text package.
//!
//! Emits headings (`text:h`), paragraphs, list items, table rows and image
//! references. Whitespace is collapsed for XML pretty-printing tolerance.

use std::collections::VecDeque;
use std::path::Path;

use rfa_api::CancelToken;

use crate::ctx::{Ctx, basename, collapse_ws, push_sep, resolve_part_path};
use crate::error::DocsError;
use crate::types::{Block, BlockKind, DocumentKind, DocumentMeta};
use crate::xml::{XmlEvent, XmlStream, attr, local, parse_dc_meta};
use crate::zipdoc::ZipDoc;

/// ODT reader.
pub struct OdtReader {
    ctx: Ctx,
    zip: ZipDoc,
    xml: Option<XmlStream>,
    meta: DocumentMeta,
    done: bool,
    out: VecDeque<BlockKind>,
    images: Vec<BlockKind>,
    p_depth: usize,
    h_depth: usize,
    heading_level: u8,
    list_item_depth: usize,
    table_depth: usize,
    in_row: bool,
    in_cell: bool,
    cells: Vec<String>,
    cell_text: String,
    text: String,
    rows_emitted: u64,
    cells_emitted: u64,
}

impl OdtReader {
    pub(crate) fn new(path: &Path, ctx: Ctx) -> Result<Self, DocsError> {
        let mut zip = ZipDoc::open(path, &ctx)?;
        let index = zip
            .index_of("content.xml")
            .ok_or_else(|| DocsError::Malformed("odt: missing content.xml".into()))?;
        let mut meta = DocumentMeta::new(DocumentKind::Odt);
        if let Err(err) = parse_dc_meta(&mut zip, "meta.xml", &ctx, &mut meta) {
            if err.is_cancelled() {
                return Err(err);
            }
        }
        let stream = zip.open_entry(index)?;
        let xml = XmlStream::new(stream, &ctx.limits, &ctx.cancel);
        Ok(Self {
            ctx,
            zip,
            xml: Some(xml),
            meta,
            done: false,
            out: VecDeque::new(),
            images: Vec::new(),
            p_depth: 0,
            h_depth: 0,
            heading_level: 1,
            list_item_depth: 0,
            table_depth: 0,
            in_row: false,
            in_cell: false,
            cells: Vec::new(),
            cell_text: String::new(),
            text: String::new(),
            rows_emitted: 0,
            cells_emitted: 0,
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
        self.images.clear();
        self.text = String::new();
        self.cells.clear();
        self.cell_text = String::new();
        self.done = true;
    }

    fn push_current(&mut self, text: &str) -> Result<(), DocsError> {
        if self.in_cell && self.table_depth > 0 {
            self.ctx.push_text(&mut self.cell_text, text, "text_bytes")
        } else {
            self.ctx.push_text(&mut self.text, text, "text_bytes")
        }
    }

    fn flush_images(&mut self) {
        let images = std::mem::take(&mut self.images);
        self.out.extend(images);
    }

    fn start_tag(&mut self, name: &str, attrs: &[(String, String)]) -> Result<(), DocsError> {
        match local(name) {
            "h" => {
                if self.h_depth == 0 && self.p_depth == 0 {
                    self.text.clear();
                }
                if self.h_depth == 0 {
                    let level = attr(attrs, "outline-level")
                        .and_then(|v| v.trim().parse::<u8>().ok())
                        .unwrap_or(1)
                        .clamp(1, 9);
                    self.heading_level = level;
                }
                self.h_depth += 1;
            }
            "p" => {
                if self.p_depth == 0 && self.h_depth == 0 {
                    if self.table_depth > 0 && self.in_cell {
                        push_sep(&mut self.cell_text, " ");
                    } else {
                        self.text.clear();
                    }
                }
                self.p_depth += 1;
            }
            "list-item" => {
                self.list_item_depth += 1;
            }
            "table" => {
                self.table_depth += 1;
            }
            "table-row" => {
                if self.table_depth > 0 {
                    self.in_row = true;
                    self.cells.clear();
                }
            }
            "table-cell" | "covered-table-cell" => {
                if self.table_depth > 0 && self.in_row {
                    self.in_cell = true;
                    self.cell_text.clear();
                }
            }
            "s" => {
                // `<text:s text:c="N"/>` inserts N spaces (default 1).
                if self.p_depth > 0 || self.h_depth > 0 {
                    let count = attr(attrs, "c")
                        .and_then(|v| v.trim().parse::<u32>().ok())
                        .unwrap_or(1)
                        .clamp(1, 64);
                    let spaces = " ".repeat(count as usize);
                    self.push_current(&spaces)?;
                }
            }
            "tab" => {
                if self.p_depth > 0 || self.h_depth > 0 {
                    self.push_current("\t")?;
                }
            }
            "line-break" => {
                if self.p_depth > 0 || self.h_depth > 0 {
                    self.push_current("\n")?;
                }
            }
            "image" => {
                if let Some(href) = attr(attrs, "href") {
                    if let Some(resolved) = resolve_part_path("", href) {
                        if let Some(size) = self.zip.entry_size_by_name(&resolved)? {
                            self.images.push(BlockKind::ImageRef {
                                name: basename(&resolved).to_string(),
                                size,
                            });
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn end_tag(&mut self, name: &str) -> Result<(), DocsError> {
        match local(name) {
            "h" => {
                if self.h_depth > 0 {
                    self.h_depth -= 1;
                    if self.h_depth == 0 && self.p_depth == 0 {
                        let raw = std::mem::take(&mut self.text);
                        let text = collapse_ws(&raw);
                        if !text.is_empty() {
                            self.out.push_back(BlockKind::Heading {
                                level: self.heading_level.clamp(1, 6),
                                text,
                            });
                        }
                        self.flush_images();
                    }
                }
            }
            "p" => {
                if self.p_depth > 0 {
                    self.p_depth -= 1;
                    if self.p_depth == 0 && self.h_depth == 0 {
                        if self.table_depth > 0 {
                            if self.in_cell {
                                push_sep(&mut self.cell_text, " ");
                            } else {
                                self.text.clear();
                                self.images.clear();
                            }
                        } else {
                            let raw = std::mem::take(&mut self.text);
                            let text = collapse_ws(&raw);
                            if !text.is_empty() {
                                if self.list_item_depth > 0 {
                                    self.out.push_back(BlockKind::ListItem {
                                        ordered: false,
                                        level: (self.list_item_depth.min(9)) as u8,
                                        text,
                                    });
                                } else {
                                    self.out.push_back(BlockKind::Paragraph(text));
                                }
                            }
                            self.flush_images();
                        }
                    }
                }
            }
            "list-item" => {
                self.list_item_depth = self.list_item_depth.saturating_sub(1);
            }
            "table-cell" | "covered-table-cell" => {
                if self.table_depth > 0 && self.in_cell {
                    self.in_cell = false;
                    let raw = std::mem::take(&mut self.cell_text);
                    let cell = collapse_ws(&raw);
                    if self.cells.len() as u64 >= self.ctx.limits.max_columns {
                        return Err(DocsError::limit("columns", self.ctx.limits.max_columns));
                    }
                    if self.cells_emitted.saturating_add(1) > self.ctx.limits.max_cells {
                        return Err(DocsError::limit("cells", self.ctx.limits.max_cells));
                    }
                    self.cells_emitted += 1;
                    self.cells.push(cell);
                }
            }
            "table-row" => {
                if self.table_depth > 0 && self.in_row {
                    self.in_row = false;
                    let mut cells = std::mem::take(&mut self.cells);
                    while cells.last().is_some_and(|cell| cell.is_empty()) {
                        cells.pop();
                    }
                    if !cells.is_empty() {
                        if self.rows_emitted >= self.ctx.limits.max_rows {
                            return Err(DocsError::limit("rows", self.ctx.limits.max_rows));
                        }
                        self.rows_emitted += 1;
                        self.out.push_back(BlockKind::TableRow { cells });
                    }
                    self.flush_images();
                }
            }
            "table" => {
                self.table_depth = self.table_depth.saturating_sub(1);
            }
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
                if self.p_depth > 0 || self.h_depth > 0 {
                    self.push_current(&text)?;
                }
            }
        }
        Ok(())
    }

    /// Next heading, paragraph, list item, table row or image ref.
    pub fn next_block(&mut self) -> Result<Option<Block>, DocsError> {
        loop {
            self.ctx.check_cancel()?;
            if let Some(kind) = self.out.pop_front() {
                return self.ctx.emit_kind(kind);
            }
            if self.done {
                return Ok(None);
            }
            let event = match self.xml.as_mut() {
                Some(xml) => xml.next_event()?,
                None => {
                    self.done = true;
                    continue;
                }
            };
            match event {
                Some(event) => self.handle_event(event)?,
                None => {
                    while self.p_depth > 0 {
                        self.end_tag("text:p")?;
                    }
                    while self.h_depth > 0 {
                        self.end_tag("text:h")?;
                    }
                    self.xml = None;
                    self.done = true;
                }
            }
        }
    }
}
