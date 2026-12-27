//! EPUB reader: `META-INF/container.xml` -> OPF package -> spine XHTML.
//!
//! Each spine document is streamed in order. A `PageBreak` block marks the
//! boundary before each spine document after the first. XHTML headings
//! (`h1`..`h6`), paragraphs, list items, quotes/definitions and image
//! references are extracted; `<head>`, `<style>` and `<script>` are skipped.

use std::collections::{HashMap, VecDeque};
use std::path::Path;

use rfa_api::CancelToken;

use crate::ctx::{Ctx, basename, collapse_ws, dirname, resolve_part_path};
use crate::error::DocsError;
use crate::types::{Block, BlockKind, DocumentKind, DocumentMeta};
use crate::xml::{XmlEvent, XmlStream, attr, local, read_element_text};
use crate::zipdoc::ZipDoc;

struct ManifestItem {
    href: String,
    media_type: String,
}

/// EPUB reader.
pub struct EpubReader {
    ctx: Ctx,
    zip: ZipDoc,
    meta: DocumentMeta,
    spine: Vec<String>,
    spine_idx: usize,
    xml: Option<XmlStream>,
    out: VecDeque<BlockKind>,
    done: bool,
    skip_depth: usize,
    in_block: bool,
    inner_depth: usize,
    block_heading: u8,
    block_is_li: bool,
    block_text: String,
    loose: String,
    images: Vec<BlockKind>,
    list_stack: Vec<bool>,
}

impl EpubReader {
    pub(crate) fn new(path: &Path, ctx: Ctx) -> Result<Self, DocsError> {
        let mut zip = ZipDoc::open(path, &ctx)?;
        let opf_path = container_opf_path(&mut zip, &ctx)?;
        let mut meta = DocumentMeta::new(DocumentKind::Epub);
        let spine = parse_opf(&mut zip, &opf_path, &ctx, &mut meta)?;
        Ok(Self {
            ctx,
            zip,
            meta,
            spine,
            spine_idx: 0,
            xml: None,
            out: VecDeque::new(),
            done: false,
            skip_depth: 0,
            in_block: false,
            inner_depth: 0,
            block_heading: 0,
            block_is_li: false,
            block_text: String::new(),
            loose: String::new(),
            images: Vec::new(),
            list_stack: Vec::new(),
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
        self.block_text.clear();
        self.loose.clear();
        self.images.clear();
        self.list_stack.clear();
        self.done = true;
    }

    fn reset_chapter_state(&mut self) {
        self.skip_depth = 0;
        self.in_block = false;
        self.inner_depth = 0;
        self.block_heading = 0;
        self.block_is_li = false;
        self.block_text.clear();
        self.loose.clear();
        self.images.clear();
        self.list_stack.clear();
    }

    fn flush_loose(&mut self) -> Result<(), DocsError> {
        let raw = std::mem::take(&mut self.loose);
        let text = collapse_ws(&raw);
        if !text.is_empty() {
            self.out.push_back(BlockKind::Paragraph(text));
        }
        Ok(())
    }

    fn finish_block(&mut self) -> Result<(), DocsError> {
        let raw = std::mem::take(&mut self.block_text);
        let text = collapse_ws(&raw);
        if !text.is_empty() {
            if self.block_heading > 0 {
                self.out.push_back(BlockKind::Heading {
                    level: self.block_heading.clamp(1, 6),
                    text,
                });
            } else if self.block_is_li {
                self.out.push_back(BlockKind::ListItem {
                    ordered: self.list_stack.last().copied().unwrap_or(false),
                    level: (self.list_stack.len().clamp(1, 9)) as u8,
                    text,
                });
            } else {
                self.out.push_back(BlockKind::Paragraph(text));
            }
        }
        let images = std::mem::take(&mut self.images);
        self.out.extend(images);
        self.in_block = false;
        self.inner_depth = 0;
        self.block_heading = 0;
        self.block_is_li = false;
        Ok(())
    }

    fn begin_block(&mut self, heading: u8, is_li: bool) -> Result<(), DocsError> {
        self.flush_loose()?;
        self.in_block = true;
        self.inner_depth = 0;
        self.block_heading = heading;
        self.block_is_li = is_li;
        self.block_text.clear();
        self.images.clear();
        Ok(())
    }

    fn image_for(&mut self, attrs: &[(String, String)]) -> Result<Option<BlockKind>, DocsError> {
        let Some(src) = attr(attrs, "src") else {
            return Ok(None);
        };
        let base = self
            .spine
            .get(self.spine_idx)
            .map(|path| dirname(path).to_string())
            .unwrap_or_default();
        let Some(resolved) = resolve_part_path(&base, src) else {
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

    fn start_tag(&mut self, name: &str, attrs: &[(String, String)]) -> Result<(), DocsError> {
        if self.skip_depth > 0 {
            self.skip_depth += 1;
            return Ok(());
        }
        let tag = local(name);
        if matches!(tag, "head" | "style" | "script" | "title") {
            self.skip_depth = 1;
            return Ok(());
        }
        if tag == "ol" {
            self.list_stack.push(true);
        } else if tag == "ul" {
            self.list_stack.push(false);
        }
        if !self.in_block {
            if let Some(level) = heading_level(tag) {
                self.begin_block(level, false)?;
                return Ok(());
            }
            match tag {
                "p" | "blockquote" | "dt" | "dd" | "pre" => {
                    self.begin_block(0, false)?;
                }
                "li" => {
                    self.begin_block(0, true)?;
                }
                "br" => {
                    self.ctx.push_text(&mut self.loose, " ", "text_bytes")?;
                }
                "img" => {
                    if let Some(image) = self.image_for(attrs)? {
                        self.out.push_back(image);
                    }
                }
                _ => {}
            }
            return Ok(());
        }
        // Inside an open block: track element nesting so nested blocks
        // (e.g. <li><p>..</p></li>) flush with the outer block.
        self.inner_depth += 1;
        match tag {
            "br" => self
                .ctx
                .push_text(&mut self.block_text, " ", "text_bytes")?,
            "img" => {
                if let Some(image) = self.image_for(attrs)? {
                    self.images.push(image);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn end_tag(&mut self, name: &str) -> Result<(), DocsError> {
        if self.skip_depth > 0 {
            self.skip_depth -= 1;
            return Ok(());
        }
        let tag = local(name);
        if tag == "ol" || tag == "ul" {
            self.list_stack.pop();
        }
        if self.in_block {
            if self.inner_depth > 0 {
                self.inner_depth -= 1;
            } else {
                self.finish_block()?;
            }
        } else if tag == "body" {
            self.flush_loose()?;
        }
        Ok(())
    }

    fn empty_tag(&mut self, name: &str, attrs: &[(String, String)]) -> Result<(), DocsError> {
        if self.skip_depth > 0 {
            return Ok(());
        }
        match local(name) {
            "br" => {
                if self.in_block {
                    self.ctx
                        .push_text(&mut self.block_text, " ", "text_bytes")?;
                } else {
                    self.ctx.push_text(&mut self.loose, " ", "text_bytes")?;
                }
            }
            "img" => {
                if let Some(image) = self.image_for(attrs)? {
                    if self.in_block {
                        self.images.push(image);
                    } else {
                        self.out.push_back(image);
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
            XmlEvent::Empty { name, attrs } => self.empty_tag(&name, &attrs)?,
            XmlEvent::End { name } => self.end_tag(&name)?,
            XmlEvent::Text(text) => {
                if self.skip_depth > 0 {
                    return Ok(());
                }
                if self.in_block {
                    self.ctx
                        .push_text(&mut self.block_text, &text, "text_bytes")?;
                } else {
                    self.ctx.push_text(&mut self.loose, &text, "text_bytes")?;
                }
            }
        }
        Ok(())
    }

    fn finish_chapter(&mut self) -> Result<(), DocsError> {
        if self.in_block {
            self.finish_block()?;
        }
        self.flush_loose()?;
        Ok(())
    }

    /// Next chapter boundary / heading / paragraph / list item / image ref.
    pub fn next_block(&mut self) -> Result<Option<Block>, DocsError> {
        loop {
            self.ctx.check_cancel()?;
            if let Some(kind) = self.out.pop_front() {
                return self.ctx.emit_kind(kind);
            }
            if self.done {
                return Ok(None);
            }
            if self.xml.is_none() {
                if self.spine_idx >= self.spine.len() {
                    self.done = true;
                    return Ok(None);
                }
                let path = self.spine[self.spine_idx].clone();
                let Some(stream) = self.zip.open_entry_by_name(&path)? else {
                    return Err(DocsError::Malformed(format!(
                        "epub: missing spine document '{path}'"
                    )));
                };
                self.reset_chapter_state();
                self.xml = Some(XmlStream::new(stream, &self.ctx.limits, &self.ctx.cancel));
                if self.spine_idx > 0 {
                    self.out.push_back(BlockKind::PageBreak);
                }
                continue;
            }
            let event = match self.xml.as_mut() {
                Some(xml) => xml.next_event()?,
                None => None,
            };
            match event {
                Some(event) => self.handle_event(event)?,
                None => {
                    self.finish_chapter()?;
                    self.xml = None;
                    self.spine_idx += 1;
                }
            }
        }
    }
}

fn heading_level(tag: &str) -> Option<u8> {
    let rest = tag.strip_prefix('h')?;
    if rest.len() == 1 {
        let level = rest.parse::<u8>().ok()?;
        if (1..=6).contains(&level) {
            return Some(level);
        }
    }
    None
}

fn container_opf_path(zip: &mut ZipDoc, ctx: &Ctx) -> Result<String, DocsError> {
    let Some(stream) = zip.open_entry_by_name("META-INF/container.xml")? else {
        return Err(DocsError::Malformed(
            "epub: missing META-INF/container.xml".into(),
        ));
    };
    let mut xml = XmlStream::new(stream, &ctx.limits, &ctx.cancel);
    let mut found: Option<String> = None;
    loop {
        ctx.check_cancel()?;
        let Some(event) = xml.next_event()? else {
            break;
        };
        if let XmlEvent::Start { name, attrs } | XmlEvent::Empty { name, attrs } = event {
            if local(&name) == "rootfile" && found.is_none() {
                if let Some(path) = attr(&attrs, "full-path").or_else(|| attr(&attrs, "fullpath")) {
                    found = Some(path.to_string());
                }
            }
        }
    }
    let raw = found.ok_or_else(|| {
        DocsError::Malformed("epub: container.xml has no rootfile full-path".into())
    })?;
    let resolved = resolve_part_path("", &raw)
        .ok_or_else(|| DocsError::Malformed(format!("epub: unsafe OPF path '{raw}'")))?;
    if !zip.has_entry(&resolved) {
        return Err(DocsError::Malformed(format!(
            "epub: OPF package '{resolved}' not found"
        )));
    }
    Ok(resolved)
}

fn parse_opf(
    zip: &mut ZipDoc,
    opf_path: &str,
    ctx: &Ctx,
    meta: &mut DocumentMeta,
) -> Result<Vec<String>, DocsError> {
    let Some(stream) = zip.open_entry_by_name(opf_path)? else {
        return Err(DocsError::Malformed(format!(
            "epub: OPF package '{opf_path}' not found"
        )));
    };
    let mut xml = XmlStream::new(stream, &ctx.limits, &ctx.cancel);
    let mut manifest: HashMap<String, ManifestItem> = HashMap::new();
    let mut spine_ids: Vec<String> = Vec::new();
    let mut in_spine = false;
    loop {
        ctx.check_cancel()?;
        let Some(event) = xml.next_event()? else {
            break;
        };
        match event {
            XmlEvent::Start { name, attrs } => {
                let tag = local(&name).to_string();
                match tag.as_str() {
                    "title" => {
                        let text = collapse_ws(&read_element_text(&mut xml, ctx)?);
                        if !text.is_empty() && meta.title.is_none() {
                            meta.title = Some(text);
                        }
                    }
                    "creator" => {
                        let text = collapse_ws(&read_element_text(&mut xml, ctx)?);
                        if !text.is_empty() && meta.author.is_none() {
                            meta.author = Some(text);
                        }
                    }
                    "item" => add_manifest_item(&mut manifest, &attrs, ctx)?,
                    "itemref" if in_spine => {
                        if let Some(idref) = attr(&attrs, "idref") {
                            if spine_ids.len() as u64 >= ctx.limits.max_entries {
                                return Err(DocsError::limit("entries", ctx.limits.max_entries));
                            }
                            spine_ids.push(idref.to_string());
                        }
                    }
                    "spine" => in_spine = true,
                    _ => {}
                }
            }
            XmlEvent::Empty { name, attrs } => match local(&name) {
                "item" => add_manifest_item(&mut manifest, &attrs, ctx)?,
                "itemref" if in_spine => {
                    if let Some(idref) = attr(&attrs, "idref") {
                        if spine_ids.len() as u64 >= ctx.limits.max_entries {
                            return Err(DocsError::limit("entries", ctx.limits.max_entries));
                        }
                        spine_ids.push(idref.to_string());
                    }
                }
                _ => {}
            },
            XmlEvent::End { name } => {
                if local(&name) == "spine" {
                    in_spine = false;
                }
            }
            XmlEvent::Text(_) => {}
        }
    }
    let opf_dir = dirname(opf_path);
    let mut spine = Vec::new();
    for idref in spine_ids {
        let item = manifest.get(&idref).ok_or_else(|| {
            DocsError::Malformed(format!(
                "epub: spine references unknown manifest id '{idref}'"
            ))
        })?;
        let lower_href = item.href.to_ascii_lowercase();
        let lower_type = item.media_type.to_ascii_lowercase();
        let is_html = lower_type.contains("html")
            || lower_href.ends_with(".xhtml")
            || lower_href.ends_with(".html")
            || lower_href.ends_with(".htm");
        if !is_html {
            continue;
        }
        let resolved = resolve_part_path(opf_dir, &item.href).ok_or_else(|| {
            DocsError::Malformed(format!("epub: unsafe spine href '{}'", item.href))
        })?;
        if !zip.has_entry(&resolved) {
            return Err(DocsError::Malformed(format!(
                "epub: missing spine document '{resolved}'"
            )));
        }
        spine.push(resolved);
    }
    if spine.is_empty() {
        return Err(DocsError::Malformed(
            "epub: spine has no readable XHTML documents".into(),
        ));
    }
    meta.chapter_count = Some(spine.len());
    Ok(spine)
}

fn add_manifest_item(
    manifest: &mut HashMap<String, ManifestItem>,
    attrs: &[(String, String)],
    ctx: &Ctx,
) -> Result<(), DocsError> {
    let Some(id) = attr(attrs, "id") else {
        return Ok(());
    };
    let Some(href) = attr(attrs, "href") else {
        return Ok(());
    };
    if manifest.len() as u64 >= ctx.limits.max_entries {
        return Err(DocsError::limit("entries", ctx.limits.max_entries));
    }
    manifest.insert(
        id.to_string(),
        ManifestItem {
            href: href.to_string(),
            media_type: attr(attrs, "media-type").unwrap_or("").to_string(),
        },
    );
    Ok(())
}
