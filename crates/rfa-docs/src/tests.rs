//! Unit tests using synthetic minimal documents built in temporary
//! directories. No real user files are touched and no network is used.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use rfa_api::CancelToken;

use crate::*;

fn temp_dir() -> tempfile::TempDir {
    tempfile::tempdir().expect("create temp dir")
}

fn write_file(dir: &Path, name: &str, data: &[u8]) -> PathBuf {
    let path = dir.join(name);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dir");
    }
    fs::write(&path, data).expect("write file");
    path
}

fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let cursor = std::io::Cursor::new(Vec::new());
    let mut writer = zip::ZipWriter::new(cursor);
    for (name, data) in entries {
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        writer.start_file(*name, options).expect("start zip entry");
        writer.write_all(data).expect("write zip entry");
    }
    let cursor = writer.finish().expect("finish zip");
    cursor.into_inner()
}

fn write_zip(dir: &Path, name: &str, entries: &[(&str, &[u8])]) -> PathBuf {
    write_file(dir, name, &zip_bytes(entries))
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// Hand-built stored ZIP for hostile cases (encrypted flag, `..` entry names).
fn raw_stored_zip(entries: &[(&str, &[u8], bool, u16)]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    let mut count: u16 = 0;
    for (name, data, encrypted, method) in entries {
        let offset = out.len() as u32;
        let crc = crc32(data);
        let name_bytes = name.as_bytes();
        let flags: u16 = if *encrypted { 0x0001 } else { 0x0800 };
        let size = data.len() as u32;

        // Local file header.
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        // Central directory header.
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&flags.to_le_bytes());
        central.extend_from_slice(&method.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
        count += 1;
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    // End of central directory.
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn collect(reader: &mut DocumentReader) -> Vec<Block> {
    let mut blocks = Vec::new();
    loop {
        match reader.next_block().expect("next_block should succeed") {
            Some(block) => blocks.push(block),
            None => break,
        }
    }
    blocks
}

fn kinds(blocks: &[Block]) -> Vec<BlockKind> {
    blocks.iter().map(|block| block.kind.clone()).collect()
}

fn para(text: &str) -> BlockKind {
    BlockKind::Paragraph(text.to_string())
}

fn heading(level: u8, text: &str) -> BlockKind {
    BlockKind::Heading {
        level,
        text: text.to_string(),
    }
}

fn list_item(ordered: bool, level: u8, text: &str) -> BlockKind {
    BlockKind::ListItem {
        ordered,
        level,
        text: text.to_string(),
    }
}

fn row(cells: &[&str]) -> BlockKind {
    BlockKind::TableRow {
        cells: cells.iter().map(|cell| cell.to_string()).collect(),
    }
}

fn sheet_start(index: usize, name: &str) -> BlockKind {
    BlockKind::SheetStart {
        index,
        name: name.to_string(),
    }
}

fn image(name: &str, size: u64) -> BlockKind {
    BlockKind::ImageRef {
        name: name.to_string(),
        size,
    }
}

#[test]
fn limits_are_clamped_to_hard_bounds() {
    let clamped = DocumentLimits {
        max_entry_bytes: u64::MAX,
        max_total_bytes: u64::MAX,
        max_buffer_bytes: u64::MAX,
        max_blocks: u64::MAX,
        max_entries: u64::MAX,
        max_depth: u64::MAX,
        max_rows: u64::MAX,
        max_cells: u64::MAX,
        max_columns: u64::MAX,
        max_shared_bytes: u64::MAX,
    }
    .clamped();
    assert_eq!(clamped.max_entry_bytes, HARD_MAX_ENTRY_BYTES);
    assert_eq!(clamped.max_total_bytes, HARD_MAX_TOTAL_BYTES);
    assert_eq!(clamped.max_buffer_bytes, HARD_MAX_BUFFER_BYTES);
    assert_eq!(clamped.max_blocks, HARD_MAX_BLOCKS);
    assert_eq!(clamped.max_entries, HARD_MAX_ENTRIES);
    assert_eq!(clamped.max_depth, HARD_MAX_DEPTH);
    assert_eq!(clamped.max_rows, HARD_MAX_ROWS);
    assert_eq!(clamped.max_cells, HARD_MAX_CELLS);
    assert_eq!(clamped.max_columns, HARD_MAX_COLUMNS);
    assert_eq!(clamped.max_shared_bytes, HARD_MAX_SHARED_BYTES);

    let defaults = DocumentLimits::default();
    assert_eq!(defaults.clone().clamped(), defaults);
}

#[test]
fn kind_detection_from_extension_and_path() {
    assert_eq!(
        DocumentKind::from_extension("DOCX"),
        Some(DocumentKind::Docx)
    );
    assert_eq!(
        DocumentKind::from_extension(".md"),
        Some(DocumentKind::Markdown)
    );
    assert_eq!(DocumentKind::from_extension("sheet.xlsx"), None);
    assert_eq!(
        DocumentKind::from_path("/tmp/a/b.ods"),
        Some(DocumentKind::Ods)
    );
    assert_eq!(DocumentKind::from_path("TSV"), None);
    assert_eq!(DocumentKind::from_extension("tsv"), Some(DocumentKind::Tsv));
    assert_eq!(DocumentKind::from_extension("bin"), None);
    assert!(DocumentKind::Docx.is_zip_package());
    assert!(DocumentKind::Xlsx.is_spreadsheet());
    assert!(!DocumentKind::PlainText.is_zip_package());
}

#[test]
fn plain_text_and_markdown_stream_blocks() {
    let dir = temp_dir();
    let cancel = CancelToken::new();

    let txt = write_file(dir.path(), "notes.txt", b"first line\r\n\r\nsecond line\n");
    let mut reader = DocumentReader::open(&txt, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(reader.kind(), DocumentKind::PlainText);
    assert_eq!(
        kinds(&collect(&mut reader)),
        vec![para("first line"), para("second line")]
    );
    assert_eq!(reader.blocks_emitted(), 2);
    assert!(reader.next_block().unwrap().is_none());

    let md = write_file(
        dir.path(),
        "doc.md",
        b"# Heading\n\n- bullet\n1. numbered\nplain text\n",
    );
    let mut reader = DocumentReader::open(&md, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(reader.kind(), DocumentKind::Markdown);
    assert_eq!(
        kinds(&collect(&mut reader)),
        vec![
            heading(1, "Heading"),
            list_item(false, 1, "bullet"),
            list_item(true, 1, "numbered"),
            para("plain text"),
        ]
    );
}

#[test]
fn text_stream_handles_bom_and_utf16() {
    let dir = temp_dir();
    let cancel = CancelToken::new();

    let utf8 = write_file(
        dir.path(),
        "bom.txt",
        &[0xEF, 0xBB, 0xBF, b'h', b'i', b'\n'],
    );
    let mut reader = DocumentReader::open(&utf8, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(kinds(&collect(&mut reader)), vec![para("hi")]);

    let mut utf16 = vec![0xFF, 0xFE];
    for unit in "a\nb\n".encode_utf16() {
        utf16.extend_from_slice(&unit.to_le_bytes());
    }
    let path = write_file(dir.path(), "u16.txt", &utf16);
    let mut reader = DocumentReader::open(&path, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(kinds(&collect(&mut reader)), vec![para("a"), para("b")]);
}

#[test]
fn text_limits_are_enforced() {
    let dir = temp_dir();
    let cancel = CancelToken::new();

    let path = write_file(dir.path(), "long.txt", b"abcdefghij\n");
    let limits = DocumentLimits {
        max_buffer_bytes: 8,
        ..Default::default()
    };
    let mut reader = DocumentReader::open(&path, limits, &cancel).unwrap();
    let err = reader.next_block().unwrap_err();
    assert!(
        matches!(
            err,
            DocsError::LimitExceeded {
                what: "line_bytes",
                limit: 8
            }
        ),
        "{err:?}"
    );

    let path = write_file(dir.path(), "blocks.txt", b"one\ntwo\n");
    let limits = DocumentLimits {
        max_blocks: 1,
        ..Default::default()
    };
    let mut reader = DocumentReader::open(&path, limits, &cancel).unwrap();
    assert_eq!(reader.next_block().unwrap().unwrap().kind, para("one"));
    let err = reader.next_block().unwrap_err();
    assert!(
        matches!(
            err,
            DocsError::LimitExceeded {
                what: "blocks",
                limit: 1
            }
        ),
        "{err:?}"
    );

    let path = write_file(dir.path(), "big.txt", b"abcdefghij\n");
    let limits = DocumentLimits {
        max_entry_bytes: 4,
        ..Default::default()
    };
    let mut reader = DocumentReader::open(&path, limits, &cancel).unwrap();
    let err = reader.next_block().unwrap_err();
    assert!(
        matches!(
            err,
            DocsError::LimitExceeded {
                what: "entry_bytes",
                limit: 4
            }
        ),
        "{err:?}"
    );
}

#[test]
fn cancellation_before_and_between_blocks() {
    let dir = temp_dir();
    let path = write_file(dir.path(), "cancel.txt", b"one\ntwo\nthree\n");

    let cancel = CancelToken::new();
    cancel.cancel();
    let err = DocumentReader::open(&path, DocumentLimits::default(), &cancel)
        .err()
        .expect("cancelled open");
    assert!(err.is_cancelled());

    let cancel = CancelToken::new();
    let mut reader = DocumentReader::open(&path, DocumentLimits::default(), &cancel).unwrap();
    assert!(reader.next_block().unwrap().is_some());
    reader.cancel();
    assert!(reader.is_cancelled());
    assert!(reader.next_block().unwrap_err().is_cancelled());
}

#[test]
fn csv_and_tsv_quoted_fields_and_limits() {
    let dir = temp_dir();
    let cancel = CancelToken::new();

    let csv = write_file(
        dir.path(),
        "t.csv",
        b"name,note\r\n\"Smith, John\",\"line \"\"quoted\"\"\nsecond\"\r\n\r\nlast,row",
    );
    let mut reader = DocumentReader::open(&csv, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(reader.kind(), DocumentKind::Csv);
    assert_eq!(
        kinds(&collect(&mut reader)),
        vec![
            row(&["name", "note"]),
            row(&["Smith, John", "line \"quoted\"\nsecond"]),
            row(&["last", "row"]),
        ]
    );

    let tsv = write_file(dir.path(), "t.tsv", b"a\tb\n1\t2\n");
    let mut reader = DocumentReader::open(&tsv, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(reader.kind(), DocumentKind::Tsv);
    assert_eq!(
        kinds(&collect(&mut reader)),
        vec![row(&["a", "b"]), row(&["1", "2"])]
    );

    let bad = write_file(dir.path(), "bad.csv", b"a,\"unterminated\n");
    let mut reader = DocumentReader::open(&bad, DocumentLimits::default(), &cancel).unwrap();
    assert!(matches!(reader.next_block(), Err(DocsError::Malformed(_))));

    let rows = write_file(dir.path(), "rows.csv", b"a\nb\n");
    let limits = DocumentLimits {
        max_rows: 1,
        ..Default::default()
    };
    let mut reader = DocumentReader::open(&rows, limits, &cancel).unwrap();
    assert!(reader.next_block().unwrap().is_some());
    assert!(matches!(
        reader.next_block(),
        Err(DocsError::LimitExceeded {
            what: "rows",
            limit: 1
        })
    ));

    let cells = write_file(dir.path(), "cells.csv", b"a,b,c\n");
    let limits = DocumentLimits {
        max_cells: 2,
        ..Default::default()
    };
    let mut reader = DocumentReader::open(&cells, limits, &cancel).unwrap();
    assert!(matches!(
        reader.next_block(),
        Err(DocsError::LimitExceeded {
            what: "cells",
            limit: 2
        })
    ));
}

#[test]
fn docx_streams_paragraphs_headings_lists_tables_and_images() {
    let dir = temp_dir();
    let cancel = CancelToken::new();
    let document = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
<w:body>
<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Title</w:t></w:r></w:p>
<w:p><w:r><w:t>Hello</w:t></w:r><w:r><w:t xml:space="preserve"> world</w:t></w:r><w:r><w:t>A &amp; B &#67;</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/></w:numPr></w:pPr><w:r><w:t>Item</w:t></w:r></w:p>
<w:tbl><w:tr><w:tc><w:p><w:r><w:t>A1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>B1</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
<w:p><w:r><w:drawing><a:blip r:embed="rId5"/></w:drawing></w:r></w:p>
</w:body></w:document>"#;
    let core = br#"<?xml version="1.0"?><cp:coreProperties xmlns:cp="urn:cp" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>My Doc</dc:title><dc:creator>Ada</dc:creator></cp:coreProperties>"#;
    let rels = br#"<?xml version="1.0"?><Relationships xmlns="urn:rel"><Relationship Id="rId5" Type="image" Target="media/image1.png"/></Relationships>"#;
    let path = write_zip(
        dir.path(),
        "doc.docx",
        &[
            ("word/document.xml", document),
            ("docProps/core.xml", core),
            ("word/_rels/document.xml.rels", rels),
            ("word/media/image1.png", &[1, 2, 3, 4, 5]),
        ],
    );
    let mut reader = DocumentReader::open(&path, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(reader.kind(), DocumentKind::Docx);
    assert_eq!(reader.meta().title.as_deref(), Some("My Doc"));
    assert_eq!(reader.meta().author.as_deref(), Some("Ada"));
    assert_eq!(
        kinds(&collect(&mut reader)),
        vec![
            heading(1, "Title"),
            para("Hello worldA & B C"),
            list_item(false, 1, "Item"),
            row(&["A1", "B1"]),
            image("image1.png", 5),
        ]
    );
}

#[test]
fn docx_rejects_missing_document_malformed_xml_depth_and_size() {
    let dir = temp_dir();
    let cancel = CancelToken::new();

    let no_doc = write_zip(dir.path(), "nodoc.docx", &[("word/other.xml", b"<a/>")]);
    assert!(matches!(
        DocumentReader::open(&no_doc, DocumentLimits::default(), &cancel),
        Err(DocsError::Malformed(_))
    ));

    let broken = write_zip(
        dir.path(),
        "broken.docx",
        &[(
            "word/document.xml",
            b"<w:document><w:body><w:p></w:body></w:document>",
        )],
    );
    let mut reader = DocumentReader::open(&broken, DocumentLimits::default(), &cancel).unwrap();
    let err = reader.next_block().unwrap_err();
    assert!(matches!(err, DocsError::Xml(_)), "{err:?}");

    let deep = write_zip(
        dir.path(),
        "deep.docx",
        &[(
            "word/document.xml",
            b"<w:document><w:body><x><x><x><x/></x></x></x></w:body></w:document>",
        )],
    );
    let limits = DocumentLimits {
        max_depth: 3,
        ..Default::default()
    };
    let mut reader = DocumentReader::open(&deep, limits, &cancel).unwrap();
    let err = reader.next_block().unwrap_err();
    assert!(
        matches!(
            err,
            DocsError::LimitExceeded {
                what: "depth",
                limit: 3
            }
        ),
        "{err:?}"
    );

    let big = write_zip(
        dir.path(),
        "big.docx",
        &[(
            "word/document.xml",
            b"<w:document><w:body><w:p><w:r><w:t>hello world</w:t></w:r></w:p></w:body></w:document>",
        )],
    );
    let limits = DocumentLimits {
        max_entry_bytes: 16,
        ..Default::default()
    };
    let err = DocumentReader::open(&big, limits, &cancel)
        .err()
        .expect("size limit error");
    assert!(
        matches!(
            err,
            DocsError::LimitExceeded {
                what: "entry_bytes",
                limit: 16
            }
        ),
        "{err:?}"
    );
}

#[test]
fn zip_slip_encrypted_and_entry_limits_are_rejected() {
    let dir = temp_dir();
    let cancel = CancelToken::new();

    let slip = write_file(
        dir.path(),
        "slip.docx",
        &raw_stored_zip(&[
            ("../evil.txt", b"evil", false, 0),
            ("word/document.xml", b"<w:document/>", false, 0),
        ]),
    );
    let err = DocumentReader::open_with_kind(
        &slip,
        DocumentKind::Docx,
        DocumentLimits::default(),
        &cancel,
    )
    .err()
    .expect("zip-slip error");
    assert!(
        matches!(err, DocsError::UnsafeEntry(ref name) if name == "../evil.txt"),
        "{err:?}"
    );

    let encrypted = write_file(
        dir.path(),
        "enc.docx",
        &raw_stored_zip(&[("word/document.xml", b"garbage", true, 0)]),
    );
    let err = DocumentReader::open_with_kind(
        &encrypted,
        DocumentKind::Docx,
        DocumentLimits::default(),
        &cancel,
    )
    .err()
    .expect("encrypted error");
    assert_eq!(err, DocsError::Encrypted);

    let too_many = write_file(
        dir.path(),
        "many.docx",
        &raw_stored_zip(&[
            ("a", b"1", false, 0),
            ("b", b"2", false, 0),
            ("word/document.xml", b"<w:document/>", false, 0),
        ]),
    );
    let limits = DocumentLimits {
        max_entries: 2,
        ..Default::default()
    };
    let err = DocumentReader::open_with_kind(&too_many, DocumentKind::Docx, limits, &cancel)
        .err()
        .expect("entries limit error");
    assert!(
        matches!(
            err,
            DocsError::LimitExceeded {
                what: "entries",
                limit: 2
            }
        ),
        "{err:?}"
    );

    let plain_zip = write_file(
        dir.path(),
        "stored.docx",
        &raw_stored_zip(&[(
            "word/document.xml",
            b"<w:document><w:body><w:p><w:r><w:t>Stored</w:t></w:r></w:p></w:body></w:document>",
            false,
            0,
        )]),
    );
    let mut reader = DocumentReader::open(&plain_zip, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(kinds(&collect(&mut reader)), vec![para("Stored")]);
}

#[test]
fn odt_streams_headings_paragraphs_lists_tables_and_images() {
    let dir = temp_dir();
    let cancel = CancelToken::new();
    let content = br#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:o" xmlns:text="urn:t" xmlns:table="urn:tb" xmlns:draw="urn:d" xmlns:xlink="urn:x">
<office:body><office:text>
<text:h text:outline-level="2">Chapter <text:span>Two</text:span></text:h>
<text:p>Hello   ODT</text:p>
<text:list><text:list-item><text:p>Item one</text:p></text:list-item></text:list>
<table:table><table:table-row><table:table-cell><text:p>A</text:p></table:table-cell><table:table-cell><text:p>B</text:p></table:table-cell></table:table-row></table:table>
<text:p><draw:image xlink:href="Pictures/pic.png" /></text:p>
</office:text></office:body></office:document-content>"#;
    let path = write_zip(
        dir.path(),
        "doc.odt",
        &[("content.xml", content), ("Pictures/pic.png", &[9, 8, 7])],
    );
    let mut reader = DocumentReader::open(&path, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(reader.kind(), DocumentKind::Odt);
    assert_eq!(
        kinds(&collect(&mut reader)),
        vec![
            heading(2, "Chapter Two"),
            para("Hello ODT"),
            list_item(false, 1, "Item one"),
            row(&["A", "B"]),
            image("pic.png", 3),
        ]
    );
}

#[test]
fn xlsx_streams_shared_strings_rows_and_limits() {
    let dir = temp_dir();
    let cancel = CancelToken::new();
    let workbook = br#"<workbook xmlns="urn:x" xmlns:r="urn:r"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
    let rels = br#"<Relationships><Relationship Id="rId1" Type="worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;
    let shared = br#"<sst><si><t>Hello</t></si><si><r><t>Wo</t></r><r><t>rld</t></r></si><si><t>a &amp; b</t></si></sst>"#;
    let sheet = br#"<worksheet><sheetData>
<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row>
<row r="2"><c r="B2" t="inlineStr"><is><t>Inline</t></is></c><c t="b"><v>1</v></c><c r="D2" t="s"><v>2</v></c></row>
</sheetData></worksheet>"#;
    let path = write_zip(
        dir.path(),
        "book.xlsx",
        &[
            ("xl/workbook.xml", workbook),
            ("xl/_rels/workbook.xml.rels", rels),
            ("xl/sharedStrings.xml", shared),
            ("xl/worksheets/sheet1.xml", sheet),
        ],
    );
    let mut reader = DocumentReader::open(&path, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(reader.kind(), DocumentKind::Xlsx);
    assert_eq!(reader.meta().sheets, vec!["Data".to_string()]);
    assert_eq!(
        kinds(&collect(&mut reader)),
        vec![
            sheet_start(0, "Data"),
            row(&["Hello", "World"]),
            row(&["", "Inline", "TRUE", "a & b"]),
        ]
    );

    let limits = DocumentLimits {
        max_rows: 1,
        ..Default::default()
    };
    let mut reader = DocumentReader::open(&path, limits, &cancel).unwrap();
    assert_eq!(
        reader.next_block().unwrap().unwrap().kind,
        sheet_start(0, "Data")
    );
    assert_eq!(
        reader.next_block().unwrap().unwrap().kind,
        row(&["Hello", "World"])
    );
    assert!(matches!(
        reader.next_block(),
        Err(DocsError::LimitExceeded {
            what: "rows",
            limit: 1
        })
    ));

    let limits = DocumentLimits {
        max_shared_bytes: 4,
        ..Default::default()
    };
    let mut reader = DocumentReader::open(&path, limits, &cancel).unwrap();
    assert!(matches!(
        reader.next_block(),
        Err(DocsError::LimitExceeded {
            what: "shared_bytes",
            limit: 4
        })
    ));
}

#[test]
fn ods_streams_tables_repeats_and_limits() {
    let dir = temp_dir();
    let cancel = CancelToken::new();
    let content = br#"<office:document-content xmlns:office="urn:o" xmlns:table="urn:t" xmlns:text="urn:tx">
<office:body><office:spreadsheet>
<table:table table:name="S1">
<table:table-row><table:table-cell office:value-type="string"><text:p>A</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="5" table:number-columns-repeated="2"/></table:table-row>
<table:table-row table:number-rows-repeated="2"><table:table-cell office:value-type="string"><text:p>R</text:p></table:table-cell></table:table-row>
<table:table-row table:number-rows-repeated="1000"><table:table-cell table:number-columns-repeated="100"/></table:table-row>
</table:table>
</office:spreadsheet></office:body></office:document-content>"#;
    let path = write_zip(dir.path(), "sheet.ods", &[("content.xml", content)]);
    let mut reader = DocumentReader::open(&path, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(reader.kind(), DocumentKind::Ods);
    assert_eq!(
        kinds(&collect(&mut reader)),
        vec![
            sheet_start(0, "S1"),
            row(&["A", "5", "5"]),
            row(&["R"]),
            row(&["R"]),
        ]
    );
    assert_eq!(reader.meta().sheets, vec!["S1".to_string()]);

    let limits = DocumentLimits {
        max_rows: 2,
        ..Default::default()
    };
    let mut reader = DocumentReader::open(&path, limits, &cancel).unwrap();
    assert_eq!(
        reader.next_block().unwrap().unwrap().kind,
        sheet_start(0, "S1")
    );
    assert_eq!(
        reader.next_block().unwrap().unwrap().kind,
        row(&["A", "5", "5"])
    );
    assert_eq!(reader.next_block().unwrap().unwrap().kind, row(&["R"]));
    assert!(matches!(
        reader.next_block(),
        Err(DocsError::LimitExceeded {
            what: "rows",
            limit: 2
        })
    ));
}

#[test]
fn pptx_streams_slides_in_presentation_order_and_fallback() {
    let dir = temp_dir();
    let cancel = CancelToken::new();
    let presentation = br#"<p:presentation xmlns:p="urn:p" xmlns:r="urn:r"><p:sldIdLst><p:sldId id="256" r:id="rId2"/><p:sldId id="257" r:id="rId1"/></p:sldIdLst></p:presentation>"#;
    let rels = br#"<Relationships><Relationship Id="rId1" Target="slides/slide1.xml"/><Relationship Id="rId2" Target="slides/slide2.xml"/></Relationships>"#;
    let slide1 = br#"<p:sld xmlns:p="urn:p" xmlns:a="urn:a"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Slide One</a:t></a:r></a:p><a:p><a:r><a:t>Body</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#;
    let slide2 = br#"<p:sld xmlns:p="urn:p" xmlns:a="urn:a"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Second</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#;
    let path = write_zip(
        dir.path(),
        "deck.pptx",
        &[
            ("ppt/presentation.xml", presentation),
            ("ppt/_rels/presentation.xml.rels", rels),
            ("ppt/slides/slide1.xml", slide1),
            ("ppt/slides/slide2.xml", slide2),
        ],
    );
    let mut reader = DocumentReader::open(&path, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(reader.kind(), DocumentKind::Pptx);
    assert_eq!(reader.meta().slide_count, Some(2));
    assert_eq!(
        kinds(&collect(&mut reader)),
        vec![
            BlockKind::SlideStart { index: 0 },
            para("Second"),
            BlockKind::SlideStart { index: 1 },
            para("Slide One"),
            para("Body"),
        ]
    );

    let fallback = write_zip(
        dir.path(),
        "fallback.pptx",
        &[
            ("ppt/slides/slide10.xml", slide2),
            ("ppt/slides/slide2.xml", slide2),
            ("ppt/slides/slide1.xml", slide1),
        ],
    );
    let mut reader = DocumentReader::open(&fallback, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(reader.meta().slide_count, Some(3));
    let blocks = collect(&mut reader);
    let starts: Vec<BlockKind> = kinds(&blocks)
        .into_iter()
        .filter(|kind| matches!(kind, BlockKind::SlideStart { .. }))
        .collect();
    assert_eq!(
        starts,
        vec![
            BlockKind::SlideStart { index: 0 },
            BlockKind::SlideStart { index: 1 },
            BlockKind::SlideStart { index: 2 },
        ]
    );
}

#[test]
fn odp_streams_pages_text_and_images() {
    let dir = temp_dir();
    let cancel = CancelToken::new();
    let content = br#"<office:document-content xmlns:office="urn:o" xmlns:draw="urn:d" xmlns:text="urn:t" xmlns:xlink="urn:x">
<office:body><office:presentation>
<draw:page draw:name="page1"><draw:frame><draw:text-box><text:p>First <text:span>page</text:span></text:p><text:list><text:list-item><text:p>Point</text:p></text:list-item></text:list></draw:text-box></draw:frame><draw:frame><draw:image xlink:href="Pictures/slide.png"/></draw:frame></draw:page>
<draw:page draw:name="page2"><draw:frame><draw:text-box><text:p>Second page</text:p></draw:text-box></draw:frame></draw:page>
</office:presentation></office:body></office:document-content>"#;
    let path = write_zip(
        dir.path(),
        "deck.odp",
        &[
            ("content.xml", content),
            ("Pictures/slide.png", &[1, 2, 3, 4]),
        ],
    );
    let mut reader = DocumentReader::open(&path, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(reader.kind(), DocumentKind::Odp);
    assert_eq!(
        kinds(&collect(&mut reader)),
        vec![
            BlockKind::SlideStart { index: 0 },
            para("First page"),
            list_item(false, 1, "Point"),
            image("slide.png", 4),
            BlockKind::SlideStart { index: 1 },
            para("Second page"),
        ]
    );
    assert_eq!(reader.meta().slide_count, Some(2));
}

#[test]
fn epub_follows_container_opf_spine_and_xhtml() {
    let dir = temp_dir();
    let cancel = CancelToken::new();
    let container = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
    let opf = br#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" xmlns:dc="http://purl.org/dc/elements/1.1/">
<metadata><dc:title>Test Book</dc:title><dc:creator>Author</dc:creator></metadata>
<manifest>
<item id="c1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
<item id="c2" href="text/ch2.xhtml" media-type="application/xhtml+xml"/>
<item id="css" href="style.css" media-type="text/css"/>
</manifest>
<spine><itemref idref="c1"/><itemref idref="c2"/></spine></package>"#;
    let ch1 = br#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>Hidden</title><style>p{}</style></head><body><h1>Chapter One</h1><p>Hello <em>world</em> &amp; more.</p><ul><li>One</li><li>Two</li></ul><img src="../images/pic.png" alt="pic"/></body></html>"#;
    let ch2 = br#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>Second chapter&nbsp;text.</p></body></html>"#;
    let path = write_zip(
        dir.path(),
        "book.epub",
        &[
            ("mimetype", b"application/epub+zip"),
            ("META-INF/container.xml", container),
            ("OEBPS/content.opf", opf),
            ("OEBPS/text/ch1.xhtml", ch1),
            ("OEBPS/text/ch2.xhtml", ch2),
            ("OEBPS/images/pic.png", &[1, 2, 3]),
        ],
    );
    let mut reader = DocumentReader::open(&path, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(reader.kind(), DocumentKind::Epub);
    assert_eq!(reader.meta().title.as_deref(), Some("Test Book"));
    assert_eq!(reader.meta().author.as_deref(), Some("Author"));
    assert_eq!(reader.meta().chapter_count, Some(2));
    assert_eq!(
        kinds(&collect(&mut reader)),
        vec![
            heading(1, "Chapter One"),
            para("Hello world & more."),
            list_item(false, 1, "One"),
            list_item(false, 1, "Two"),
            image("pic.png", 3),
            BlockKind::PageBreak,
            para("Second chapter text."),
        ]
    );
}

#[test]
fn epub_rejects_missing_container_and_unsafe_opf_path() {
    let dir = temp_dir();
    let cancel = CancelToken::new();

    let no_container = write_zip(
        dir.path(),
        "bad.epub",
        &[("mimetype", b"application/epub+zip")],
    );
    assert!(matches!(
        DocumentReader::open(&no_container, DocumentLimits::default(), &cancel),
        Err(DocsError::Malformed(_))
    ));

    let container =
        br#"<container><rootfiles><rootfile full-path="../outside.opf"/></rootfiles></container>"#;
    let unsafe_opf = write_zip(
        dir.path(),
        "unsafe.epub",
        &[
            ("META-INF/container.xml", container),
            ("outside.opf", b"<package/>"),
        ],
    );
    let err = DocumentReader::open(&unsafe_opf, DocumentLimits::default(), &cancel)
        .err()
        .expect("unsafe opf error");
    assert!(matches!(err, DocsError::Malformed(_)), "{err:?}");
}

#[test]
fn fb2_streams_headings_paragraphs_and_skips_binary() {
    let dir = temp_dir();
    let cancel = CancelToken::new();
    let big_binary = "A".repeat(200_000);
    let fb2 = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink">
<body><section>
<title><p>Book Title</p></title>
<subtitle>Sub</subtitle>
<p>Hello &amp; welcome.</p>
<poem><stanza><v>Line one</v><v>Line two</v></stanza></poem>
<empty-line/>
</section></body>
<binary id="cover.jpg" content-type="image/jpeg">{big_binary}</binary>
</FictionBook>"#
    );
    let path = write_file(dir.path(), "book.fb2", fb2.as_bytes());
    let limits = DocumentLimits {
        max_buffer_bytes: 1024,
        ..Default::default()
    };
    let mut reader = DocumentReader::open(&path, limits, &cancel).unwrap();
    assert_eq!(reader.kind(), DocumentKind::Fb2);
    assert_eq!(
        kinds(&collect(&mut reader)),
        vec![
            heading(1, "Book Title"),
            heading(2, "Sub"),
            para("Hello & welcome."),
            para("Line one"),
            para("Line two"),
        ]
    );
}

#[test]
fn rtf_streams_headings_unicode_and_skips_destinations() {
    let dir = temp_dir();
    let cancel = CancelToken::new();
    let rtf = br#"{\rtf1\ansi\ansicpg1252{\fonttbl{\f0 Arial;}}{\*\generator TestGen;}{\info{\title Hidden}}
\pard\s1\b Heading\par
\pard Plain \'e9 text\par
\pard \u8364? euro\par
\pard{\pntext\f0 \'B7\tab}Item\par
\page
}"#;
    let path = write_file(dir.path(), "doc.rtf", rtf);
    let mut reader = DocumentReader::open(&path, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(reader.kind(), DocumentKind::Rtf);
    assert_eq!(
        kinds(&collect(&mut reader)),
        vec![
            heading(1, "Heading"),
            para("Plain é text"),
            para("€ euro"),
            list_item(false, 1, "Item"),
            BlockKind::PageBreak,
        ]
    );
}

#[test]
fn rtf_enforces_text_limit_and_cancellation() {
    let dir = temp_dir();
    let long = format!("{{\\rtf1 {}\\par}}", "a".repeat(100));
    let path = write_file(dir.path(), "long.rtf", long.as_bytes());
    let cancel = CancelToken::new();
    let limits = DocumentLimits {
        max_buffer_bytes: 16,
        ..Default::default()
    };
    let mut reader = DocumentReader::open(&path, limits, &cancel).unwrap();
    let err = reader.next_block().unwrap_err();
    assert!(
        matches!(
            err,
            DocsError::LimitExceeded {
                what: "text_bytes",
                limit: 16
            }
        ),
        "{err:?}"
    );

    let path = write_file(dir.path(), "cancel.rtf", b"{\\rtf1 one\\par two\\par}");
    let cancel = CancelToken::new();
    let mut reader = DocumentReader::open(&path, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(reader.next_block().unwrap().unwrap().kind, para("one"));
    cancel.cancel();
    assert!(reader.next_block().unwrap_err().is_cancelled());
}

#[test]
fn sniffing_unknown_extensions_and_rejecting_binaries() {
    let dir = temp_dir();
    let cancel = CancelToken::new();

    let pdf = write_file(dir.path(), "file.bin", b"%PDF-1.7\n");
    let err = DocumentReader::open(&pdf, DocumentLimits::default(), &cancel)
        .err()
        .expect("pdf unsupported");
    assert!(matches!(err, DocsError::Unsupported(_)), "{err:?}");

    let ole = write_file(
        dir.path(),
        "old.doc",
        &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0],
    );
    assert!(matches!(
        DocumentReader::open(&ole, DocumentLimits::default(), &cancel),
        Err(DocsError::Unsupported(_))
    ));

    let binary = write_file(dir.path(), "blob.unknown", &[0u8, 1, 2, 3, 4, 5, 6, 7]);
    assert!(matches!(
        DocumentReader::open(&binary, DocumentLimits::default(), &cancel),
        Err(DocsError::Unsupported(_))
    ));

    let notes = write_file(dir.path(), "readme.unknown", b"just some text\nsecond\n");
    let mut reader = DocumentReader::open(&notes, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(reader.kind(), DocumentKind::PlainText);
    assert_eq!(
        kinds(&collect(&mut reader)),
        vec![para("just some text"), para("second")]
    );

    let docx = write_zip(
        dir.path(),
        "mystery.dat",
        &[(
            "word/document.xml",
            b"<w:document><w:body><w:p><w:r><w:t>Hi</w:t></w:r></w:p></w:body></w:document>",
        )],
    );
    let mut reader = DocumentReader::open(&docx, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(reader.kind(), DocumentKind::Docx);
    assert_eq!(kinds(&collect(&mut reader)), vec![para("Hi")]);

    let unknown_zip = write_zip(dir.path(), "unknown.zip", &[("hello.txt", b"hi")]);
    assert!(matches!(
        DocumentReader::open(&unknown_zip, DocumentLimits::default(), &cancel),
        Err(DocsError::Unsupported(_))
    ));

    let rtf_no_ext = write_file(dir.path(), "mystery", b"{\\rtf1 Hello\\par}");
    let mut reader = DocumentReader::open(&rtf_no_ext, DocumentLimits::default(), &cancel).unwrap();
    assert_eq!(reader.kind(), DocumentKind::Rtf);
}

#[test]
fn release_stops_reader_and_is_idempotent() {
    let dir = temp_dir();
    let cancel = CancelToken::new();
    let path = write_file(dir.path(), "release.txt", b"one\ntwo\n");
    let mut reader = DocumentReader::open(&path, DocumentLimits::default(), &cancel).unwrap();
    assert!(reader.next_block().unwrap().is_some());
    reader.release();
    assert!(reader.next_block().unwrap().is_none());
    reader.release();
    assert_eq!(reader.kind(), DocumentKind::PlainText);
}

#[test]
fn zip_crc_mismatch_is_rejected() {
    let dir = temp_dir();
    let cancel = CancelToken::new();
    let xml = b"<w:document><w:body><w:p><w:r><w:t>Hi</w:t></w:r></w:p></w:body></w:document>";
    let mut bytes = raw_stored_zip(&[("word/document.xml", xml.as_slice(), false, 0)]);
    // Flip the CRC32 in the central directory header only.
    let central = bytes
        .windows(4)
        .position(|w| w == [0x50, 0x4b, 0x01, 0x02])
        .expect("central directory header");
    bytes[central + 16] ^= 0xff;
    let path = write_file(dir.path(), "bad-crc.docx", &bytes);
    let mut reader = DocumentReader::open_with_kind(
        &path,
        DocumentKind::Docx,
        DocumentLimits::default(),
        &cancel,
    )
    .expect("open");
    let mut saw_checksum = false;
    loop {
        match reader.next_block() {
            Ok(Some(_)) => continue,
            Ok(None) => break,
            Err(err) => {
                saw_checksum = matches!(err, DocsError::Checksum { .. });
                assert!(
                    saw_checksum || err.to_string().to_lowercase().contains("crc"),
                    "expected checksum error, got {err:?}"
                );
                break;
            }
        }
    }
    assert!(
        saw_checksum,
        "CRC mismatch must surface as DocsError::Checksum"
    );
}
