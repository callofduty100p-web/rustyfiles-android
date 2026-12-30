//! Wire format shared by the Rust bridge and the Java shim.
//!
//! Every Java call that returns structured data returns a `String` of records:
//! fields are separated by a tab, records end with a newline, and a field
//! escapes `\` as `\\`, newline as `\n`, tab as `\t` and carriage return as
//! `\r`. The Java helper `Bridge.esc`/`Bridge.rec` mirrors [`escape_field`] /
//! [`encode_record`]. Listing pages start with a header line `D` (done) or `M`
//! (more pages follow).

use rfa_api::{FsError, Kind, Mode, SmallText, Volume, VolumeKind};

use crate::native::{ListPage, ListRecord};

pub const PAGE_DONE: &str = "D";
pub const PAGE_MORE: &str = "M";

pub fn escape_field(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    for ch in field.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

pub fn unescape_field(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    let mut chars = field.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Encodes one record (always newline-terminated).
pub fn encode_record(fields: &[&str]) -> String {
    let mut out = String::new();
    for (i, field) in fields.iter().enumerate() {
        if i > 0 {
            out.push('\t');
        }
        out.push_str(&escape_field(field));
    }
    out.push('\n');
    out
}

/// Decodes a sequence of records produced by `encode_record` / Java `rec`.
pub fn decode_records(text: &str) -> Vec<Vec<String>> {
    if text.is_empty() {
        return Vec::new();
    }
    let body = text.strip_suffix('\n').unwrap_or(text);
    body.split('\n')
        .map(|line| line.split('\t').map(unescape_field).collect())
        .collect()
}

pub fn kind_wire(kind: Kind) -> &'static str {
    match kind {
        Kind::Dir => "d",
        Kind::File => "f",
        _ => "o",
    }
}

pub fn kind_from_wire(field: &str) -> Result<Kind, FsError> {
    match field {
        "d" => Ok(Kind::Dir),
        "f" => Ok(Kind::File),
        "o" => Ok(Kind::Other),
        _ => Err(FsError::Other(
            format!("unknown SAF kind field: {field}").into(),
        )),
    }
}

/// Android `ContentResolver.openFileDescriptor` mode strings.
pub fn mode_wire(mode: Mode) -> &'static str {
    match mode {
        Mode::Read => "r",
        // Since Android 10 a bare "w" need not truncate, leaving old bytes behind.
        Mode::WriteTruncate => "wt",
        Mode::WriteAppend => "wa",
        Mode::ReadWrite => "rw",
    }
}

pub fn volume_kind_wire(kind: VolumeKind) -> &'static str {
    match kind {
        VolumeKind::Internal => "internal",
        VolumeKind::SdCard => "sdcard",
        VolumeKind::Usb => "usb",
        VolumeKind::Other => "other",
    }
}

pub fn volume_kind_from_wire(field: &str) -> VolumeKind {
    match field {
        "internal" => VolumeKind::Internal,
        "sdcard" => VolumeKind::SdCard,
        "usb" => VolumeKind::Usb,
        _ => VolumeKind::Other,
    }
}

pub fn encode_volumes(volumes: &[Volume]) -> String {
    let mut out = String::new();
    for volume in volumes {
        out.push_str(&encode_record(&[
            &volume.id,
            &volume.label,
            volume_kind_wire(volume.kind),
        ]));
    }
    out
}

pub fn decode_volumes(text: &str) -> Result<Vec<Volume>, FsError> {
    let mut volumes = Vec::new();
    for fields in decode_records(text) {
        if fields.len() != 3 {
            return Err(malformed("volume", fields.len(), 3));
        }
        volumes.push(Volume {
            id: fields[0].clone(),
            label: fields[1].clone(),
            kind: volume_kind_from_wire(&fields[2]),
        });
    }
    Ok(volumes)
}

pub fn encode_list_record(record: &ListRecord) -> String {
    encode_record(&[
        &record.name,
        kind_wire(record.kind),
        &record.size.to_string(),
        &record.modified_ms.to_string(),
        &record.mime,
    ])
}

fn decode_list_fields(fields: &[String]) -> Result<ListRecord, FsError> {
    if fields.len() != 5 {
        return Err(malformed("list record", fields.len(), 5));
    }
    let kind = kind_from_wire(&fields[1])?;
    let size = fields[2]
        .parse::<u64>()
        .map_err(|_| FsError::Other(format!("bad size field: {}", fields[2]).into()))?;
    let modified_ms = fields[3]
        .parse::<i64>()
        .map_err(|_| FsError::Other(format!("bad modified field: {}", fields[3]).into()))?;
    Ok(ListRecord {
        name: fields[0].clone(),
        kind,
        size,
        modified_ms,
        mime: fields[4].clone(),
    })
}

pub fn encode_page(page: &ListPage) -> String {
    let mut out = String::new();
    out.push_str(if page.done { PAGE_DONE } else { PAGE_MORE });
    out.push('\n');
    for record in &page.records {
        out.push_str(&encode_list_record(record));
    }
    out
}

pub fn decode_page(text: &str) -> Result<ListPage, FsError> {
    let (header, rest) = text
        .split_once('\n')
        .ok_or_else(|| FsError::Other("malformed SAF page: missing header".into()))?;
    let done = match header {
        PAGE_DONE => true,
        PAGE_MORE => false,
        other => {
            return Err(FsError::Other(
                format!("malformed SAF page header: {other}").into(),
            ));
        }
    };
    let mut records = Vec::new();
    for fields in decode_records(rest) {
        records.push(decode_list_fields(&fields)?);
    }
    Ok(ListPage { records, done })
}

pub fn encode_stat(record: &ListRecord) -> String {
    encode_record(&[
        kind_wire(record.kind),
        &record.size.to_string(),
        &record.modified_ms.to_string(),
        &record.mime,
    ])
}

pub fn decode_stat(text: &str) -> Result<ListRecord, FsError> {
    let mut records = decode_records(text);
    if records.len() != 1 {
        return Err(malformed("stat record", records.len(), 1));
    }
    let fields = records.remove(0);
    if fields.len() != 4 {
        return Err(malformed("stat fields", fields.len(), 4));
    }
    let kind = kind_from_wire(&fields[0])?;
    let size = fields[1]
        .parse::<u64>()
        .map_err(|_| FsError::Other(format!("bad stat size: {}", fields[1]).into()))?;
    let modified_ms = fields[2]
        .parse::<i64>()
        .map_err(|_| FsError::Other(format!("bad stat modified: {}", fields[2]).into()))?;
    Ok(ListRecord {
        name: String::new(),
        kind,
        size,
        modified_ms,
        mime: fields[3].clone(),
    })
}

pub fn encode_string_list(items: &[String]) -> String {
    let mut out = String::new();
    for item in items {
        out.push_str(&encode_record(&[item]));
    }
    out
}

pub fn decode_string_list(text: &str) -> Result<Vec<String>, FsError> {
    let mut items = Vec::new();
    for fields in decode_records(text) {
        if fields.len() != 1 {
            return Err(malformed("string list record", fields.len(), 1));
        }
        items.push(fields[0].clone());
    }
    Ok(items)
}

/// Converts a SAF listing/stat record to `rfa-api` metadata.
pub fn meta_from_record(record: &ListRecord) -> rfa_api::Meta {
    let hidden = if record.name.starts_with('.') {
        rfa_api::attrs::HIDDEN
    } else {
        0
    };
    rfa_api::Meta {
        kind: record.kind,
        size: record.size,
        modified_ms: record.modified_ms,
        created_ms: 0,
        attributes: hidden,
        mime: SmallText::new(&record.mime),
    }
}

fn malformed(what: &str, got: usize, want: usize) -> FsError {
    FsError::Other(format!("malformed {what}: got {got} fields, expected {want}").into())
}
