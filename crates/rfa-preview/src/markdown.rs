//! Basic Markdown block renderer and windowed preview (P7 §Markdown preview/source).
//!
//! Uses `pulldown-cmark` (parser only, no HTML backend) to turn Markdown into a
//! small, UI-agnostic list of blocks. Inline emphasis markers are stripped,
//! links are rendered as `label (url)`, images as `![alt](url)`, and code
//! blocks/lists/quotes/tables keep their block structure. The preview loader
//! reads only a bounded byte window from a [`ReadAt`] source.

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use rfa_api::{CancelToken, ReadAt};

use crate::PreviewError;
use crate::encoding::{DetectedEncoding, decode_bytes, looks_binary};

/// Default byte cap for a Markdown preview window (512 KiB).
pub const DEFAULT_MARKDOWN_PREVIEW_BYTES: usize = 512 * 1024;
/// Hard ceiling for a Markdown preview window (2 MiB).
pub const MAX_MARKDOWN_PREVIEW_BYTES: usize = 2 * 1024 * 1024;
/// Default maximum blocks produced by the renderer.
pub const DEFAULT_MAX_MARKDOWN_BLOCKS: usize = 4096;
/// Default maximum total characters retained across all blocks.
pub const DEFAULT_MAX_MARKDOWN_CHARS: usize = 512 * 1024;

/// Block-level kind produced by the renderer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkdownBlockKind {
    Heading { level: u8 },
    Paragraph,
    CodeBlock { language: Option<String> },
    Quote { depth: u8 },
    ListItem { ordered: bool, index: u64, depth: u8 },
    Rule,
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Html,
}

/// One rendered Markdown block with flattened inline text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownBlock {
    pub kind: MarkdownBlockKind,
    pub text: String,
}

/// Rendered Markdown document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MarkdownDocument {
    pub blocks: Vec<MarkdownBlock>,
    pub truncated: bool,
}

impl MarkdownDocument {
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    /// Joins all block text with newlines (useful for TTS/copy/preview search).
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        for (idx, block) in self.blocks.iter().enumerate() {
            if idx > 0 && !out.ends_with('\n') {
                out.push('\n');
            }
            match &block.kind {
                MarkdownBlockKind::Rule => out.push_str("---"),
                MarkdownBlockKind::Table { headers, rows } => {
                    out.push_str(&headers.join(" | "));
                    for row in rows {
                        out.push('\n');
                        out.push_str(&row.join(" | "));
                    }
                }
                _ => out.push_str(&block.text),
            }
        }
        out
    }
}

/// Preview result for a bounded Markdown window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownPreview {
    pub encoding: DetectedEncoding,
    pub total_size: u64,
    pub window_offset: u64,
    pub window_bytes: usize,
    pub truncated: bool,
    pub document: MarkdownDocument,
}

/// Resource limits for the block renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkdownLimits {
    pub max_blocks: usize,
    pub max_chars: usize,
}

impl Default for MarkdownLimits {
    fn default() -> Self {
        Self {
            max_blocks: DEFAULT_MAX_MARKDOWN_BLOCKS,
            max_chars: DEFAULT_MAX_MARKDOWN_CHARS,
        }
    }
}

#[derive(Clone, Debug)]
enum PendingKind {
    Paragraph,
    Heading { level: u8 },
    Quote { depth: u8 },
    ListItem {
        ordered: bool,
        index: u64,
        depth: u8,
    },
    Html,
}

#[derive(Clone, Debug)]
struct ListState {
    ordered: bool,
    next_index: u64,
}

#[derive(Clone, Debug, Default)]
struct TableBuilder {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
    current_row: Vec<String>,
    cell_text: String,
    in_head: bool,
}

struct Renderer {
    blocks: Vec<MarkdownBlock>,
    pending_kind: Option<PendingKind>,
    current_text: String,
    code_language: Option<String>,
    in_code_block: bool,
    quote_depth: u8,
    list_stack: Vec<ListState>,
    item_depth: u8,
    table: Option<TableBuilder>,
    link_stack: Vec<String>,
    image_stack: Vec<(String, usize)>,
    total_chars: usize,
    limits: MarkdownLimits,
    truncated: bool,
}

impl Renderer {
    fn new(limits: MarkdownLimits) -> Self {
        Self {
            blocks: Vec::new(),
            pending_kind: None,
            current_text: String::new(),
            code_language: None,
            in_code_block: false,
            quote_depth: 0,
            list_stack: Vec::new(),
            item_depth: 0,
            table: None,
            link_stack: Vec::new(),
            image_stack: Vec::new(),
            total_chars: 0,
            limits,
            truncated: false,
        }
    }

    fn limits_reached(&self) -> bool {
        self.blocks.len() >= self.limits.max_blocks || self.total_chars >= self.limits.max_chars
    }

    fn flush(&mut self) {
        let Some(pending) = self.pending_kind.take() else {
            self.current_text.clear();
            return;
        };
        if self.blocks.len() >= self.limits.max_blocks {
            self.truncated = true;
            self.current_text.clear();
            return;
        }
        let text = std::mem::take(&mut self.current_text).trim().to_string();
        let kind = match pending {
            PendingKind::Paragraph => MarkdownBlockKind::Paragraph,
            PendingKind::Heading { level } => MarkdownBlockKind::Heading { level },
            PendingKind::Quote { depth } => MarkdownBlockKind::Quote { depth },
            PendingKind::ListItem {
                ordered,
                index,
                depth,
            } => MarkdownBlockKind::ListItem {
                ordered,
                index,
                depth,
            },
            PendingKind::Html => MarkdownBlockKind::Html,
        };
        if text.is_empty() {
            return;
        }
        self.blocks.push(MarkdownBlock { kind, text });
        if self.blocks.len() >= self.limits.max_blocks {
            self.truncated = true;
        }
    }

    fn push_block(&mut self, kind: MarkdownBlockKind, text: String) {
        self.flush();
        if self.blocks.len() >= self.limits.max_blocks {
            self.truncated = true;
            return;
        }
        self.blocks.push(MarkdownBlock { kind, text });
        if self.blocks.len() >= self.limits.max_blocks {
            self.truncated = true;
        }
    }

    fn push_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.limits_reached() {
            self.truncated = true;
            return;
        }
        let remaining = self.limits.max_chars.saturating_sub(self.total_chars);
        let char_count = text.chars().count();
        if char_count <= remaining {
            self.current_text.push_str(text);
            self.total_chars += char_count;
        } else {
            let taken: String = text.chars().take(remaining).collect();
            self.total_chars += taken.chars().count();
            self.current_text.push_str(&taken);
            self.truncated = true;
        }
    }

    /// Routes inline text either into the active table cell or the current block.
    fn push_inline(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.table.is_some() {
            let current_cell_chars = self
                .table
                .as_ref()
                .map_or(0, |t| t.cell_text.chars().count());
            let remaining = self
                .limits
                .max_chars
                .saturating_sub(self.total_chars.saturating_add(current_cell_chars));
            if remaining == 0 {
                self.truncated = true;
                return;
            }
            let taken: String = if text.chars().count() <= remaining {
                text.to_string()
            } else {
                self.truncated = true;
                text.chars().take(remaining).collect()
            };
            if let Some(table) = self.table.as_mut() {
                table.cell_text.push_str(&taken);
            }
        } else {
            self.push_text(text);
        }
    }

    fn inline_target_len(&self) -> usize {
        if let Some(table) = self.table.as_ref() {
            table.cell_text.len()
        } else {
            self.current_text.len()
        }
    }

    fn inline_split_off(&mut self, at: usize) -> String {
        if let Some(table) = self.table.as_mut() {
            if at <= table.cell_text.len() && table.cell_text.is_char_boundary(at) {
                table.cell_text.split_off(at)
            } else {
                String::new()
            }
        } else if at <= self.current_text.len() && self.current_text.is_char_boundary(at) {
            self.current_text.split_off(at)
        } else {
            String::new()
        }
    }

    fn current_item_anchor(&mut self) {
        let Some(top) = self.list_stack.last_mut() else {
            return;
        };
        let index = if top.ordered {
            let idx = top.next_index;
            top.next_index = top.next_index.saturating_add(1);
            idx
        } else {
            0
        };
        let ordered = top.ordered;
        let depth = self.list_stack.len().min(u8::MAX as usize) as u8;
        self.pending_kind = Some(PendingKind::ListItem {
            ordered,
            index,
            depth,
        });
    }

    fn handle_start(&mut self, tag: Tag<'_>) {
        if self.limits_reached() {
            self.truncated = true;
            return;
        }
        match tag {
            Tag::Paragraph => {
                if self.item_depth > 0 {
                    if !self.current_text.is_empty() && !self.current_text.ends_with('\n') {
                        self.current_text.push('\n');
                    }
                } else if self.quote_depth > 0 {
                    self.flush();
                    self.pending_kind = Some(PendingKind::Quote {
                        depth: self.quote_depth,
                    });
                } else {
                    self.flush();
                    self.pending_kind = Some(PendingKind::Paragraph);
                }
            }
            Tag::Heading { level, .. } => {
                self.flush();
                self.pending_kind = Some(PendingKind::Heading {
                    level: level as u8,
                });
            }
            Tag::BlockQuote(_) => {
                self.flush();
                self.quote_depth = self.quote_depth.saturating_add(1);
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                self.in_code_block = true;
                self.code_language = match kind {
                    CodeBlockKind::Indented => None,
                    CodeBlockKind::Fenced(info) => info
                        .split_whitespace()
                        .next()
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                };
            }
            Tag::HtmlBlock => {
                self.flush();
                self.pending_kind = Some(PendingKind::Html);
            }
            Tag::List(start) => {
                self.flush();
                self.list_stack.push(ListState {
                    ordered: start.is_some(),
                    next_index: start.unwrap_or(1),
                });
            }
            Tag::Item => {
                self.flush();
                self.item_depth = self.item_depth.saturating_add(1);
                self.current_item_anchor();
            }
            Tag::Table(_) => {
                self.flush();
                self.table = Some(TableBuilder::default());
            }
            Tag::TableHead => {
                if let Some(table) = self.table.as_mut() {
                    table.in_head = true;
                    table.current_row.clear();
                    table.cell_text.clear();
                }
            }
            Tag::TableRow => {
                if let Some(table) = self.table.as_mut() {
                    table.current_row.clear();
                    table.cell_text.clear();
                }
            }
            Tag::TableCell => {
                if let Some(table) = self.table.as_mut() {
                    table.cell_text.clear();
                }
            }
            Tag::Link { dest_url, .. } => {
                self.link_stack.push(dest_url.to_string());
            }
            Tag::Image { dest_url, .. } => {
                let start = self.inline_target_len();
                self.image_stack.push((dest_url.to_string(), start));
            }
            Tag::FootnoteDefinition(label) => {
                self.flush();
                self.pending_kind = Some(PendingKind::Paragraph);
                self.push_text("[^");
                self.push_text(label.as_ref());
                self.push_text("]: ");
            }
            // Inline emphasis/strong/strikethrough/definition tags are stripped
            // from the flattened text; their content still flows through.
            _ => {}
        }
    }

    fn handle_end(&mut self, end: TagEnd) {
        match end {
            TagEnd::Paragraph => {
                if self.item_depth == 0 {
                    self.flush();
                }
            }
            TagEnd::Heading(_) => self.flush(),
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.quote_depth = self.quote_depth.saturating_sub(1);
            }
            TagEnd::CodeBlock => {
                let code = std::mem::take(&mut self.current_text);
                let code = code.strip_suffix('\n').unwrap_or(&code).to_string();
                let language = self.code_language.take();
                self.in_code_block = false;
                self.push_block(MarkdownBlockKind::CodeBlock { language }, code);
            }
            TagEnd::HtmlBlock => self.flush(),
            TagEnd::List(_) => {
                self.flush();
                self.list_stack.pop();
            }
            TagEnd::Item => {
                self.flush();
                self.item_depth = self.item_depth.saturating_sub(1);
            }
            TagEnd::TableHead => {
                if let Some(table) = self.table.as_mut() {
                    table.in_head = false;
                    table.headers = std::mem::take(&mut table.current_row);
                }
            }
            TagEnd::TableRow => {
                if let Some(table) = self.table.as_mut() {
                    let row = std::mem::take(&mut table.current_row);
                    table.rows.push(row);
                }
            }
            TagEnd::TableCell => {
                if let Some(table) = self.table.as_mut() {
                    let cell = table.cell_text.trim().to_string();
                    table.cell_text.clear();
                    table.current_row.push(cell);
                }
            }
            TagEnd::Table => {
                if let Some(table) = self.table.take() {
                    self.push_block(
                        MarkdownBlockKind::Table {
                            headers: table.headers,
                            rows: table.rows,
                        },
                        String::new(),
                    );
                }
            }
            TagEnd::Link => {
                if let Some(dest) = self.link_stack.pop()
                    && !dest.is_empty()
                {
                    self.push_inline(" (");
                    self.push_inline(&dest);
                    self.push_inline(")");
                }
            }
            TagEnd::Image => {
                if let Some((dest, start)) = self.image_stack.pop() {
                    let alt = self.inline_split_off(start);
                    if self.in_code_block {
                        self.push_text(&alt);
                    } else {
                        self.push_inline("![");
                        self.push_inline(&alt);
                        self.push_inline("](");
                        self.push_inline(&dest);
                        self.push_inline(")");
                    }
                }
            }
            _ => {}
        }
    }

    fn run_parser(
        mut self,
        parser: Parser<'_>,
        cancel: &CancelToken,
    ) -> Result<MarkdownDocument, PreviewError> {
        for event in parser {
            if cancel.is_cancelled() {
                return Err(PreviewError::Cancelled);
            }
            if self.limits_reached() {
                self.truncated = true;
                break;
            }
            match event {
                Event::Start(tag) => self.handle_start(tag),
                Event::End(end) => self.handle_end(end),
                Event::Text(text) => self.push_inline(&text),
                Event::Code(code) => {
                    self.push_inline("`");
                    self.push_inline(&code);
                    self.push_inline("`");
                }
                Event::Html(html) | Event::InlineHtml(html) => self.push_inline(&html),
                Event::FootnoteReference(label) => {
                    self.push_inline("[^");
                    self.push_inline(&label);
                    self.push_inline("]");
                }
                Event::SoftBreak => {
                    if self.in_code_block {
                        self.push_text("\n");
                    } else {
                        self.push_inline(" ");
                    }
                }
                Event::HardBreak => {
                    if self.table.is_some() {
                        self.push_inline("\n");
                    } else {
                        self.push_text("\n");
                    }
                }
                Event::Rule => {
                    self.flush();
                    self.push_block(MarkdownBlockKind::Rule, String::new());
                }
                Event::TaskListMarker(checked) => {
                    self.push_inline(if checked { "[x] " } else { "[ ] " });
                }
                Event::InlineMath(math) | Event::DisplayMath(math) => {
                    self.push_inline("$");
                    self.push_inline(&math);
                    self.push_inline("$");
                }
            }
        }
        if cancel.is_cancelled() {
            return Err(PreviewError::Cancelled);
        }
        self.flush();
        Ok(MarkdownDocument {
            blocks: self.blocks,
            truncated: self.truncated,
        })
    }
}

fn parser_options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
}

fn truncate_to_char_boundary(source: &str, max_bytes: usize) -> (&str, bool) {
    if source.len() <= max_bytes {
        return (source, false);
    }
    let mut end = max_bytes;
    while end > 0 && !source.is_char_boundary(end) {
        end -= 1;
    }
    (&source[..end], true)
}

/// Renders Markdown source with default limits. Oversized input is truncated at
/// a UTF-8 character boundary to [`MAX_MARKDOWN_PREVIEW_BYTES`].
pub fn render_markdown(source: &str) -> MarkdownDocument {
    let (slice, byte_truncated) = truncate_to_char_boundary(source, MAX_MARKDOWN_PREVIEW_BYTES);
    let cancel = CancelToken::new();
    let mut doc = Renderer::new(MarkdownLimits::default())
        .run_parser(Parser::new_ext(slice, parser_options()), &cancel)
        .unwrap_or_default();
    doc.truncated |= byte_truncated;
    doc
}

/// Renders Markdown source with explicit block/character limits and
/// cooperative cancellation. Oversized input is truncated to
/// [`MAX_MARKDOWN_PREVIEW_BYTES`].
pub fn render_markdown_with_limits(
    source: &str,
    limits: MarkdownLimits,
    cancel: &CancelToken,
) -> Result<MarkdownDocument, PreviewError> {
    if cancel.is_cancelled() {
        return Err(PreviewError::Cancelled);
    }
    let (slice, byte_truncated) = truncate_to_char_boundary(source, MAX_MARKDOWN_PREVIEW_BYTES);
    let mut doc = Renderer::new(limits).run_parser(Parser::new_ext(slice, parser_options()), cancel)?;
    doc.truncated |= byte_truncated;
    Ok(doc)
}

/// Reads a bounded Markdown window from a `ReadAt` source and renders it.
///
/// At most `cap_bytes.clamp(1, MAX_MARKDOWN_PREVIEW_BYTES)` bytes are read.
/// Binary content (NUL byte) is rejected with [`PreviewError::BinaryContent`].
pub fn load_markdown_preview(
    reader: &mut dyn ReadAt,
    total_size: u64,
    offset: u64,
    cap_bytes: usize,
    cancel: &CancelToken,
) -> Result<MarkdownPreview, PreviewError> {
    if cancel.is_cancelled() {
        return Err(PreviewError::Cancelled);
    }

    let limit = cap_bytes.clamp(1, MAX_MARKDOWN_PREVIEW_BYTES);
    let mut buf = Vec::with_capacity(limit.min(64 * 1024));
    let mut chunk = [0u8; 32 * 1024];
    let mut pos = offset;

    while buf.len() < limit {
        if cancel.is_cancelled() {
            return Err(PreviewError::Cancelled);
        }
        let want = chunk.len().min(limit - buf.len());
        let n = reader.read_at(pos, &mut chunk[..want])?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        pos = pos.saturating_add(n as u64);
    }

    if looks_binary(&buf) {
        return Err(PreviewError::BinaryContent);
    }

    let window_bytes = buf.len();
    let byte_truncated = offset.saturating_add(window_bytes as u64) < total_size;
    let (encoding, decoded) = decode_bytes(&buf);
    drop(buf);

    let mut document = render_markdown_with_limits(&decoded, MarkdownLimits::default(), cancel)?;
    document.truncated |= byte_truncated;

    Ok(MarkdownPreview {
        encoding,
        total_size,
        window_offset: offset,
        window_bytes,
        truncated: document.truncated,
        document,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_api::FsError;

    struct BytesReader(Vec<u8>);

    impl ReadAt for BytesReader {
        fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, FsError> {
            let start = offset as usize;
            if start >= self.0.len() {
                return Ok(0);
            }
            let n = buf.len().min(self.0.len() - start);
            buf[..n].copy_from_slice(&self.0[start..start + n]);
            Ok(n)
        }
    }

    #[test]
    fn renders_headings_paragraphs_code_and_quotes() {
        let doc = render_markdown(
            "# Title\n\nHello **world** and `code`.\n\n```rust\nfn main() {}\n```\n\n> quoted\n\n---\n",
        );
        assert!(!doc.truncated);
        assert_eq!(
            doc.blocks[0],
            MarkdownBlock {
                kind: MarkdownBlockKind::Heading { level: 1 },
                text: "Title".into()
            }
        );
        assert_eq!(doc.blocks[1].kind, MarkdownBlockKind::Paragraph);
        assert_eq!(doc.blocks[1].text, "Hello world and `code`.");
        assert_eq!(
            doc.blocks[2],
            MarkdownBlock {
                kind: MarkdownBlockKind::CodeBlock {
                    language: Some("rust".into())
                },
                text: "fn main() {}".into()
            }
        );
        assert_eq!(
            doc.blocks[3],
            MarkdownBlock {
                kind: MarkdownBlockKind::Quote { depth: 1 },
                text: "quoted".into()
            }
        );
        assert_eq!(doc.blocks[4].kind, MarkdownBlockKind::Rule);
    }

    #[test]
    fn renders_links_images_and_lists() {
        let doc = render_markdown(
            "See [docs](https://example.test) and ![logo](img.png).\n\n- one\n- two\n\n1. first\n2. second\n",
        );
        let paragraph = &doc.blocks[0];
        assert_eq!(paragraph.kind, MarkdownBlockKind::Paragraph);
        assert_eq!(
            paragraph.text,
            "See docs (https://example.test) and ![logo](img.png)."
        );

        let items: Vec<&MarkdownBlock> = doc
            .blocks
            .iter()
            .filter(|b| matches!(b.kind, MarkdownBlockKind::ListItem { .. }))
            .collect();
        assert_eq!(items.len(), 4);
        assert_eq!(
            items[0].kind,
            MarkdownBlockKind::ListItem {
                ordered: false,
                index: 0,
                depth: 1
            }
        );
        assert_eq!(items[0].text, "one");
        assert_eq!(items[1].text, "two");
        assert_eq!(
            items[2].kind,
            MarkdownBlockKind::ListItem {
                ordered: true,
                index: 1,
                depth: 1
            }
        );
        assert_eq!(
            items[3].kind,
            MarkdownBlockKind::ListItem {
                ordered: true,
                index: 2,
                depth: 1
            }
        );
        assert_eq!(items[3].text, "second");
    }

    #[test]
    fn renders_tables_when_enabled() {
        let doc = render_markdown("| Name | Size |\n| --- | ---: |\n| a.txt | 12 |\n| b.txt | 34 |\n");
        let table = doc
            .blocks
            .iter()
            .find_map(|b| match &b.kind {
                MarkdownBlockKind::Table { headers, rows } => Some((headers, rows)),
                _ => None,
            })
            .expect("table block");
        assert_eq!(table.0, &vec!["Name".to_string(), "Size".to_string()]);
        assert_eq!(
            table.1,
            &vec![
                vec!["a.txt".to_string(), "12".to_string()],
                vec!["b.txt".to_string(), "34".to_string()]
            ]
        );
    }

    #[test]
    fn truncates_at_block_and_char_limits() {
        let source = "# A\n\npara one\n\npara two\n\npara three\n";
        let limits = MarkdownLimits {
            max_blocks: 2,
            max_chars: 1024,
        };
        let doc = render_markdown_with_limits(source, limits, &CancelToken::new()).unwrap();
        assert!(doc.truncated);
        assert_eq!(doc.blocks.len(), 2);

        let limits = MarkdownLimits {
            max_blocks: 100,
            max_chars: 3,
        };
        let doc = render_markdown_with_limits("abcdefghij", limits, &CancelToken::new()).unwrap();
        assert!(doc.truncated);
        assert_eq!(doc.plain_text(), "abc");
    }

    #[test]
    fn respects_cancel_token() {
        let cancel = CancelToken::new();
        cancel.cancel();
        let err =
            render_markdown_with_limits("# hi", MarkdownLimits::default(), &cancel).unwrap_err();
        assert!(matches!(err, PreviewError::Cancelled));
    }

    #[test]
    fn loads_bounded_window_and_rejects_binary() {
        let data = b"# Head\n\nBody text\n".to_vec();
        let len = data.len() as u64;
        let mut reader = BytesReader(data);
        let preview = load_markdown_preview(
            &mut reader,
            len,
            0,
            DEFAULT_MARKDOWN_PREVIEW_BYTES,
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(preview.encoding, DetectedEncoding::Utf8);
        assert_eq!(preview.window_bytes, len as usize);
        assert!(!preview.truncated);
        assert_eq!(preview.document.blocks[0].text, "Head");

        let data = b"# Head\n\nBody\n".to_vec();
        let len = data.len() as u64;
        let mut small = BytesReader(data);
        let preview = load_markdown_preview(&mut small, len, 0, 4, &CancelToken::new()).unwrap();
        assert_eq!(preview.window_bytes, 4);
        assert!(preview.truncated);

        let mut binary = BytesReader(b"# Head\x00\n".to_vec());
        let err = load_markdown_preview(
            &mut binary,
            8,
            0,
            DEFAULT_MARKDOWN_PREVIEW_BYTES,
            &CancelToken::new(),
        )
        .unwrap_err();
        assert!(matches!(err, PreviewError::BinaryContent));
    }

    #[test]
    fn plain_text_flattens_tables_and_rules() {
        let doc = render_markdown("| A | B |\n|---|---|\n| 1 | 2 |\n\n***\n");
        let text = doc.plain_text();
        assert!(text.contains("A | B"));
        assert!(text.contains("1 | 2"));
        assert!(text.contains("---"));
    }
}
