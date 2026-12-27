//! PPTX reader: streams `ppt/slides/slideN.xml` in presentation order.
//!
//! Slide order comes from `ppt/presentation.xml` (`p:sldIdLst`) resolved via
//! `ppt/_rels/presentation.xml.rels`; when that fails, slide parts are listed
//! from the ZIP directory and sorted numerically. Emits `SlideStart`,
//! paragraphs (`a:p`) and image references (`a:blip`).

use std::collections::{HashMap, VecDeque};
use std::path::Path;

use rfa_api::CancelToken;

use crate::ctx::{Ctx, basename, collapse_ws, resolve_part_path};
use crate::error::DocsError;
use crate::types::{Block, BlockKind, DocumentKind, DocumentMeta};
use crate::xml::{XmlEvent, XmlStream, attr, attr_exact, local, parse_dc_meta};
use crate::zipdoc::{ZipDoc, load_rels};

/// PPTX reader.
pub struct PptxReader {
    ctx: Ctx,
    zip: ZipDoc,
    meta: DocumentMeta,
    slides: Vec<String>,
    slide_idx: usize,
    xml: Option<XmlStream>,
    rels: HashMap<String, String>,
    out: VecDeque<BlockKind>,
    done: bool,
    p_depth: usize,
    t_depth: usize,
    text: String,
    images: Vec<BlockKind>,
}

impl PptxReader {
    pub(crate) fn new(path: &Path, ctx: Ctx) -> Result<Self, DocsError> {
        let mut zip = ZipDoc::open(path, &ctx)?;
        let mut meta = DocumentMeta::new(DocumentKind::Pptx);
        if let Err(err) = parse_dc_meta(&mut zip, "docProps/core.xml", &ctx, &mut meta) {
            if err.is_cancelled() {
                return Err(err);
            }
        }
        let slides = discover_slides(&mut zip, &ctx)?;
        if slides.is_empty() {
            return Err(DocsError::Malformed("pptx: no slides found".into()));
        }
        meta.slide_count = Some(slides.len());
        Ok(Self {
            ctx,
            zip,
            meta,
            slides,
            slide_idx: 0,
            xml: None,
            rels: HashMap::new(),
            out: VecDeque::new(),
            done: false,
            p_depth: 0,
            t_depth: 0,
            text: String::new(),
            images: Vec::new(),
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
        self.text.clear();
        self.images.clear();
        self.rels.clear();
        self.done = true;
    }

    fn open_slide(&mut self) -> Result<bool, DocsError> {
        if self.slide_idx >= self.slides.len() {
            return Ok(false);
        }
        let index = self.slide_idx;
        let path = self.slides[index].clone();
        let Some(stream) = self.zip.open_entry_by_name(&path)? else {
            return Err(DocsError::Malformed(format!(
                "pptx: missing slide part '{path}'"
            )));
        };
        let rels_path = format!(
            "{}/_rels/{}.rels",
            crate::ctx::dirname(&path),
            basename(&path)
        );
        self.rels = load_rels(&mut self.zip, &rels_path, &self.ctx)?;
        self.xml = Some(XmlStream::new(stream, &self.ctx.limits, &self.ctx.cancel));
        self.p_depth = 0;
        self.t_depth = 0;
        self.text.clear();
        self.images.clear();
        self.out.push_back(BlockKind::SlideStart { index });
        Ok(true)
    }

    fn push_current(&mut self, text: &str) -> Result<(), DocsError> {
        self.ctx.push_text(&mut self.text, text, "text_bytes")
    }

    fn start_tag(&mut self, name: &str, attrs: &[(String, String)]) -> Result<(), DocsError> {
        match local(name) {
            "p" => {
                if self.p_depth == 0 {
                    self.text.clear();
                }
                self.p_depth += 1;
            }
            "t" => {
                if self.p_depth > 0 {
                    self.t_depth += 1;
                }
            }
            "br" => {
                if self.p_depth > 0 {
                    self.push_current(" ")?;
                }
            }
            "blip" => {
                if let Some(rel_id) = attr(attrs, "embed").or_else(|| attr(attrs, "link")) {
                    if let Some(target) = self.rels.get(rel_id).cloned() {
                        if let Some(resolved) = resolve_part_path("ppt/slides", &target) {
                            if let Some(size) = self.zip.entry_size_by_name(&resolved)? {
                                self.images.push(BlockKind::ImageRef {
                                    name: basename(&resolved).to_string(),
                                    size,
                                });
                            }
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
            "t" => self.t_depth = self.t_depth.saturating_sub(1),
            "p" => {
                if self.p_depth > 0 {
                    self.p_depth -= 1;
                    if self.p_depth == 0 {
                        self.t_depth = 0;
                        let raw = std::mem::take(&mut self.text);
                        let text = collapse_ws(&raw);
                        if !text.is_empty() {
                            self.out.push_back(BlockKind::Paragraph(text));
                        }
                        let images = std::mem::take(&mut self.images);
                        self.out.extend(images);
                    }
                }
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

    /// Next slide start / paragraph / image ref.
    pub fn next_block(&mut self) -> Result<Option<Block>, DocsError> {
        loop {
            self.ctx.check_cancel()?;
            if let Some(kind) = self.out.pop_front() {
                return self.ctx.emit_kind(kind);
            }
            if self.done {
                return Ok(None);
            }
            if self.xml.is_none() && !self.open_slide()? {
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
                    while self.p_depth > 0 {
                        self.end_tag("a:p")?;
                    }
                    let images = std::mem::take(&mut self.images);
                    self.out.extend(images);
                    self.xml = None;
                    self.rels.clear();
                    self.slide_idx += 1;
                }
            }
        }
    }
}

fn discover_slides(zip: &mut ZipDoc, ctx: &Ctx) -> Result<Vec<String>, DocsError> {
    let mut slides = Vec::new();
    if let Some(stream) = zip.open_entry_by_name("ppt/presentation.xml")? {
        let rels = load_rels(zip, "ppt/_rels/presentation.xml.rels", ctx)?;
        let mut xml = XmlStream::new(stream, &ctx.limits, &ctx.cancel);
        loop {
            ctx.check_cancel()?;
            let Some(event) = xml.next_event()? else {
                break;
            };
            if let XmlEvent::Start { name, attrs } | XmlEvent::Empty { name, attrs } = event {
                if local(&name) == "sldId" {
                    if let Some(rid) = attr_exact(&attrs, "r:id").or_else(|| attr(&attrs, "id")) {
                        if let Some(target) = rels.get(rid) {
                            if let Some(resolved) = resolve_part_path("ppt", target) {
                                if zip.has_entry(&resolved) {
                                    slides.push(resolved);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if slides.is_empty() {
        // Fallback: list ppt/slides/slideN.xml from the ZIP and sort numerically.
        let mut names: Vec<(u64, String)> = zip
            .list_names()?
            .into_iter()
            .filter(|name| {
                name.starts_with("ppt/slides/slide")
                    && name.ends_with(".xml")
                    && !name.contains("/_rels/")
            })
            .map(|name| (slide_number(&name), name))
            .collect();
        names.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        slides = names.into_iter().map(|(_, name)| name).collect();
    }
    Ok(slides)
}

fn slide_number(name: &str) -> u64 {
    let base = basename(name);
    let rest = base
        .strip_prefix("slide")
        .unwrap_or(base)
        .strip_suffix(".xml")
        .unwrap_or(base);
    rest.parse::<u64>().unwrap_or(u64::MAX)
}
