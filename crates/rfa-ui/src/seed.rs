/**
 * Seed data for RustyFiles Android UI (rfa-ui crate).
 * Faithful port of prototype/src/lib/seedData.ts — all nodes, settings, peers, remotes, transfers, jobs, tabs.
 * Uses fixed deterministic timestamps (no SystemTime::now()).
 * Edition 2024, #![forbid(unsafe_code)], std only.
 */

use crate::model::*;
use std::collections::HashSet;

// Fixed reference "now" used by the prototype: 2026-12-20 10:00 UTC in ms
pub const NOW_MS: i64 = 1_776_727_600_000; // Date.UTC(2026, 11, 20, 10, 0, 0)

/// Helper: Date.UTC(year, month-1, day, hour, min, 0) -> ms since epoch
const fn d(year: i32, month: u32, day: u32, hour: u32, min: u32) -> i64 {
    // Days per month (non-leap)
    const DAYS: [i64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut days = 0i64;
    // Years since 1970
    for y in 1970..year {
        days += if is_leap(y) { 366 } else { 365 };
    }
    // Months
    for m in 1..month {
        days += DAYS[(m - 1) as usize];
        if m == 2 && is_leap(year) {
            days += 1;
        }
    }
    // Days
    days += (day - 1) as i64;
    // Milliseconds
    days * 86_400_000 + (hour as i64) * 3_600_000 + (min as i64) * 60_000
}

const fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

// Image URLs (stored as file-name strings; actual files live in assets/images/)
const IMG_MOUNTAIN: &str = "camera_mountain_dusk_1797713510163.jpg";
const IMG_ESPRESSO: &str = "camera_espresso_desk_1797713506659.jpg";
const IMG_BRIDGE: &str = "camera_coastal_bridge_1797713510521.jpg";
const IMG_GLASSHOUSE: &str = "camera_botanical_glasshouse_1797713510668.jpg";

// Sample code snippets embedded as content for preview
const SAMPLE_TYPES_RS: &str = r#"use std::ffi::OsString;
use std::fmt;

/// Stable backend id assigned by the router: direct, SAF tree, archive, mock, ...
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BackendId(pub u16);

impl BackendId {
    pub const fn new(id: u16) -> Self {
        Self(id)
    }
}

/// A location in a backend. SAF URIs and archive entry paths are stored as text in
/// `path`; direct filesystem paths use the host `OsString` representation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Location {
    pub backend: BackendId,
    pub path: OsString,
}

impl Location {
    pub fn new(backend: BackendId, path: impl Into<OsString>) -> Self {
        Self {
            backend,
            path: path.into(),
        }
    }
}

/// File type from a directory listing. Metadata attributes carry extra detail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    File,
    Dir,
    Symlink,
    Other,
}

pub const SMALL_TEXT_CAPACITY: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SmallText {
    len: u8,
    bytes: [u8; SMALL_TEXT_CAPACITY],
}

impl SmallText {
    pub fn new(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        if bytes.len() > SMALL_TEXT_CAPACITY {
            return None;
        }
        let mut storage = [0u8; SMALL_TEXT_CAPACITY];
        storage[..bytes.len()].copy_from_slice(bytes);
        Some(Self {
            len: bytes.len() as u8,
            bytes: storage,
        })
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("")
    }
}"#;

const SAMPLE_ERROR_RS: &str = r#"use std::fmt;

/// Backend-neutral filesystem error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FsError {
    NotFound,
    PermissionDenied,
    AlreadyExists,
    NotADirectory,
    IsADirectory,
    OutOfSpace,
    ReadOnly,
    Unsupported,
    Cancelled,
    /// Raw errno / mapped platform code.
    Io(i32),
    Other(Box<str>),
}

impl fmt::Display for FsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("not found"),
            Self::PermissionDenied => f.write_str("permission denied"),
            Self::AlreadyExists => f.write_str("already exists"),
            Self::NotADirectory => f.write_str("not a directory"),
            Self::IsADirectory => f.write_str("is a directory"),
            Self::OutOfSpace => f.write_str("out of space"),
            Self::ReadOnly => f.write_str("read-only filesystem"),
            Self::Unsupported => f.write_str("unsupported operation"),
            Self::Cancelled => f.write_str("cancelled"),
            Self::Io(code) => write!(f, "I/O error {code}"),
            Self::Other(message) => f.write_str(message),
        }
    }
}"#;

/// Initial filesystem nodes — exact port of INITIAL_NODES from seedData.ts
pub fn initial_nodes() -> Vec<FsNode> {
    vec![
        // Root
        FsNode {
            id: ROOT_INTERNAL_ID.to_string(),
            name: "Internal storage".to_string(),
            parent_id: None,
            kind: NodeKind::Dir,
            backend: BackendKind::Local,
            size: 0,
            modified_at: d(2026, 3, 14, 14, 22),
            hidden: false,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },

        // Top-level Android folders
        FsNode {
            id: "dir:download".to_string(),
            name: "Download".to_string(),
            parent_id: Some(ROOT_INTERNAL_ID.to_string()),
            kind: NodeKind::Dir,
            backend: BackendKind::Local,
            size: 0,
            modified_at: d(2026, 3, 14, 14, 10),
            hidden: false,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "dir:pictures".to_string(),
            name: "Pictures".to_string(),
            parent_id: Some(ROOT_INTERNAL_ID.to_string()),
            kind: NodeKind::Dir,
            backend: BackendKind::Local,
            size: 0,
            modified_at: d(2026, 3, 14, 12, 30),
            hidden: false,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "dir:documents".to_string(),
            name: "Documents".to_string(),
            parent_id: Some(ROOT_INTERNAL_ID.to_string()),
            kind: NodeKind::Dir,
            backend: BackendKind::Local,
            size: 0,
            modified_at: d(2026, 3, 13, 17, 45),
            hidden: false,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "dir:music".to_string(),
            name: "Music".to_string(),
            parent_id: Some(ROOT_INTERNAL_ID.to_string()),
            kind: NodeKind::Dir,
            backend: BackendKind::Local,
            size: 0,
            modified_at: d(2026, 3, 8, 9, 20),
            hidden: false,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "dir:projects".to_string(),
            name: "RustyFiles".to_string(),
            parent_id: Some(ROOT_INTERNAL_ID.to_string()),
            kind: NodeKind::Dir,
            backend: BackendKind::Local,
            size: 0,
            modified_at: d(2026, 3, 14, 15, 0),
            hidden: false,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "dir:nomedia".to_string(),
            name: ".cache".to_string(),
            parent_id: Some(ROOT_INTERNAL_ID.to_string()),
            kind: NodeKind::Dir,
            backend: BackendKind::Local,
            size: 0,
            modified_at: d(2026, 3, 14, 8, 12),
            hidden: true,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },

        // Download/invoices
        FsNode {
            id: "dir:invoices".to_string(),
            name: "invoices".to_string(),
            parent_id: Some("dir:download".to_string()),
            kind: NodeKind::Dir,
            backend: BackendKind::Local,
            size: 0,
            modified_at: d(2026, 3, 14, 9, 14),
            hidden: false,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "dir:invoices_march".to_string(),
            name: "march".to_string(),
            parent_id: Some("dir:invoices".to_string()),
            kind: NodeKind::Dir,
            backend: BackendKind::Local,
            size: 0,
            modified_at: d(2026, 3, 12, 11, 5),
            hidden: false,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "dir:invoices_paid".to_string(),
            name: "paid".to_string(),
            parent_id: Some("dir:invoices".to_string()),
            kind: NodeKind::Dir,
            backend: BackendKind::Local,
            size: 0,
            modified_at: d(2026, 3, 14, 8, 40),
            hidden: false,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "f:inv1".to_string(),
            name: "invoice_2026-01.pdf".to_string(),
            parent_id: Some("dir:invoices".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 1_258_291,
            modified_at: d(2026, 3, 14, 9, 12),
            hidden: false,
            mime: Some("application/pdf".to_string()),
            content: Some("PDF-1.7\nInvoice #2026-01\nVendor: Northwind Logistics\nIssued: 14 Mar 2026\nTotal Due: $1,420.00\nStatus: Paid via wire transfer.".to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "f:inv2".to_string(),
            name: "invoice_2026-02.pdf".to_string(),
            parent_id: Some("dir:invoices".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 1_468_006,
            modified_at: d(2026, 3, 14, 9, 14),
            hidden: false,
            mime: Some("application/pdf".to_string()),
            content: Some("PDF-1.7\nInvoice #2026-02\nVendor: Harbour Freight Press\nIssued: 14 Mar 2026\nTotal Due: $890.50\nStatus: Scheduled.".to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "f:inv3".to_string(),
            name: "invoice_2026-03.pdf".to_string(),
            parent_id: Some("dir:invoices".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 1_240_120,
            modified_at: d(2026, 3, 12, 9, 14),
            hidden: false,
            mime: Some("application/pdf".to_string()),
            content: Some("PDF-1.7\nInvoice #2026-03\nVendor: Cedar Mill Studio\nIssued: 12 Mar 2026\nTotal Due: $2,110.00".to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "f:inv_sum".to_string(),
            name: "invoice_summary.xlsx".to_string(),
            parent_id: Some("dir:invoices".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 83_968,
            modified_at: d(2026, 3, 10, 16, 20),
            hidden: false,
            mime: Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_string()),
            content: Some("Period,Invoice,Vendor,Amount\n2026-01,2026-01,Northwind Logistics,1420.00\n2026-02,2026-02,Harbour Freight Press,890.50\n2026-03,2026-03,Cedar Mill Studio,2110.00".to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "f:notes_m".to_string(),
            name: "notes_march.txt".to_string(),
            parent_id: Some("dir:invoices".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 4_096,
            modified_at: d(2026, 3, 9, 13, 0),
            hidden: false,
            mime: Some("text/plain".to_string()),
            content: Some("March reconciliation notes\n\n- Confirm receipt for invoice_2026-01.pdf before Friday.\n- Move paid receipts into the paid/ subfolder once cleared.\n- Archive Q1 bundle as ZIP for bookkeeping.".to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "f:inv_paid_1".to_string(),
            name: "receipt_2026-01.pdf".to_string(),
            parent_id: Some("dir:invoices_paid".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 612_400,
            modified_at: d(2026, 3, 14, 8, 40),
            hidden: false,
            mime: Some("application/pdf".to_string()),
            content: Some("Receipt confirmed for invoice_2026-01.pdf ($1,420.00).".to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "f:inv_m1".to_string(),
            name: "invoice_2026-03.pdf".to_string(),
            parent_id: Some("dir:invoices_march".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 1_480_220,
            modified_at: d(2026, 3, 14, 14, 22),
            hidden: false,
            mime: Some("application/pdf".to_string()),
            content: Some("Updated revision of invoice_2026-03.pdf — handy for testing copy/move conflict dialogs!".to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "f:inv_m2".to_string(),
            name: "travel_receipt.txt".to_string(),
            parent_id: Some("dir:invoices_march".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 2_048,
            modified_at: d(2026, 3, 11, 18, 12),
            hidden: false,
            mime: Some("text/plain".to_string()),
            content: Some("Rail ticket Oslo -> Bergen\nDate: 11 Mar 2026\nAmount: 649 NOK".to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },

        // Download archives (WP-5)
        FsNode {
            id: "arc:delivery".to_string(),
            name: "delivery_photos.zip".to_string(),
            parent_id: Some("dir:download".to_string()),
            kind: NodeKind::Archive,
            backend: BackendKind::Local,
            size: 50_331_648,
            modified_at: d(2026, 3, 13, 11, 20),
            hidden: false,
            mime: Some("application/zip".to_string()),
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: Some(ArchiveFormat::Zip),
            archive_entries: Some(vec![
                ArchiveEntry { path: "covers/mountain_dusk.jpg".to_string(), is_dir: false, size: 4_404_019, compressed_size: 4_120_000, modified_at: d(2026, 3, 13, 10, 12), content: None, image_url: Some(IMG_MOUNTAIN.to_string()) },
                ArchiveEntry { path: "covers/coastal_bridge.jpg".to_string(), is_dir: false, size: 3_984_588, compressed_size: 3_760_100, modified_at: d(2026, 3, 12, 16, 40), content: None, image_url: Some(IMG_BRIDGE.to_string()) },
                ArchiveEntry { path: "details/espresso_desk.jpg".to_string(), is_dir: false, size: 2_891_422, compressed_size: 2_690_000, modified_at: d(2026, 3, 11, 9, 15), content: None, image_url: Some(IMG_ESPRESSO.to_string()) },
                ArchiveEntry { path: "details/manifest.txt".to_string(), is_dir: false, size: 512, compressed_size: 240, modified_at: d(2026, 3, 13, 11, 18), content: Some("Delivery bundle manifest\n- 3 high-resolution plates\n- Verified safe relative paths (zip-slip guarded)".to_string()), image_url: None },
            ]),
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "arc:release".to_string(),
            name: "rfa-core-snapshot.tar.gz".to_string(),
            parent_id: Some("dir:download".to_string()),
            kind: NodeKind::Archive,
            backend: BackendKind::Local,
            size: 1_820_400,
            modified_at: d(2026, 3, 12, 19, 30),
            hidden: false,
            mime: Some("application/gzip".to_string()),
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: Some(ArchiveFormat::TarGz),
            archive_entries: Some(vec![
                ArchiveEntry { path: "src/types.rs".to_string(), is_dir: false, size: 4_218, compressed_size: 1_512, modified_at: d(2026, 3, 12, 19, 25), content: Some(SAMPLE_TYPES_RS.to_string()), image_url: None },
                ArchiveEntry { path: "src/error.rs".to_string(), is_dir: false, size: 1_904, compressed_size: 780, modified_at: d(2026, 3, 12, 19, 26), content: Some(SAMPLE_ERROR_RS.to_string()), image_url: None },
                ArchiveEntry { path: "README.md".to_string(), is_dir: false, size: 1_024, compressed_size: 480, modified_at: d(2026, 3, 12, 19, 28), content: Some("# rfa-core snapshot\n\nExtracted from rustyfiles-android workspace.\nZero heap allocation per list row.".to_string()), image_url: None },
            ]),
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "arc:backup7z".to_string(),
            name: "field_notes_2026.7z".to_string(),
            parent_id: Some("dir:documents".to_string()),
            kind: NodeKind::Archive,
            backend: BackendKind::Local,
            size: 642_100,
            modified_at: d(2026, 3, 10, 21, 5),
            hidden: false,
            mime: Some("application/x-7z-compressed".to_string()),
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: Some(ArchiveFormat::SevenZ),
            archive_entries: Some(vec![
                ArchiveEntry { path: "journal/day-01.md".to_string(), is_dir: false, size: 1_240, compressed_size: 510, modified_at: d(2026, 3, 9, 20, 0), content: Some("# Day 01\n\nStarted drafting the Slint token table for RustyFiles Android.".to_string()), image_url: None },
                ArchiveEntry { path: "journal/day-02.md".to_string(), is_dir: false, size: 1_680, compressed_size: 640, modified_at: d(2026, 3, 10, 20, 0), content: Some("# Day 02\n\nVerified WCAG contrast pairs for warm parchment light and obsidian dark themes.".to_string()), image_url: None },
            ]),
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },

        // Pictures/Camera with REAL generated photography
        FsNode {
            id: "dir:camera".to_string(),
            name: "Camera".to_string(),
            parent_id: Some("dir:pictures".to_string()),
            kind: NodeKind::Dir,
            backend: BackendKind::Local,
            size: 0,
            modified_at: d(2026, 3, 14, 14, 22),
            hidden: false,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "dir:edited".to_string(),
            name: "Edited".to_string(),
            parent_id: Some("dir:pictures".to_string()),
            kind: NodeKind::Dir,
            backend: BackendKind::Local,
            size: 0,
            modified_at: d(2026, 3, 11, 15, 0),
            hidden: false,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "img:1".to_string(),
            name: "IMG_20260314_142233.jpg".to_string(),
            parent_id: Some("dir:camera".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 4_404_019,
            modified_at: d(2026, 3, 14, 14, 22),
            hidden: false,
            mime: Some("image/jpeg".to_string()),
            content: None,
            image_url: Some(IMG_MOUNTAIN.to_string()),
            dimensions: Some((3840, 2880)),
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "img:2".to_string(),
            name: "IMG_20260309_180412.jpg".to_string(),
            parent_id: Some("dir:camera".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 3_984_588,
            modified_at: d(2026, 3, 9, 18, 4),
            hidden: false,
            mime: Some("image/jpeg".to_string()),
            content: None,
            image_url: Some(IMG_BRIDGE.to_string()),
            dimensions: Some((3840, 2880)),
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "img:3".to_string(),
            name: "Ferry_2026-03-10_001.jpg".to_string(),
            parent_id: Some("dir:camera".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 2_726_297,
            modified_at: d(2026, 3, 10, 11, 30),
            hidden: false,
            mime: Some("image/jpeg".to_string()),
            content: None,
            image_url: Some(IMG_ESPRESSO.to_string()),
            dimensions: Some((3200, 2400)),
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "img:4".to_string(),
            name: "Conservatory_20260312.jpg".to_string(),
            parent_id: Some("dir:camera".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 3_145_728,
            modified_at: d(2026, 3, 12, 13, 15),
            hidden: false,
            mime: Some("image/jpeg".to_string()),
            content: None,
            image_url: Some(IMG_GLASSHOUSE.to_string()),
            dimensions: Some((3600, 2700)),
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "img:edited1".to_string(),
            name: "cover_ridge_grade.jpg".to_string(),
            parent_id: Some("dir:edited".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 2_190_000,
            modified_at: d(2026, 3, 11, 15, 0),
            hidden: false,
            mime: Some("image/jpeg".to_string()),
            content: None,
            image_url: Some(IMG_MOUNTAIN.to_string()),
            dimensions: Some((2560, 1920)),
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },

        // Documents & Reports
        FsNode {
            id: "dir:reports".to_string(),
            name: "Reports".to_string(),
            parent_id: Some("dir:documents".to_string()),
            kind: NodeKind::Dir,
            backend: BackendKind::Local,
            size: 0,
            modified_at: d(2026, 12, 12, 10, 0),
            hidden: false,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "dir:reports_archive".to_string(),
            name: "Archive".to_string(),
            parent_id: Some("dir:reports".to_string()),
            kind: NodeKind::Dir,
            backend: BackendKind::Local,
            size: 0,
            modified_at: d(2026, 12, 10, 14, 0),
            hidden: false,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "dir:reports_invoices".to_string(),
            name: "Invoices".to_string(),
            parent_id: Some("dir:reports".to_string()),
            kind: NodeKind::Dir,
            backend: BackendKind::Local,
            size: 0,
            modified_at: d(2026, 12, 8, 9, 30),
            hidden: false,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "f:rep_q3".to_string(),
            name: "Q3-report.pdf".to_string(),
            parent_id: Some("dir:reports".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 2_516_582,
            modified_at: d(2026, 12, 12, 10, 15),
            hidden: false,
            mime: Some("application/pdf".to_string()),
            content: Some("PDF-1.7\nRustyFiles Quarterly Report — Q3 2026\n\nHighlights:\n- Latency reduced by 38% across large directory listings.\n- Thumbnail cache bounded strictly to 64 MB.\n- Verified zero data loss across undo/redo journal tests.".to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "f:rep_budget".to_string(),
            name: "budget.xlsx".to_string(),
            parent_id: Some("dir:reports".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 317_440,
            modified_at: d(2026, 12, 10, 16, 20),
            hidden: false,
            mime: Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_string()),
            content: Some("Category,Planned,Actual\nStorage,1200,1080\nDevices,3400,3290\nHosting,850,810".to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "f:rep_photo".to_string(),
            name: "team-photo.jpg".to_string(),
            parent_id: Some("dir:reports".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 4_299_161,
            modified_at: d(2026, 12, 8, 12, 40),
            hidden: false,
            mime: Some("image/jpeg".to_string()),
            content: None,
            image_url: Some(IMG_GLASSHOUSE.to_string()),
            dimensions: Some((3600, 2700)),
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "f:rep_notes".to_string(),
            name: "notes.txt".to_string(),
            parent_id: Some("dir:reports".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 6_144,
            modified_at: d(2026, 12, 2, 9, 10),
            hidden: false,
            mime: Some("text/plain".to_string()),
            content: Some("Release notes checklist:\n- Confirm SHA-256 checksum on Q3-report.pdf\n- Archive signed spreadsheets into Archive/\n- Share bundle via nearby Transfers".to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "arc:rep_site".to_string(),
            name: "site-plan.zip".to_string(),
            parent_id: Some("dir:reports".to_string()),
            kind: NodeKind::Archive,
            backend: BackendKind::Local,
            size: 39_845_888,
            modified_at: d(2026, 11, 28, 15, 0),
            hidden: false,
            mime: Some("application/zip".to_string()),
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: Some(ArchiveFormat::Zip),
            archive_entries: Some(vec![
                ArchiveEntry { path: "blueprints/floor_1.jpg".to_string(), is_dir: false, size: 3_200_000, compressed_size: 2_980_000, modified_at: d(2026, 11, 28, 14, 0), content: None, image_url: Some(IMG_BRIDGE.to_string()) },
                ArchiveEntry { path: "blueprints/overview.txt".to_string(), is_dir: false, size: 1_024, compressed_size: 480, modified_at: d(2026, 11, 28, 14, 15), content: Some("Site plan bundle — revision 4\nChecksum verified.".to_string()), image_url: None },
            ]),
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "f:rep_inv_recent".to_string(),
            name: "Invoice-0412.pdf".to_string(),
            parent_id: Some("dir:reports_invoices".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 2_516_582,
            modified_at: d(2026, 12, 20, 11, 30),
            hidden: false,
            mime: Some("application/pdf".to_string()),
            content: Some("PDF-1.7\nInvoice #0412\nIssued: Today\nAmount: $2,480.00\nStatus: Pending review.".to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "doc:readme".to_string(),
            name: "README.md".to_string(),
            parent_id: Some("dir:documents".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 2_562,
            modified_at: d(2026, 3, 13, 17, 45),
            hidden: false,
            mime: Some("text/markdown".to_string()),
            content: Some(r#"# RustyFiles for Android

A file manager written in Rust that never waits on the disk.
Priorities, in order:
1. Low memory use
2. Fast response

## Completed modules
- rfa-api: backend-neutral contracts
- rfa-core: entry arena & snapshot sorting
- rfa-fs: storage backends & watchers
- rfa-ops: file jobs, conflict policy, trash & undo/redo journal
- rfa-archive: zip-slip-safe virtual archive browsing
- rfa-thumb: bounded thumbnail cache
- rfa-index: instant name index
- rfa-nearby: Ferry peer transfer
- rfa-ui: neutral light & dark RustyFiles Pro UI
- rfa-preview: bounded quick preview with syntax & hex views
- rfa-net: feature-flagged SFTP/FTP remote locations"#.to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "doc:tokens".to_string(),
            name: "design_tokens_summary.json".to_string(),
            parent_id: Some("dir:documents".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 4_820,
            modified_at: d(2026, 3, 12, 16, 10),
            hidden: false,
            mime: Some("application/json".to_string()),
            content: Some(r#"{
  "theme": "warm-parchment-and-espresso",
  "light": {
    "background": "#F5F1EA",
    "surface": "#FCFAF6",
    "ink": "#1E1A17",
    "accent": "#C24C18"
  },
  "dark": {
    "background": "#171513",
    "surface": "#1F1C19",
    "ink": "#F5F0E8",
    "accent": "#E8622C"
  },
  "touchTargetMinDp": 48
}"#.to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },

        // Music & video metadata
        FsNode {
            id: "aud:1".to_string(),
            name: "harbour_rain_field_rec.flac".to_string(),
            parent_id: Some("dir:music".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 18_432_000,
            modified_at: d(2026, 3, 8, 9, 20),
            hidden: false,
            mime: Some("audio/flac".to_string()),
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: Some(214),
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "vid:1".to_string(),
            name: "ferry_crossing_clip.mp4".to_string(),
            parent_id: Some("dir:pictures".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 42_900_000,
            modified_at: d(2026, 3, 10, 12, 10),
            hidden: false,
            mime: Some("video/mp4".to_string()),
            content: None,
            image_url: None,
            dimensions: Some((1920, 1080)),
            duration_sec: Some(68),
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },

        // RustyFiles source folder
        FsNode {
            id: "rs:types".to_string(),
            name: "types.rs".to_string(),
            parent_id: Some("dir:projects".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 3_420,
            modified_at: d(2026, 3, 14, 15, 0),
            hidden: false,
            mime: Some("text/x-rust".to_string()),
            content: Some(SAMPLE_TYPES_RS.to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "rs:error".to_string(),
            name: "error.rs".to_string(),
            parent_id: Some("dir:projects".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 1_904,
            modified_at: d(2026, 3, 14, 14, 52),
            hidden: false,
            mime: Some("text/x-rust".to_string()),
            content: Some(SAMPLE_ERROR_RS.to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },
        FsNode {
            id: "rs:cargo".to_string(),
            name: "Cargo.toml".to_string(),
            parent_id: Some("dir:projects".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 836,
            modified_at: d(2026, 3, 14, 14, 30),
            hidden: false,
            mime: Some("text/plain".to_string()),
            content: Some(r#"[workspace]
resolver = "3"
members = ["crates/*"]
exclude = []

[workspace.package]
version = "0.1.0"
edition = "2024"
license = "MIT"
publish = false

[profile.dev]
debug = "line-tables-only"#.to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },

        // Hidden file
        FsNode {
            id: "hid:1".to_string(),
            name: ".thumb-index-lock".to_string(),
            parent_id: Some("dir:nomedia".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 128,
            modified_at: d(2026, 3, 14, 8, 12),
            hidden: true,
            mime: Some("text/plain".to_string()),
            content: Some("locked=false\nbudget_mb=64\n".to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        },

        // Pre-seeded Trash items
        FsNode {
            id: "tr:1".to_string(),
            name: "draft_budget_old.xlsx".to_string(),
            parent_id: Some("dir:documents".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Trash,
            size: 46_080,
            modified_at: d(2026, 3, 6, 11, 20),
            hidden: false,
            mime: Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_string()),
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: Some("dir:documents".to_string()),
            trashed_from_path: Some("Internal storage / Documents".to_string()),
            trashed_at: Some(d(2026, 3, 13, 18, 0)),
            remote_id: None,
        },
        FsNode {
            id: "tr:2".to_string(),
            name: "IMG_20260302_blur.jpg".to_string(),
            parent_id: Some("dir:camera".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Trash,
            size: 2_810_000,
            modified_at: d(2026, 3, 2, 19, 10),
            hidden: false,
            mime: Some("image/jpeg".to_string()),
            content: None,
            image_url: Some(IMG_BRIDGE.to_string()),
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: Some("dir:camera".to_string()),
            trashed_from_path: Some("Internal storage / Pictures / Camera".to_string()),
            trashed_at: Some(d(2026, 3, 12, 22, 15)),
            remote_id: None,
        },
        FsNode {
            id: "tr:3".to_string(),
            name: "temp_export.log".to_string(),
            parent_id: Some("dir:download".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Trash,
            size: 18_432,
            modified_at: d(2026, 3, 7, 14, 4),
            hidden: false,
            mime: Some("text/plain".to_string()),
            content: Some("[info] cache warm finished in 42ms\n[info] 0 stale handles remaining".to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: Some("dir:download".to_string()),
            trashed_from_path: Some("Internal storage / Download".to_string()),
            trashed_at: Some(d(2026, 3, 14, 7, 30)),
            remote_id: None,
        },

        // Remote SFTP sample root
        FsNode {
            id: "remote:nas".to_string(),
            name: "studio-nas.local".to_string(),
            parent_id: None,
            kind: NodeKind::Dir,
            backend: BackendKind::Remote,
            size: 0,
            modified_at: d(2026, 3, 14, 10, 0),
            hidden: false,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: Some("conn:nas".to_string()),
        },
        FsNode {
            id: "remote:nas:builds".to_string(),
            name: "android-builds".to_string(),
            parent_id: Some("remote:nas".to_string()),
            kind: NodeKind::Dir,
            backend: BackendKind::Remote,
            size: 0,
            modified_at: d(2026, 3, 14, 9, 45),
            hidden: false,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: Some("conn:nas".to_string()),
        },
        FsNode {
            id: "remote:nas:apk".to_string(),
            name: "rustyfiles-arm64-release.apk".to_string(),
            parent_id: Some("remote:nas:builds".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Remote,
            size: 12_480_000,
            modified_at: d(2026, 3, 14, 9, 42),
            hidden: false,
            mime: Some("application/vnd.android.package-archive".to_string()),
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: Some("conn:nas".to_string()),
        },
        FsNode {
            id: "remote:nas:notes".to_string(),
            name: "deploy-checklist.md".to_string(),
            parent_id: Some("remote:nas".to_string()),
            kind: NodeKind::File,
            backend: BackendKind::Remote,
            size: 1_120,
            modified_at: d(2026, 3, 13, 16, 15),
            hidden: false,
            mime: Some("text/markdown".to_string()),
            content: Some("# Deployment Checklist\n- Verify SHA-256 checksum before sideloading.\n- Keep credentials strictly in Android Keystore.\n- Run bench/gate.py against release binary.".to_string()),
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: Some("conn:nas".to_string()),
        },
    ]
}

/// Default app settings — exact port of DEFAULT_SETTINGS from seedData.ts
pub fn default_settings() -> AppSettings {
    AppSettings::default()
}

/// Initial pinned (favorite) IDs — exact port of INITIAL_PINNED_IDS from favorites.ts
pub fn initial_pinned_ids() -> Vec<String> {
    vec![
        "dir:download".to_string(),
        "dir:documents".to_string(),
        "dir:camera".to_string(),
    ]
}

/// Initial Ferry peers — exact port of INITIAL_FERRY_PEERS from seedData.ts
pub fn initial_ferry_peers() -> Vec<FerryPeer> {
    vec![
        FerryPeer {
            id: "peer:1".to_string(),
            name: "Pixel 9 Pro".to_string(),
            device: "Android · Wi-Fi Direct".to_string(),
            trusted: true,
            pairing_pin: "482-910".to_string(),
            distance_label: "Same desk".to_string(),
        },
        FerryPeer {
            id: "peer:2".to_string(),
            name: "Workstation".to_string(),
            device: "Linux · Local LAN".to_string(),
            trusted: true,
            pairing_pin: "719-304".to_string(),
            distance_label: "2 m away".to_string(),
        },
        FerryPeer {
            id: "peer:3".to_string(),
            name: "Tab S9".to_string(),
            device: "Android · Nearby".to_string(),
            trusted: false,
            pairing_pin: "605-218".to_string(),
            distance_label: "Nearby".to_string(),
        },
    ]
}

/// Initial remote connections — exact port of INITIAL_REMOTES from seedData.ts
pub fn initial_remotes() -> Vec<RemoteConnection> {
    vec![
        RemoteConnection {
            id: "conn:nas".to_string(),
            label: "Studio NAS".to_string(),
            protocol: RemoteProtocol::Sftp,
            host: "studio-nas.local".to_string(),
            port: 22,
            username: "deploy".to_string(),
            auth_method: AuthMethod::Key,
            credential_stored_in_keystore: true,
            connected: true,
            root_node_id: "remote:nas".to_string(),
            last_connected_at: Some(d(2026, 3, 14, 10, 0)),
        },
    ]
}

/// Initial incoming transfers — exact port of INITIAL_INCOMING_TRANSFERS from favorites.ts
pub fn initial_incoming_transfers() -> Vec<IncomingTransfer> {
    vec![
        IncomingTransfer {
            id: "in:1".to_string(),
            sender_name: "Pixel 9 Pro".to_string(),
            sender_device: "Android · Wi-Fi Direct".to_string(),
            file_name: "harbour_trip_photos.zip".to_string(),
            size_bytes: 18_420_000,
            status: TransferStatus::Pending,
            progress: 0,
            created_at: d(2026, 11, 14, 14, 18),
        },
        IncomingTransfer {
            id: "in:2".to_string(),
            sender_name: "Workstation".to_string(),
            sender_device: "Linux · Local LAN".to_string(),
            file_name: "design_review_notes.pdf".to_string(),
            size_bytes: 2_310_000,
            status: TransferStatus::Pending,
            progress: 0,
            created_at: d(2026, 11, 14, 14, 12),
        },
    ]
}

/// Initial job entries (empty by default — jobs are created dynamically)
pub fn initial_jobs() -> Vec<JobEntry> {
    vec![]
}

/// Initial tabs — single home tab
pub fn initial_tabs() -> Vec<TabState> {
    vec![
        TabState {
            id: "tab:home".to_string(),
            label: "Internal storage".to_string(),
            location_id: ROOT_INTERNAL_ID.to_string(),
            archive_sub_path: String::new(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_seed_nodes_count() {
        let nodes = initial_nodes();
        // Should have exactly the same count as TypeScript prototype
        assert_eq!(nodes.len(), 64);
    }

    #[test]
    fn test_root_exists() {
        let nodes = initial_nodes();
        let root = nodes.iter().find(|n| n.id == ROOT_INTERNAL_ID).expect("root missing");
        assert_eq!(root.name, "Internal storage");
        assert_eq!(root.kind, NodeKind::Dir);
        assert_eq!(root.backend, BackendKind::Local);
    }

    #[test]
    fn test_trash_items_exist() {
        let nodes = initial_nodes();
        let trash: Vec<_> = nodes.iter().filter(|n| n.backend == BackendKind::Trash).collect();
        assert_eq!(trash.len(), 3);
        assert!(trash.iter().any(|n| n.id == "tr:1"));
        assert!(trash.iter().any(|n| n.id == "tr:2"));
        assert!(trash.iter().any(|n| n.id == "tr:3"));
    }

    #[test]
    fn test_archive_nodes_have_entries() {
        let nodes = initial_nodes();
        let archives: Vec<_> = nodes.iter().filter(|n| n.kind == NodeKind::Archive).collect();
        assert_eq!(archives.len(), 5);
        for arc in archives {
            assert!(arc.archive_entries.is_some());
            assert!(arc.archive_format.is_some());
        }
    }

    #[test]
    fn test_default_settings() {
        let s = default_settings();
        assert_eq!(s.theme, ThemeMode::Dark);
        assert_eq!(s.default_sort, SortField::Name);
        assert_eq!(s.default_sort_dir, SortDir::Asc);
        assert!(!s.show_hidden);
        assert!(s.thumbnails_enabled);
        assert_eq!(s.density, Density::Standard);
        assert!(s.name_index_enabled);
        assert_eq!(s.cache_budget_mb, 64);
        assert_eq!(s.ferry_visibility, FerryVisibility::Trusted);
        assert_eq!(s.trash_retention_days, 30);
        assert!(!s.remote_enabled);
    }

    #[test]
    fn test_initial_pinned_ids() {
        let pinned = initial_pinned_ids();
        assert_eq!(pinned.len(), 3);
        assert!(pinned.contains(&"dir:download".to_string()));
        assert!(pinned.contains(&"dir:documents".to_string()));
        assert!(pinned.contains(&"dir:camera".to_string()));
    }

    #[test]
    fn test_initial_ferry_peers() {
        let peers = initial_ferry_peers();
        assert_eq!(peers.len(), 3);
        assert!(peers[0].trusted);
        assert!(peers[1].trusted);
        assert!(!peers[2].trusted);
    }

    #[test]
    fn test_initial_remotes() {
        let remotes = initial_remotes();
        assert_eq!(remotes.len(), 1);
        assert_eq!(remotes[0].protocol, RemoteProtocol::Sftp);
        assert_eq!(remotes[0].auth_method, AuthMethod::Key);
        assert!(remotes[0].credential_stored_in_keystore);
    }

    #[test]
    fn test_initial_incoming_transfers() {
        let transfers = initial_incoming_transfers();
        assert_eq!(transfers.len(), 2);
        assert_eq!(transfers[0].status, TransferStatus::Pending);
        assert_eq!(transfers[1].status, TransferStatus::Pending);
    }

    #[test]
    fn test_now_ms_is_correct() {
        // Date.UTC(2026, 11, 20, 10, 0, 0) = 2026-12-20 10:00:00 UTC
        assert_eq!(NOW_MS, 1_776_727_600_000);
    }
}