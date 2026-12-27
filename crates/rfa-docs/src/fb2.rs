//! FB2 (FictionBook 2) reader: streams the XML file directly from disk.
//!
//! Emits `<title>` as level-1 headings, `<subtitle>` as level-2 headings and
//! `<p>` / `<v>` elements as paragraphs. `<binary>` (embedded base64 images)
//! and `<stylesheet>` payloads are skipped. Embedded images are not decoded
//! or emitted as `ImageRef` yet (TODO).

use std::collections::VecDeque;
use std::path::Path;

use rfa_api::CancelToken;

use crate::ctx::{Ctx, collapse_ws};
use crate::error::DocsError;
use crate::types::{Block, BlockKind, DocumentKind, DocumentMeta};
use crate::xml::{XmlEvent, XmlStream, local};

/// FB2 reader.
pub struct Fb2Reader {
    ctx: Ctx,
    xml: Option<XmlStream>,
    meta: DocumentMeta,
    done: bool,
    out: VecDeque<BlockKind>,
    skip_depth: usize,
    in_title: usize,
    title_text: String,
    in_subtitle: usize,
    subtitle_text: String,
    p_depth: usize,
    p_text: String,
}

impl Fb2Reader {
    pub(crate) fn new(path: &Path, ctx: Ctx) -> Result<Self, DocsError> {
        let file = std::fs::File::open(path)?;
        let limited = ctx.limited(file, ctx.limits.max_entry_bytes, "entry_bytes");
        // Allow large single text tokens (base64 <binary>) up to the entry cap;
        // those tokens are skipped rather than accumulated.
        let xml = XmlStream::with_max_buffer(
            limited,
            &ctx.limits,
            &ctx.cancel,
            ctx.limits.max_entry_bytes,
        );
        Ok(Self {
            ctx,
            xml: Some(xml),
            meta: DocumentMeta::new(DocumentKind::Fb2),
            done: false,
            out: VecDeque::new(),
            skip_depth: 0,
            in_title: 0,
            title_text: String::new(),
            in_subtitle: 0,
            subtitle_text: String::new(),
            p_depth: 0,
            p_text: String::new(),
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
        self.title_text.clear();
        self.subtitle_text.clear();
        self.p_text.clear();
        self.done = true;
    }

    fn start_tag(&mut self, name: &str) -> Result<(), DocsError> {
        if self.skip_depth > 0 {
            self.skip_depth += 1;
            return Ok(());
        }
        match local(name) {
            "binary" | "stylesheet" => {
                self.skip_depth = 1;
            }
            "title" => {
                if self.in_title == 0 {
                    self.title_text.clear();
                }
                self.in_title += 1;
                if self.in_title == 1 && !self.title_text.is_empty() {
                    self.ctx
                        .push_text(&mut self.title_text, " ", "text_bytes")?;
                }
            }
            "subtitle" => {
                if self.in_subtitle == 0 {
                    self.subtitle_text.clear();
                }
                self.in_subtitle += 1;
            }
            "p" | "v" => {
                if self.in_title > 0 {
                    if !self.title_text.is_empty() {
                        self.ctx
                            .push_text(&mut self.title_text, " ", "text_bytes")?;
                    }
                } else if self.in_subtitle == 0 {
                    if self.p_depth == 0 {
                        self.p_text.clear();
                    }
                    self.p_depth += 1;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn end_tag(&mut self, name: &str, empty: bool) -> Result<(), DocsError> {
        if self.skip_depth > 0 {
            if !empty {
                self.skip_depth -= 1;
            }
            return Ok(());
        }
        match local(name) {
            "title" => {
                if self.in_title > 0 {
                    self.in_title -= 1;
                    if self.in_title == 0 {
                        let text = collapse_ws(&std::mem::take(&mut self.title_text));
                        if !text.is_empty() {
                            self.out.push_back(BlockKind::Heading { level: 1, text });
                        }
                    }
                }
            }
            "subtitle" => {
                if self.in_subtitle > 0 {
                    self.in_subtitle -= 1;
                    if self.in_subtitle == 0 {
                        let text = collapse_ws(&std::mem::take(&mut self.subtitle_text));
                        if !text.is_empty() {
                            self.out.push_back(BlockKind::Heading { level: 2, text });
                        }
                    }
                }
            }
            "p" | "v" => {
                if self.in_title > 0 {
                    if !empty && !self.title_text.is_empty() {
                        self.ctx
                            .push_text(&mut self.title_text, " ", "text_bytes")?;
                    }
                } else if self.in_subtitle == 0 && self.p_depth > 0 {
                    self.p_depth -= 1;
                    if self.p_depth == 0 {
                        let text = collapse_ws(&std::mem::take(&mut self.p_text));
                        if !text.is_empty() {
                            self.out.push_back(BlockKind::Paragraph(text));
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn handle_event(&mut self, event: XmlEvent) -> Result<(), DocsError> {
        match event {
            XmlEvent::Start { name, .. } => self.start_tag(&name)?,
            XmlEvent::Empty { name, .. } => self.end_tag(&name, true)?,
            XmlEvent::End { name } => self.end_tag(&name, false)?,
            XmlEvent::Text(text) => {
                if self.skip_depth > 0 {
                    return Ok(());
                }
                if self.in_title > 0 {
                    self.ctx
                        .push_text(&mut self.title_text, &text, "text_bytes")?;
                } else if self.in_subtitle > 0 {
                    self.ctx
                        .push_text(&mut self.subtitle_text, &text, "text_bytes")?;
                } else if self.p_depth > 0 {
                    self.ctx.push_text(&mut self.p_text, &text, "text_bytes")?;
                }
            }
        }
        Ok(())
    }

    /// Next heading / paragraph / verse.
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
                    self.xml = None;
                    self.done = true;
                }
            }
        }
    }
}
