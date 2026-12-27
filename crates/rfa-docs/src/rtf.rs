//! Basic streaming RTF reader.
//!
//! Handles the common subset needed for readable text: groups, ignorable
//! destinations (`\*`, font/colour tables, `\info`, pictures, ...), paragraph
//! breaks (`\par`), line/tab breaks, hex escapes with a selectable ANSI
//! codepage (`\ansicpgN`), `\uN` Unicode escapes (skipping one fallback
//! character), basic typographic control words, and simple heading/list
//! detection (`\outlinelevelN`, `\sN` 1..=6, `\lsN`).
//!
//! Formatting (bold/italic/size) is not represented in [`BlockKind`] yet;
//! tables are flattened into paragraphs. See `docs/initial-code/rfa-docs.md`.

use std::collections::VecDeque;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use encoding_rs::{
    BIG5, EUC_KR, Encoding, GBK, SHIFT_JIS, UTF_8, WINDOWS_1250, WINDOWS_1251, WINDOWS_1252,
    WINDOWS_1253, WINDOWS_1254, WINDOWS_1255, WINDOWS_1256, WINDOWS_1257, WINDOWS_1258,
};
use rfa_api::CancelToken;

use crate::ctx::{Ctx, LimitedRead, check_cancel, map_io_error};
use crate::error::DocsError;
use crate::types::{Block, BlockKind, DocumentKind, DocumentMeta};

/// Buffered byte source with peek/lookahead and cancellation.
struct ByteSource {
    reader: Box<dyn Read>,
    buf: Vec<u8>,
    pos: usize,
    eof: bool,
    cancel: CancelToken,
    chunk: usize,
}

impl ByteSource {
    fn new(reader: Box<dyn Read>, ctx: &Ctx) -> Self {
        Self {
            reader,
            buf: Vec::new(),
            pos: 0,
            eof: false,
            cancel: ctx.cancel.clone(),
            chunk: ctx.limits.read_chunk(),
        }
    }

    fn compact(&mut self) {
        if self.pos >= self.buf.len() {
            self.buf.clear();
            self.pos = 0;
        } else if self.pos >= 4096 {
            self.buf.drain(..self.pos);
            self.pos = 0;
        }
    }

    fn ensure(&mut self, n: usize) -> Result<(), DocsError> {
        if self.buf.len().saturating_sub(self.pos) >= n {
            return Ok(());
        }
        self.compact();
        while self.buf.len().saturating_sub(self.pos) < n && !self.eof {
            check_cancel(&self.cancel)?;
            let mut tmp = vec![0u8; self.chunk.max(n)];
            let read = loop {
                match self.reader.read(&mut tmp) {
                    Ok(read) => break read,
                    Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(err) => return Err(map_io_error(err)),
                }
            };
            if read == 0 {
                self.eof = true;
                break;
            }
            tmp.truncate(read);
            self.buf.extend_from_slice(&tmp);
        }
        Ok(())
    }

    fn peek(&mut self) -> Result<Option<u8>, DocsError> {
        self.ensure(1)?;
        if self.pos < self.buf.len() {
            Ok(Some(self.buf[self.pos]))
        } else {
            Ok(None)
        }
    }

    fn next(&mut self) -> Result<Option<u8>, DocsError> {
        match self.peek()? {
            Some(byte) => {
                self.pos += 1;
                Ok(Some(byte))
            }
            None => Ok(None),
        }
    }

    fn skip(&mut self, mut count: u64) -> Result<(), DocsError> {
        while count > 0 {
            check_cancel(&self.cancel)?;
            let available = (self.buf.len().saturating_sub(self.pos)) as u64;
            if available > 0 {
                let take = available.min(count) as usize;
                self.pos += take;
                count -= take as u64;
                continue;
            }
            if self.eof {
                break;
            }
            self.compact();
            self.ensure(1)?;
            if self.pos >= self.buf.len() && self.eof {
                break;
            }
        }
        Ok(())
    }
}

enum Token {
    Open,
    Close,
    Word {
        word: String,
        param: Option<i32>,
        symbol: bool,
    },
    Hex(u8),
    Byte(u8),
    Eof,
}

#[derive(Clone, Copy)]
struct GroupState {
    skip: bool,
    uc: u32,
}

/// RTF reader.
pub struct RtfReader {
    ctx: Ctx,
    meta: DocumentMeta,
    src: Option<ByteSource>,
    out: VecDeque<BlockKind>,
    done: bool,
    text: String,
    heading: u8,
    list: bool,
    stack: Vec<GroupState>,
    skip: bool,
    codepage: &'static Encoding,
    hex: Vec<u8>,
    /// Fallback characters that follow each `\u` escape (`\ucN`, scoped to the group).
    uc: u32,
    /// Fallback characters still to be dropped after the last `\u`.
    fallback_left: u32,
}

impl RtfReader {
    pub(crate) fn new(path: &Path, ctx: Ctx) -> Result<Self, DocsError> {
        let file = File::open(path)?;
        let limited: LimitedRead<File> =
            ctx.limited(file, ctx.limits.max_entry_bytes, "entry_bytes");
        let mut source = ByteSource::new(Box::new(limited), &ctx);
        // Skip an optional UTF-8 BOM before "{\rtf".
        source.ensure(3)?;
        if source.buf[source.pos..].starts_with(&[0xEF, 0xBB, 0xBF]) {
            source.pos += 3;
        }
        Ok(Self {
            meta: DocumentMeta::new(DocumentKind::Rtf),
            ctx,
            src: Some(source),
            out: VecDeque::new(),
            done: false,
            text: String::new(),
            heading: 0,
            list: false,
            stack: Vec::new(),
            skip: false,
            codepage: WINDOWS_1252,
            hex: Vec::new(),
            uc: 1,
            fallback_left: 0,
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
        self.src = None;
        self.out.clear();
        self.text = String::new();
        self.hex.clear();
        self.done = true;
    }

    fn tokenize(src: &mut ByteSource, cancel: &CancelToken) -> Result<Token, DocsError> {
        loop {
            check_cancel(cancel)?;
            let Some(byte) = src.next()? else {
                return Ok(Token::Eof);
            };
            match byte {
                b'{' => return Ok(Token::Open),
                b'}' => return Ok(Token::Close),
                b'\\' => {
                    let Some(next) = src.next()? else {
                        return Ok(Token::Eof);
                    };
                    if next.is_ascii_alphabetic() {
                        let mut word = String::new();
                        word.push(next as char);
                        while let Some(peek) = src.peek()? {
                            if peek.is_ascii_alphabetic() {
                                let _ = src.next()?;
                                word.push(peek as char);
                            } else {
                                break;
                            }
                        }
                        let mut param: Option<i32> = None;
                        let mut negative = false;
                        if let Some(peek) = src.peek()? {
                            if peek == b'-' {
                                negative = true;
                                let _ = src.next()?;
                            }
                            if matches!(src.peek()?, Some(b'0'..=b'9')) {
                                let mut value: i64 = 0;
                                let mut digits = 0;
                                while let Some(peek) = src.peek()? {
                                    if peek.is_ascii_digit() {
                                        let _ = src.next()?;
                                        if digits < 10 {
                                            value = value * 10 + (peek - b'0') as i64;
                                            digits += 1;
                                        }
                                    } else {
                                        break;
                                    }
                                }
                                if negative {
                                    value = -value;
                                }
                                param = Some(value.clamp(i32::MIN as i64, i32::MAX as i64) as i32);
                            } else if negative {
                                // Lone '-' is a control symbol, not a word param.
                                return Ok(Token::Byte(b'-'));
                            }
                        }
                        // A single space terminates a control word and is not text.
                        if src.peek()? == Some(b' ') {
                            let _ = src.next()?;
                        }
                        return Ok(Token::Word {
                            word,
                            param,
                            symbol: false,
                        });
                    }
                    return match next {
                        b'\'' => {
                            let hi = src.next()?.and_then(hex_digit);
                            let lo = src.next()?.and_then(hex_digit);
                            match (hi, lo) {
                                (Some(hi), Some(lo)) => Ok(Token::Hex((hi << 4) | lo)),
                                _ => Err(DocsError::Malformed("rtf: invalid hex escape".into())),
                            }
                        }
                        other => Ok(Token::Word {
                            word: (other as char).to_string(),
                            param: None,
                            symbol: true,
                        }),
                    };
                }
                b'\r' | b'\n' => continue,
                other => return Ok(Token::Byte(other)),
            }
        }
    }

    fn flush_hex(&mut self) -> Result<(), DocsError> {
        if self.hex.is_empty() {
            return Ok(());
        }
        let bytes = std::mem::take(&mut self.hex);
        if self.skip {
            return Ok(());
        }
        let (decoded, _had_errors) = self.codepage.decode_without_bom_handling(&bytes);
        self.ctx.push_text(&mut self.text, &decoded, "text_bytes")
    }

    fn push_char(&mut self, ch: char) -> Result<(), DocsError> {
        let mut buf = [0u8; 4];
        self.ctx
            .push_text(&mut self.text, ch.encode_utf8(&mut buf), "text_bytes")
    }

    fn push_str(&mut self, text: &str) -> Result<(), DocsError> {
        self.ctx.push_text(&mut self.text, text, "text_bytes")
    }

    fn finish_paragraph(&mut self) {
        let raw = std::mem::take(&mut self.text);
        let trimmed = raw.trim_matches(|ch: char| ch.is_whitespace() || ch == '\u{00A0}');
        if !trimmed.is_empty() {
            let text = trimmed.to_string();
            if self.heading > 0 {
                self.out.push_back(BlockKind::Heading {
                    level: self.heading.min(6),
                    text,
                });
            } else if self.list {
                self.out.push_back(BlockKind::ListItem {
                    ordered: false,
                    level: 1,
                    text,
                });
            } else {
                self.out.push_back(BlockKind::Paragraph(text));
            }
        }
        self.heading = 0;
        self.list = false;
    }

    fn parse_step(&mut self) -> Result<bool, DocsError> {
        self.ctx.check_cancel()?;
        let Some(src) = self.src.as_mut() else {
            return Ok(true);
        };
        let token = Self::tokenize(src, &self.ctx.cancel)?;
        if self.fallback_left > 0 {
            match &token {
                Token::Byte(_) | Token::Hex(_) => {
                    self.fallback_left -= 1;
                    return Ok(false);
                }
                _ => self.fallback_left = 0,
            }
        }
        if !matches!(token, Token::Hex(_)) {
            self.flush_hex()?;
        }
        match token {
            Token::Open => {
                self.stack.push(GroupState {
                    skip: self.skip,
                    uc: self.uc,
                });
            }
            Token::Close => {
                let state = self.stack.pop();
                self.skip = state.is_some_and(|state| state.skip);
                self.uc = state.map_or(1, |state| state.uc);
            }
            Token::Hex(byte) => {
                if !self.skip {
                    if self.hex.len() as u64 >= self.ctx.limits.max_buffer_bytes {
                        return Err(DocsError::limit(
                            "text_bytes",
                            self.ctx.limits.max_buffer_bytes,
                        ));
                    }
                    self.hex.push(byte);
                }
            }
            Token::Byte(byte) => {
                if !self.skip {
                    if byte < 0x80 {
                        self.push_char(byte as char)?;
                    } else {
                        // Raw high bytes are decoded with the active codepage.
                        self.hex.push(byte);
                    }
                }
            }
            Token::Word {
                word,
                param,
                symbol,
            } => {
                // `\binN` must skip raw bytes even inside a skipped group so
                // binary data cannot inject stray group braces.
                if !symbol && word == "bin" {
                    let count = param.unwrap_or(0).max(0) as u64;
                    if let Some(src) = self.src.as_mut() {
                        src.skip(count)?;
                    }
                    return Ok(false);
                }
                if self.skip {
                    return Ok(false);
                }
                if symbol {
                    match word.as_str() {
                        "*" => self.skip = true,
                        "\\" => self.push_char('\\')?,
                        "{" => self.push_char('{')?,
                        "}" => self.push_char('}')?,
                        "~" => self.push_char('\u{00A0}')?,
                        "_" => self.push_char('-')?,
                        "-" => {}
                        _ => {}
                    }
                    return Ok(false);
                }
                match word.as_str() {
                    "par" | "sect" => self.finish_paragraph(),
                    "page" => {
                        self.finish_paragraph();
                        self.out.push_back(BlockKind::PageBreak);
                    }
                    "line" => self.push_char('\n')?,
                    "tab" => self.push_char('\t')?,
                    "pard" => {
                        self.heading = 0;
                        self.list = false;
                    }
                    "plain" => {}
                    "s" => {
                        if let Some(level) = param
                            && (1..=6).contains(&level)
                            && self.heading == 0
                        {
                            self.heading = level as u8;
                        }
                    }
                    "outlinelevel" => {
                        if let Some(level) = param
                            && (0..=8).contains(&level)
                            && self.heading == 0
                        {
                            self.heading = (level + 1).min(6) as u8;
                        }
                    }
                    "ls" => self.list = true,
                    "bullet" => self.push_char('\u{2022}')?,
                    "emdash" => self.push_str("\u{2014}")?,
                    "endash" => self.push_str("\u{2013}")?,
                    "lquote" => self.push_char('\u{2018}')?,
                    "rquote" => self.push_char('\u{2019}')?,
                    "ldblquote" => self.push_char('\u{201C}')?,
                    "rdblquote" => self.push_char('\u{201D}')?,
                    "emspace" | "enspace" | "qmspace" => self.push_char(' ')?,
                    "u" => {
                        if let Some(value) = param {
                            let code = if value < 0 { value + 65536 } else { value };
                            let ch = char::from_u32(code as u32)
                                .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
                                .unwrap_or('\u{FFFD}');
                            // Surrogate halves are replaced; pairs are rare in
                            // RTF which predates non-BMP code points.
                            self.push_char(ch)?;
                            self.fallback_left = self.uc;
                        }
                    }
                    "uc" => self.uc = param.unwrap_or(1).max(0) as u32,
                    "ansicpg" => {
                        if let Some(cp) = param
                            && let Some(encoding) = encoding_for_codepage(cp)
                        {
                            self.codepage = encoding;
                        }
                    }
                    "fonttbl" | "colortbl" | "stylesheet" | "info" | "pict" | "object"
                    | "header" | "headerl" | "headerr" | "headerf" | "footer" | "footerl"
                    | "footerr" | "footerf" | "footnote" | "annotation" | "listtable"
                    | "listoverridetable" | "revtbl" | "rsidtbl" | "generator" | "xmlnstbl"
                    | "themedata" | "colorschememapping" | "latentstyles" | "datastore"
                    | "fldinst" | "fldpriv" | "filetbl" | "pgdsctbl" | "nonshppict" | "shpinst"
                    | "shprslt" | "shppict" => {
                        self.skip = true;
                    }
                    "pntext" | "listtext" => {
                        self.list = true;
                        self.skip = true;
                    }
                    _ => {}
                }
            }
            Token::Eof => {
                self.flush_hex()?;
                self.finish_paragraph();
                self.src = None;
                self.done = true;
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Next paragraph / heading / list item / page break.
    pub fn next_block(&mut self) -> Result<Option<Block>, DocsError> {
        loop {
            self.ctx.check_cancel()?;
            if let Some(kind) = self.out.pop_front() {
                return self.ctx.emit_kind(kind);
            }
            if self.done || self.src.is_none() {
                return Ok(None);
            }
            let eof = self.parse_step()?;
            if let Some(kind) = self.out.pop_front() {
                return self.ctx.emit_kind(kind);
            }
            if eof && self.out.is_empty() {
                return Ok(None);
            }
        }
    }
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn encoding_for_codepage(cp: i32) -> Option<&'static Encoding> {
    match cp {
        65001 => Some(UTF_8),
        1250 => Some(WINDOWS_1250),
        1251 => Some(WINDOWS_1251),
        1252 => Some(WINDOWS_1252),
        1253 => Some(WINDOWS_1253),
        1254 => Some(WINDOWS_1254),
        1255 => Some(WINDOWS_1255),
        1256 => Some(WINDOWS_1256),
        1257 => Some(WINDOWS_1257),
        1258 => Some(WINDOWS_1258),
        932 => Some(SHIFT_JIS),
        936 => Some(GBK),
        949 => Some(EUC_KR),
        950 => Some(BIG5),
        _ => None,
    }
}
