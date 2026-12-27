//! Bounded streaming XML event source over `quick-xml`.
//!
//! Only element starts/ends, text and resolved predefined/numeric references
//! are exposed as owned values, so callers can keep the stream across
//! `next_block` calls without borrowing the tokenizer buffer.
//!
//! Limits enforced here: XML element nesting depth and token size. Custom DTD
//! entities are never expanded (unknown references are returned literally),
//! which avoids entity-expansion bombs. DOCTYPE / DTD declarations are
//! rejected at parse time (they can be used for entity-expansion attacks).

use std::io::{BufReader, Read};

use quick_xml::Reader;
use quick_xml::encoding::Decoder;
use quick_xml::events::{BytesStart, Event};
use rfa_api::CancelToken;

use crate::ctx::Ctx;
use crate::error::DocsError;
use crate::limits::DocumentLimits;

/// Owned XML event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum XmlEvent {
    /// Opening tag (non-empty).
    Start {
        name: String,
        attrs: Vec<(String, String)>,
    },
    /// Self-closing tag.
    Empty {
        name: String,
        attrs: Vec<(String, String)>,
    },
    /// Closing tag.
    End { name: String },
    /// Character data (entities and CDATA resolved).
    Text(String),
}

/// Streaming XML tokenizer with depth/buffer/cancel guards.
pub(crate) struct XmlStream {
    reader: Reader<BufReader<Box<dyn Read>>>,
    buf: Vec<u8>,
    cancel: CancelToken,
    max_buffer: u64,
    max_depth: u64,
    depth: u64,
    finished: bool,
}

impl XmlStream {
    /// Create a stream using `limits.max_buffer_bytes` as the token cap.
    pub(crate) fn new<R: Read + 'static>(
        reader: R,
        limits: &DocumentLimits,
        cancel: &CancelToken,
    ) -> Self {
        Self::with_max_buffer(reader, limits, cancel, limits.max_buffer_bytes)
    }

    /// Create a stream with an explicit token cap (FB2 uses the entry cap so
    /// embedded base64 `<binary>` payloads do not trip the token limit).
    pub(crate) fn with_max_buffer<R: Read + 'static>(
        reader: R,
        limits: &DocumentLimits,
        cancel: &CancelToken,
        max_buffer: u64,
    ) -> Self {
        let cap = limits.read_chunk();
        let boxed: Box<dyn Read> = Box::new(reader);
        let reader = Reader::from_reader(BufReader::with_capacity(cap, boxed));
        Self {
            reader,
            buf: Vec::new(),
            cancel: cancel.clone(),
            max_buffer,
            max_depth: limits.max_depth,
            depth: 0,
            finished: false,
        }
    }

    /// Read the next meaningful event; `None` at end of document.
    pub(crate) fn next_event(&mut self) -> Result<Option<XmlEvent>, DocsError> {
        if self.finished {
            return Ok(None);
        }
        loop {
            if self.cancel.is_cancelled() {
                return Err(DocsError::Cancelled);
            }
            self.buf.clear();
            let decoder = self.reader.decoder().to_owned();
            let event = self
                .reader
                .read_event_into(&mut self.buf)
                .map_err(map_xml_error)?
                .into_owned();
            let buffer_len = self.buf.len() as u64;
            if buffer_len > self.max_buffer {
                return Err(DocsError::limit("xml_buffer", self.max_buffer));
            }
            match event {
                Event::Start(start) => {
                    let name = qname(&start);
                    let attrs = attrs_of(&start, decoder)?;
                    self.depth = self.depth.saturating_add(1);
                    if self.depth > self.max_depth {
                        return Err(DocsError::limit("depth", self.max_depth));
                    }
                    return Ok(Some(XmlEvent::Start { name, attrs }));
                }
                Event::Empty(start) => {
                    let name = qname(&start);
                    let attrs = attrs_of(&start, decoder)?;
                    return Ok(Some(XmlEvent::Empty { name, attrs }));
                }
                Event::End(end) => {
                    let name = String::from_utf8_lossy(end.name().as_ref()).into_owned();
                    self.depth = self.depth.saturating_sub(1);
                    return Ok(Some(XmlEvent::End { name }));
                }
                Event::Text(text) => {
                    let decoded = text
                        .decode()
                        .map_err(|err| DocsError::InvalidEncoding(err.to_string()))?;
                    if decoded.is_empty() {
                        continue;
                    }
                    return Ok(Some(XmlEvent::Text(decoded.into_owned())));
                }
                Event::CData(data) => {
                    let decoded = data
                        .decode()
                        .map_err(|err| DocsError::InvalidEncoding(err.to_string()))?;
                    if decoded.is_empty() {
                        continue;
                    }
                    return Ok(Some(XmlEvent::Text(decoded.into_owned())));
                }
                Event::GeneralRef(reference) => {
                    if reference.is_char_ref() {
                        let ch = reference
                            .resolve_char_ref()
                            .map_err(|err| DocsError::Xml(format!("character reference: {err}")))?;
                        if let Some(ch) = ch {
                            return Ok(Some(XmlEvent::Text(ch.to_string())));
                        }
                    }
                    let name = reference
                        .decode()
                        .map_err(|err| DocsError::InvalidEncoding(err.to_string()))?;
                    let resolved = match name.as_ref() {
                        "amp" => Some('&'),
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "quot" => Some('"'),
                        "apos" => Some('\''),
                        // Common HTML named entities used in EPUB/XHTML.
                        "nbsp" => Some('\u{00A0}'),
                        "mdash" => Some('\u{2014}'),
                        "ndash" => Some('\u{2013}'),
                        "hellip" => Some('\u{2026}'),
                        "lsquo" => Some('\u{2018}'),
                        "rsquo" => Some('\u{2019}'),
                        "ldquo" => Some('\u{201C}'),
                        "rdquo" => Some('\u{201D}'),
                        "copy" => Some('\u{00A9}'),
                        "reg" => Some('\u{00AE}'),
                        "trade" => Some('\u{2122}'),
                        "middot" => Some('\u{00B7}'),
                        "bullet" => Some('\u{2022}'),
                        _ => None,
                    };
                    let text = match resolved {
                        Some(ch) => ch.to_string(),
                        // Unknown/custom entity: keep literally, never expand.
                        None => format!("&{name};"),
                    };
                    return Ok(Some(XmlEvent::Text(text)));
                }
                Event::Comment(_) | Event::Decl(_) | Event::PI(_) => continue,
                Event::DocType(_) => {
                    return Err(DocsError::Xml("DOCTYPE declaration rejected".into()));
                }
                Event::Eof => {
                    self.finished = true;
                    return Ok(None);
                }
            }
        }
    }
}

fn map_xml_error(err: quick_xml::Error) -> DocsError {
    match err {
        quick_xml::Error::Io(io) => {
            if let Some(inner) = io.get_ref() {
                if let Some(docs) = inner.downcast_ref::<DocsError>() {
                    return docs.clone();
                }
            }
            DocsError::Io(io.to_string())
        }
        other => DocsError::Xml(other.to_string()),
    }
}

fn qname(start: &BytesStart<'_>) -> String {
    String::from_utf8_lossy(start.name().as_ref()).into_owned()
}

fn attrs_of(start: &BytesStart<'_>, decoder: Decoder) -> Result<Vec<(String, String)>, DocsError> {
    let mut out = Vec::new();
    for attr in start.attributes() {
        if out.len() >= 256 {
            return Err(DocsError::limit("xml_attrs", 256));
        }
        let attr = attr.map_err(|err| DocsError::Xml(err.to_string()))?;
        let key = String::from_utf8_lossy(attr.key.as_ref()).into_owned();
        let value = attr
            .decoded_and_normalized_value(quick_xml::XmlVersion::Implicit1_0, decoder)
            .map_err(|err| DocsError::Xml(err.to_string()))?
            .into_owned();
        out.push((key, value));
    }
    Ok(out)
}

/// Local part of a qualified XML name (`w:p` -> `p`).
pub(crate) fn local(name: &str) -> &str {
    match name.rsplit_once(':') {
        Some((_, local)) => local,
        None => name,
    }
}

/// Find an attribute by local name (case-sensitive), ignoring its prefix.
pub(crate) fn attr<'a>(attrs: &'a [(String, String)], local_name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(key, _)| local(key) == local_name)
        .map(|(_, value)| value.as_str())
}

/// Find an attribute by its exact qualified name (e.g. `r:id` when both `id`
/// and `r:id` are present on the same element).
pub(crate) fn attr_exact<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

/// Read the text content of the currently open element (until its matching
/// `End`), bounded by the context's text budget.
pub(crate) fn read_element_text(xml: &mut XmlStream, ctx: &Ctx) -> Result<String, DocsError> {
    let mut out = String::new();
    let mut inner = 0usize;
    loop {
        ctx.check_cancel()?;
        let Some(event) = xml.next_event()? else {
            return Err(DocsError::Malformed(
                "xml: unexpected end of file inside element".into(),
            ));
        };
        match event {
            XmlEvent::Text(text) => ctx.push_text(&mut out, &text, "text_bytes")?,
            XmlEvent::Start { .. } => inner += 1,
            XmlEvent::End { .. } => {
                if inner == 0 {
                    return Ok(out);
                }
                inner -= 1;
            }
            XmlEvent::Empty { .. } => {}
        }
    }
}

/// Parse `dc:title` / `dc:creator` (and `meta:initial-creator`) from a small
/// OOXML/ODF metadata XML entry, e.g. `docProps/core.xml` or `meta.xml`.
pub(crate) fn parse_dc_meta(
    zip: &mut crate::zipdoc::ZipDoc,
    path: &str,
    ctx: &Ctx,
    meta: &mut crate::types::DocumentMeta,
) -> Result<(), DocsError> {
    let Some(stream) = zip.open_entry_by_name(path)? else {
        return Ok(());
    };
    let mut xml = XmlStream::new(stream, &ctx.limits, &ctx.cancel);
    loop {
        ctx.check_cancel()?;
        let Some(event) = xml.next_event()? else {
            break;
        };
        if let XmlEvent::Start { name, .. } = event {
            let local_name = local(&name).to_string();
            if matches!(local_name.as_str(), "title" | "creator" | "initial-creator") {
                let text = crate::ctx::collapse_ws(&read_element_text(&mut xml, ctx)?);
                if text.is_empty() {
                    continue;
                }
                match local_name.as_str() {
                    "title" => {
                        if meta.title.is_none() {
                            meta.title = Some(text);
                        }
                    }
                    "creator" => {
                        if meta.author.is_none() {
                            meta.author = Some(text);
                        }
                    }
                    "initial-creator" => {
                        if meta.author.is_none() {
                            meta.author = Some(text);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(())
}
