//! DOCX reader: streams `word/document.xml` and emits paragraphs, headings,
//! list items, table rows and image references.
//!
//! Metadata comes from `docProps/core.xml`; image targets from
//! `word/_rels/document.xml.rels` plus ZIP directory sizes. Formatting (bold,
//! italic, underline, font sizes) is not represented in `BlockKind` yet.

use std::collections::{HashMap, VecDeque};
use std::path::Path;

use rfa_api::CancelToken;

use crate::ctx::{Ctx, basename, collapse_ws, push_sep, resolve_part_path};
use crate::error::DocsError;
use crate::types::{Block, BlockKind, DocumentKind, DocumentMeta};
use crate::xml::{XmlEvent, XmlStream, attr, local, parse_dc_meta};
use crate::zipdoc::{ZipDoc, load_rels};

/// DOCX reader.
pub struct DocxReader {
    ctx: Ctx,
    zip: ZipDoc,
    xml: Option<XmlStream>,
    meta: DocumentMeta,
    done: bool,
    out: VecDeque<BlockKind>,
    // Paragraph state.
    p_depth: usize,
    t_depth: usize,
    text: String,
    heading: Option<u8>,
    outline: Option<u8>,
    is_list: bool,
    images: Vec<BlockKind>,
    // Table state.
    table_depth: usize,
    in_row: bool,
    in_cell: bool,
    cells: Vec<String>,
    cell_text: String,
    cells_emitted: u64,
    rows_emitted: u64,
    rels: HashMap<String, String>,
}

impl DocxReader {
    pub(crate) fn new(path: &Path, ctx: Ctx) -> Result<Self, DocsError> {
        let mut zip = ZipDoc::open(path, &ctx)?;
        let doc_index = zip
            .index_of("word/document.xml")
            .ok_or_else(|| DocsError::Malformed("docx: missing word/document.xml".into()))?;
        let mut meta = DocumentMeta::new(DocumentKind::Docx);
        if let Err(err) = parse_dc_meta(&mut zip, "docProps/core.xml", &ctx, &mut meta) {
            if err.is_cancelled() {
                return Err(err);
            }
        }
        let rels = load_rels(&mut zip, "word/_rels/document.xml.rels", &ctx)?;
        let stream = zip.open_entry(doc_index)?;
        let xml = XmlStream::new(stream, &ctx.limits, &ctx.cancel);
        Ok(Self {
            ctx,
            zip,
            xml: Some(xml),
            meta,
            done: false,
            out: VecDeque::new(),
            p_depth: 0,
            t_depth: 0,
            text: String::new(),
            heading: None,
            outline: None,
            is_list: false,
            images: Vec::new(),
            table_depth: 0,
            in_row: false,
            in_cell: false,
            cells: Vec::new(),
            cell_text: String::new(),
            cells_emitted: 0,
            rows_emitted: 0,
            rels,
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
        self.text = String::new();
        self.images.clear();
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

    fn image_for_rel(&mut self, rel_id: &str) -> Result<Option<BlockKind>, DocsError> {
        let Some(target) = self.rels.get(rel_id).cloned() else {
            return Ok(None);
        };
        let Some(resolved) = resolve_part_path("word", &target) else {
            return Ok(None);
        };
        let Some(size) = self.zip.entry_size_by_name(&resolved)? else {
            return Ok(None);
        };
        Ok(Some(BlockKind::ImageRef {
            name: basename(&resolved).to_string(),
            size,
        }))
    }

    fn flush_images(&mut self) {
        let images = std::mem::take(&mut self.images);
        self.out.extend(images);
    }

    fn start_tag(&mut self, name: &str, attrs: &[(String, String)]) -> Result<(), DocsError> {
        match local(name) {
            "p" => {
                if self.p_depth == 0 {
                    self.text.clear();
                    self.heading = None;
                    self.outline = None;
                    self.is_list = false;
                }
                self.p_depth += 1;
            }
            "t" => {
                if self.p_depth > 0 {
                    self.t_depth += 1;
                }
            }
            "pStyle" => {
                if self.p_depth > 0 {
                    if let Some(value) = attr(attrs, "val") {
                        if let Some(level) = heading_from_style(value) {
                            self.heading = Some(level);
                        }
                    }
                }
            }
            "outlineLvl" => {
                if let Some(value) = attr(attrs, "val").and_then(|v| v.trim().parse::<u8>().ok()) {
                    if value <= 8 && self.heading.is_none() {
                        self.outline = Some(value.saturating_add(1));
                    }
                }
            }
            "numPr" => {
                if self.p_depth > 0 {
                    self.is_list = true;
                }
            }
            "tbl" => {
                self.table_depth += 1;
            }
            "tr" => {
                if self.table_depth > 0 {
                    self.in_row = true;
                    self.cells.clear();
                }
            }
            "tc" => {
                if self.table_depth > 0 {
                    self.in_cell = true;
                    self.cell_text.clear();
                }
            }
            "tab" => {
                // `<w:tab/>` in a run has no attributes; `<w:tab w:val=...>`
                // inside `<w:tabs>` is a tab-stop definition.
                if self.p_depth > 0 && attr(attrs, "val").is_none() {
                    self.push_current("\t")?;
                }
            }
            "br" | "cr" => {
                if self.p_depth > 0 {
                    self.push_current("\n")?;
                }
            }
            "lastRenderedPageBreak" => {
                if self.p_depth == 0 {
                    self.out.push_back(BlockKind::PageBreak);
                }
            }
            "blip" | "imagedata" => {
                let rel_id = attr(attrs, "embed").or_else(|| attr(attrs, "id"));
                if let Some(rel_id) = rel_id {
                    if let Some(image) = self.image_for_rel(rel_id)? {
                        if self.p_depth > 0 {
                            self.images.push(image);
                        } else {
                            self.out.push_back(image);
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
            "p" => {
                if self.p_depth > 0 {
                    self.p_depth -= 1;
                    if self.p_depth == 0 {
                        self.t_depth = 0;
                        if self.table_depth > 0 {
                            if self.in_cell {
                                push_sep(&mut self.cell_text, "\n");
                            } else {
                                self.text.clear();
                                self.images.clear();
                            }
                        } else {
                            let raw = std::mem::take(&mut self.text);
                            let text = raw.trim().to_string();
                            if !text.is_empty() {
                                let kind = if let Some(level) = self.heading.or(self.outline) {
                                    BlockKind::Heading {
                                        level: level.clamp(1, 6),
                                        text,
                                    }
                                } else if self.is_list {
                                    BlockKind::ListItem {
                                        ordered: false,
                                        level: 1,
                                        text,
                                    }
                                } else {
                                    BlockKind::Paragraph(text)
                                };
                                self.out.push_back(kind);
                            }
                            self.flush_images();
                        }
                    }
                }
            }
            "t" => {
                self.t_depth = self.t_depth.saturating_sub(1);
            }
            "tc" => {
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
            "tr" => {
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
                }
            }
            "tbl" => {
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
                if self.p_depth > 0 && self.t_depth > 0 {
                    self.push_current(&text)?;
                }
            }
        }
        Ok(())
    }

    /// Next paragraph, heading, list item, table row, image ref or page break.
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
                    // Flush any open paragraph at EOF.
                    while self.p_depth > 0 {
                        self.end_tag("w:p")?;
                    }
                    self.xml = None;
                    self.done = true;
                }
            }
        }
    }
}

fn heading_from_style(style: &str) -> Option<u8> {
    let trimmed = style.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower == "title" {
        return Some(1);
    }
    if lower == "subtitle" {
        return Some(2);
    }
    if let Some(rest) = lower.strip_prefix("heading") {
        if let Ok(level) = rest.trim().trim_start_matches(['-', '_']).parse::<u8>() {
            if (1..=9).contains(&level) {
                return Some(level.min(6));
            }
        }
    }
    if let Some(rest) = lower.strip_prefix('h') {
        if rest.len() == 1 {
            if let Ok(level) = rest.parse::<u8>() {
                if (1..=9).contains(&level) {
                    return Some(level.min(6));
                }
            }
        }
    }
    None
}

