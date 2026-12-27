//! ODP reader: streams `content.xml` pages from an OpenDocument presentation.
//!
//! Emits `SlideStart` per `draw:page`, paragraphs/headings/list items from
//! `text:p`/`text:h` (ODF list items), and image references. Slide tables are
//! currently flattened into paragraphs (TODO: structured table rows).

use std::collections::VecDeque;
use std::path::Path;

use rfa_api::CancelToken;

use crate::ctx::{Ctx, basename, collapse_ws, resolve_part_path};
use crate::error::DocsError;
use crate::types::{Block, BlockKind, DocumentKind, DocumentMeta};
use crate::xml::{XmlEvent, XmlStream, attr, local, parse_dc_meta};
use crate::zipdoc::ZipDoc;

/// ODP reader.
pub struct OdpReader {
    ctx: Ctx,
    zip: ZipDoc,
    xml: Option<XmlStream>,
    meta: DocumentMeta,
    done: bool,
    out: VecDeque<BlockKind>,
    slide_index: usize,
    p_depth: usize,
    h_depth: usize,
    heading_level: u8,
    list_item_depth: usize,
    text: String,
    images: Vec<BlockKind>,
}

impl OdpReader {
    pub(crate) fn new(path: &Path, ctx: Ctx) -> Result<Self, DocsError> {
        let mut zip = ZipDoc::open(path, &ctx)?;
        let index = zip
            .index_of("content.xml")
            .ok_or_else(|| DocsError::Malformed("odp: missing content.xml".into()))?;
        let mut meta = DocumentMeta::new(DocumentKind::Odp);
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
            slide_index: 0,
            p_depth: 0,
            h_depth: 0,
            heading_level: 1,
            list_item_depth: 0,
            text: String::new(),
            images: Vec::new(),
        })
    }

    /// Document metadata (`slide_count` grows as pages are reached).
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
        self.text.clear();
        self.images.clear();
        self.done = true;
    }

    fn push_current(&mut self, text: &str) -> Result<(), DocsError> {
        self.ctx.push_text(&mut self.text, text, "text_bytes")
    }

    fn flush_images(&mut self) {
        let images = std::mem::take(&mut self.images);
        self.out.extend(images);
    }

    fn start_tag(&mut self, name: &str, attrs: &[(String, String)]) -> Result<(), DocsError> {
        match local(name) {
            "page" => {
                let index = self.slide_index;
                self.slide_index += 1;
                self.meta.slide_count = Some(self.slide_index);
                self.out.push_back(BlockKind::SlideStart { index });
            }
            "h" => {
                if self.h_depth == 0 && self.p_depth == 0 {
                    self.text.clear();
                }
                if self.h_depth == 0 {
                    self.heading_level = attr(attrs, "outline-level")
                        .and_then(|v| v.trim().parse::<u8>().ok())
                        .unwrap_or(1)
                        .clamp(1, 9);
                }
                self.h_depth += 1;
            }
            "p" => {
                if self.p_depth == 0 && self.h_depth == 0 {
                    self.text.clear();
                }
                self.p_depth += 1;
            }
            "list-item" => {
                self.list_item_depth += 1;
            }
            "s" => {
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
                        let text = collapse_ws(&std::mem::take(&mut self.text));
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
                        let text = collapse_ws(&std::mem::take(&mut self.text));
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
            "list-item" => {
                self.list_item_depth = self.list_item_depth.saturating_sub(1);
            }
            "page" => {
                self.flush_images();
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

    /// Next slide start / paragraph / heading / list item / image ref.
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
                    self.flush_images();
                    self.xml = None;
                    self.done = true;
                }
            }
        }
    }
}
