import { ROOT_INTERNAL_ID } from './fsOps';
import type { AppSettings, FerryPeer, FsNode, RemoteConnection } from './fsTypes';

const d = (year: number, month: number, day: number, hour = 10, min = 15) =>
  Date.UTC(year, month - 1, day, hour, min, 0);

// Generated photographic assets (stored in /src/assets/images/)
const IMG_MOUNTAIN = '/src/assets/images/camera_mountain_dusk_1797713510163.jpg';
const IMG_ESPRESSO = '/src/assets/images/camera_espresso_desk_1797713506659.jpg';
const IMG_BRIDGE = '/src/assets/images/camera_coastal_bridge_1797713510521.jpg';
const IMG_GLASSHOUSE = '/src/assets/images/camera_botanical_glasshouse_1797713510668.jpg';

const SAMPLE_TYPES_RS = `use std::ffi::OsString;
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
/// \`path\`; direct filesystem paths use the host \`OsString\` representation.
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
}`;

const SAMPLE_ERROR_RS = `use std::fmt;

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
}`;

export const INITIAL_NODES: FsNode[] = [
  // Root
  { id: ROOT_INTERNAL_ID, name: 'Internal storage', parentId: null, kind: 'dir', backend: 'local', size: 0, modifiedAt: d(2026, 3, 14, 14, 22) },

  // Top-level Android folders
  { id: 'dir:download', name: 'Download', parentId: ROOT_INTERNAL_ID, kind: 'dir', backend: 'local', size: 0, modifiedAt: d(2026, 3, 14, 14, 10) },
  { id: 'dir:pictures', name: 'Pictures', parentId: ROOT_INTERNAL_ID, kind: 'dir', backend: 'local', size: 0, modifiedAt: d(2026, 3, 14, 12, 30) },
  { id: 'dir:documents', name: 'Documents', parentId: ROOT_INTERNAL_ID, kind: 'dir', backend: 'local', size: 0, modifiedAt: d(2026, 3, 13, 17, 45) },
  { id: 'dir:music', name: 'Music', parentId: ROOT_INTERNAL_ID, kind: 'dir', backend: 'local', size: 0, modifiedAt: d(2026, 3, 8, 9, 20) },
  { id: 'dir:projects', name: 'RustyFiles', parentId: ROOT_INTERNAL_ID, kind: 'dir', backend: 'local', size: 0, modifiedAt: d(2026, 3, 14, 15, 0) },
  { id: 'dir:nomedia', name: '.cache', parentId: ROOT_INTERNAL_ID, kind: 'dir', backend: 'local', hidden: true, size: 0, modifiedAt: d(2026, 3, 14, 8, 12) },

  // Download/invoices (matches RustyFiles preview screenshot!)
  { id: 'dir:invoices', name: 'invoices', parentId: 'dir:download', kind: 'dir', backend: 'local', size: 0, modifiedAt: d(2026, 3, 14, 9, 14) },
  { id: 'dir:invoices_march', name: 'march', parentId: 'dir:invoices', kind: 'dir', backend: 'local', size: 0, modifiedAt: d(2026, 3, 12, 11, 5) },
  { id: 'dir:invoices_paid', name: 'paid', parentId: 'dir:invoices', kind: 'dir', backend: 'local', size: 0, modifiedAt: d(2026, 3, 14, 8, 40) },
  { id: 'f:inv1', name: 'invoice_2026-01.pdf', parentId: 'dir:invoices', kind: 'file', backend: 'local', size: 1_258_291, modifiedAt: d(2026, 3, 14, 9, 12), content: 'PDF-1.7\nInvoice #2026-01\nVendor: Northwind Logistics\nIssued: 14 Mar 2026\nTotal Due: $1,420.00\nStatus: Paid via wire transfer.' },
  { id: 'f:inv2', name: 'invoice_2026-02.pdf', parentId: 'dir:invoices', kind: 'file', backend: 'local', size: 1_468_006, modifiedAt: d(2026, 3, 14, 9, 14), content: 'PDF-1.7\nInvoice #2026-02\nVendor: Harbour Freight Press\nIssued: 14 Mar 2026\nTotal Due: $890.50\nStatus: Scheduled.' },
  { id: 'f:inv3', name: 'invoice_2026-03.pdf', parentId: 'dir:invoices', kind: 'file', backend: 'local', size: 1_240_120, modifiedAt: d(2026, 3, 12, 9, 14), content: 'PDF-1.7\nInvoice #2026-03\nVendor: Cedar Mill Studio\nIssued: 12 Mar 2026\nTotal Due: $2,110.00' },
  { id: 'f:inv_sum', name: 'invoice_summary.xlsx', parentId: 'dir:invoices', kind: 'file', backend: 'local', size: 83_968, modifiedAt: d(2026, 3, 10, 16, 20), content: 'Period,Invoice,Vendor,Amount\n2026-01,2026-01,Northwind Logistics,1420.00\n2026-02,2026-02,Harbour Freight Press,890.50\n2026-03,2026-03,Cedar Mill Studio,2110.00' },
  { id: 'f:notes_m', name: 'notes_march.txt', parentId: 'dir:invoices', kind: 'file', backend: 'local', size: 4_096, modifiedAt: d(2026, 3, 9, 13, 0), content: 'March reconciliation notes\n\n- Confirm receipt for invoice_2026-01.pdf before Friday.\n- Move paid receipts into the paid/ subfolder once cleared.\n- Archive Q1 bundle as ZIP for bookkeeping.' },
  { id: 'f:inv_paid_1', name: 'receipt_2026-01.pdf', parentId: 'dir:invoices_paid', kind: 'file', backend: 'local', size: 612_400, modifiedAt: d(2026, 3, 14, 8, 40), content: 'Receipt confirmed for invoice_2026-01.pdf ($1,420.00).' },
  { id: 'f:inv_m1', name: 'invoice_2026-03.pdf', parentId: 'dir:invoices_march', kind: 'file', backend: 'local', size: 1_480_220, modifiedAt: d(2026, 3, 14, 14, 22), content: 'Updated revision of invoice_2026-03.pdf — handy for testing copy/move conflict dialogs!' },
  { id: 'f:inv_m2', name: 'travel_receipt.txt', parentId: 'dir:invoices_march', kind: 'file', backend: 'local', size: 2_048, modifiedAt: d(2026, 3, 11, 18, 12), content: 'Rail ticket Oslo -> Bergen\nDate: 11 Mar 2026\nAmount: 649 NOK' },

  // Download archives (WP-5)
  {
    id: 'arc:delivery',
    name: 'delivery_photos.zip',
    parentId: 'dir:download',
    kind: 'archive',
    backend: 'local',
    size: 50_331_648,
    modifiedAt: d(2026, 3, 13, 11, 20),
    archiveFormat: 'zip',
    mime: 'application/zip',
    archiveEntries: [
      { path: 'covers/mountain_dusk.jpg', isDir: false, size: 4_404_019, compressedSize: 4_120_000, modifiedAt: d(2026, 3, 13, 10, 12), imageUrl: IMG_MOUNTAIN },
      { path: 'covers/coastal_bridge.jpg', isDir: false, size: 3_984_588, compressedSize: 3_760_100, modifiedAt: d(2026, 3, 12, 16, 40), imageUrl: IMG_BRIDGE },
      { path: 'details/espresso_desk.jpg', isDir: false, size: 2_891_422, compressedSize: 2_690_000, modifiedAt: d(2026, 3, 11, 9, 15), imageUrl: IMG_ESPRESSO },
      { path: 'details/manifest.txt', isDir: false, size: 512, compressedSize: 240, modifiedAt: d(2026, 3, 13, 11, 18), content: 'Delivery bundle manifest\n- 3 high-resolution plates\n- Verified safe relative paths (zip-slip guarded)' },
    ],
  },
  {
    id: 'arc:release',
    name: 'rfa-core-snapshot.tar.gz',
    parentId: 'dir:download',
    kind: 'archive',
    backend: 'local',
    size: 1_820_400,
    modifiedAt: d(2026, 3, 12, 19, 30),
    archiveFormat: 'tar.gz',
    mime: 'application/gzip',
    archiveEntries: [
      { path: 'src/types.rs', isDir: false, size: 4_218, compressedSize: 1_512, modifiedAt: d(2026, 3, 12, 19, 25), content: SAMPLE_TYPES_RS },
      { path: 'src/error.rs', isDir: false, size: 1_904, compressedSize: 780, modifiedAt: d(2026, 3, 12, 19, 26), content: SAMPLE_ERROR_RS },
      { path: 'README.md', isDir: false, size: 1_024, compressedSize: 480, modifiedAt: d(2026, 3, 12, 19, 28), content: '# rfa-core snapshot\n\nExtracted from rustyfiles-android workspace.\nZero heap allocation per list row.' },
    ],
  },
  {
    id: 'arc:backup7z',
    name: 'field_notes_2026.7z',
    parentId: 'dir:documents',
    kind: 'archive',
    backend: 'local',
    size: 642_100,
    modifiedAt: d(2026, 3, 10, 21, 5),
    archiveFormat: '7z',
    mime: 'application/x-7z-compressed',
    archiveEntries: [
      { path: 'journal/day-01.md', isDir: false, size: 1_240, compressedSize: 510, modifiedAt: d(2026, 3, 9, 20, 0), content: '# Day 01\n\nStarted drafting the Slint token table for RustyFiles Android.' },
      { path: 'journal/day-02.md', isDir: false, size: 1_680, compressedSize: 640, modifiedAt: d(2026, 3, 10, 20, 0), content: '# Day 02\n\nVerified WCAG contrast pairs for warm parchment light and obsidian dark themes.' },
    ],
  },

  // Pictures/Camera with REAL generated photography
  { id: 'dir:camera', name: 'Camera', parentId: 'dir:pictures', kind: 'dir', backend: 'local', size: 0, modifiedAt: d(2026, 3, 14, 14, 22) },
  { id: 'dir:edited', name: 'Edited', parentId: 'dir:pictures', kind: 'dir', backend: 'local', size: 0, modifiedAt: d(2026, 3, 11, 15, 0) },
  {
    id: 'img:1',
    name: 'IMG_20260314_142233.jpg',
    parentId: 'dir:camera',
    kind: 'file',
    backend: 'local',
    size: 4_404_019,
    modifiedAt: d(2026, 3, 14, 14, 22),
    mime: 'image/jpeg',
    imageUrl: IMG_MOUNTAIN,
    dimensions: { width: 3840, height: 2880 },
  },
  {
    id: 'img:2',
    name: 'IMG_20260309_180412.jpg',
    parentId: 'dir:camera',
    kind: 'file',
    backend: 'local',
    size: 3_984_588,
    modifiedAt: d(2026, 3, 9, 18, 4),
    mime: 'image/jpeg',
    imageUrl: IMG_BRIDGE,
    dimensions: { width: 3840, height: 2880 },
  },
  {
    id: 'img:3',
    name: 'Ferry_2026-03-10_001.jpg',
    parentId: 'dir:camera',
    kind: 'file',
    backend: 'local',
    size: 2_726_297,
    modifiedAt: d(2026, 3, 10, 11, 30),
    mime: 'image/jpeg',
    imageUrl: IMG_ESPRESSO,
    dimensions: { width: 3200, height: 2400 },
  },
  {
    id: 'img:4',
    name: 'Conservatory_20260312.jpg',
    parentId: 'dir:camera',
    kind: 'file',
    backend: 'local',
    size: 3_145_728,
    modifiedAt: d(2026, 3, 12, 13, 15),
    mime: 'image/jpeg',
    imageUrl: IMG_GLASSHOUSE,
    dimensions: { width: 3600, height: 2700 },
  },
  {
    id: 'img:edited1',
    name: 'cover_ridge_grade.jpg',
    parentId: 'dir:edited',
    kind: 'file',
    backend: 'local',
    size: 2_190_000,
    modifiedAt: d(2026, 3, 11, 15, 0),
    mime: 'image/jpeg',
    imageUrl: IMG_MOUNTAIN,
    dimensions: { width: 2560, height: 1920 },
  },

  // Documents & Reports (matches RustyFiles Pro reference screens!)
  { id: 'dir:reports', name: 'Reports', parentId: 'dir:documents', kind: 'dir', backend: 'local', size: 0, modifiedAt: d(2026, 12, 12, 10, 0) },
  { id: 'dir:reports_archive', name: 'Archive', parentId: 'dir:reports', kind: 'dir', backend: 'local', size: 0, modifiedAt: d(2026, 12, 10, 14, 0) },
  { id: 'dir:reports_invoices', name: 'Invoices', parentId: 'dir:reports', kind: 'dir', backend: 'local', size: 0, modifiedAt: d(2026, 12, 8, 9, 30) },
  {
    id: 'f:rep_q3',
    name: 'Q3-report.pdf',
    parentId: 'dir:reports',
    kind: 'file',
    backend: 'local',
    size: 2_516_582,
    modifiedAt: d(2026, 12, 12, 10, 15),
    mime: 'application/pdf',
    content: 'PDF-1.7\nRustyFiles Quarterly Report — Q3 2026\n\nHighlights:\n- Latency reduced by 38% across large directory listings.\n- Thumbnail cache bounded strictly to 64 MB.\n- Verified zero data loss across undo/redo journal tests.',
  },
  {
    id: 'f:rep_budget',
    name: 'budget.xlsx',
    parentId: 'dir:reports',
    kind: 'file',
    backend: 'local',
    size: 317_440,
    modifiedAt: d(2026, 12, 10, 16, 20),
    mime: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    content: 'Category,Planned,Actual\nStorage,1200,1080\nDevices,3400,3290\nHosting,850,810',
  },
  {
    id: 'f:rep_photo',
    name: 'team-photo.jpg',
    parentId: 'dir:reports',
    kind: 'file',
    backend: 'local',
    size: 4_299_161,
    modifiedAt: d(2026, 12, 8, 12, 40),
    mime: 'image/jpeg',
    imageUrl: IMG_GLASSHOUSE,
    dimensions: { width: 3600, height: 2700 },
  },
  {
    id: 'f:rep_notes',
    name: 'notes.txt',
    parentId: 'dir:reports',
    kind: 'file',
    backend: 'local',
    size: 6_144,
    modifiedAt: d(2026, 12, 2, 9, 10),
    mime: 'text/plain',
    content: 'Release notes checklist:\n- Confirm SHA-256 checksum on Q3-report.pdf\n- Archive signed spreadsheets into Archive/\n- Share bundle via nearby Transfers',
  },
  {
    id: 'arc:rep_site',
    name: 'site-plan.zip',
    parentId: 'dir:reports',
    kind: 'archive',
    backend: 'local',
    size: 39_845_888,
    modifiedAt: d(2026, 11, 28, 15, 0),
    archiveFormat: 'zip',
    mime: 'application/zip',
    archiveEntries: [
      { path: 'blueprints/floor_1.jpg', isDir: false, size: 3_200_000, compressedSize: 2_980_000, modifiedAt: d(2026, 11, 28, 14, 0), imageUrl: IMG_BRIDGE },
      { path: 'blueprints/overview.txt', isDir: false, size: 1_024, compressedSize: 480, modifiedAt: d(2026, 11, 28, 14, 15), content: 'Site plan bundle — revision 4\nChecksum verified.' },
    ],
  },
  {
    id: 'f:rep_inv_recent',
    name: 'Invoice-0412.pdf',
    parentId: 'dir:reports_invoices',
    kind: 'file',
    backend: 'local',
    size: 2_516_582,
    modifiedAt: d(2026, 12, 20, 11, 30),
    mime: 'application/pdf',
    content: 'PDF-1.7\nInvoice #0412\nIssued: Today\nAmount: $2,480.00\nStatus: Pending review.',
  },
  {
    id: 'doc:readme',
    name: 'README.md',
    parentId: 'dir:documents',
    kind: 'file',
    backend: 'local',
    size: 2_562,
    modifiedAt: d(2026, 3, 13, 17, 45),
    content: `# RustyFiles for Android\n\nA file manager written in Rust that never waits on the disk.\nPriorities, in order:\n1. Low memory use\n2. Fast response\n\n## Completed modules\n- rfa-api: backend-neutral contracts\n- rfa-core: entry arena & snapshot sorting\n- rfa-fs: storage backends & watchers\n- rfa-ops: file jobs, conflict policy, trash & undo/redo journal\n- rfa-archive: zip-slip-safe virtual archive browsing\n- rfa-thumb: bounded thumbnail cache\n- rfa-index: instant name index\n- rfa-nearby: Ferry peer transfer\n- rfa-ui: neutral light & dark RustyFiles Pro UI\n- rfa-preview: bounded quick preview with syntax & hex views\n- rfa-net: feature-flagged SFTP/FTP remote locations`,
  },
  {
    id: 'doc:tokens',
    name: 'design_tokens_summary.json',
    parentId: 'dir:documents',
    kind: 'file',
    backend: 'local',
    size: 4_820,
    modifiedAt: d(2026, 3, 12, 16, 10),
    content: JSON.stringify(
      {
        theme: 'warm-parchment-and-espresso',
        light: {
          background: '#F5F1EA',
          surface: '#FCFAF6',
          ink: '#1E1A17',
          accent: '#C24C18',
        },
        dark: {
          background: '#171513',
          surface: '#1F1C19',
          ink: '#F5F0E8',
          accent: '#E8622C',
        },
        touchTargetMinDp: 48,
      },
      null,
      2
    ),
  },

  // Music & video metadata
  {
    id: 'aud:1',
    name: 'harbour_rain_field_rec.flac',
    parentId: 'dir:music',
    kind: 'file',
    backend: 'local',
    size: 18_432_000,
    modifiedAt: d(2026, 3, 8, 9, 20),
    mime: 'audio/flac',
    durationSec: 214,
  },
  {
    id: 'vid:1',
    name: 'ferry_crossing_clip.mp4',
    parentId: 'dir:pictures',
    kind: 'file',
    backend: 'local',
    size: 42_900_000,
    modifiedAt: d(2026, 3, 10, 12, 10),
    mime: 'video/mp4',
    durationSec: 68,
    dimensions: { width: 1920, height: 1080 },
  },

  // RustyFiles source folder (real snippets from cloned repo!)
  { id: 'rs:types', name: 'types.rs', parentId: 'dir:projects', kind: 'file', backend: 'local', size: 3_420, modifiedAt: d(2026, 3, 14, 15, 0), content: SAMPLE_TYPES_RS },
  { id: 'rs:error', name: 'error.rs', parentId: 'dir:projects', kind: 'file', backend: 'local', size: 1_904, modifiedAt: d(2026, 3, 14, 14, 52), content: SAMPLE_ERROR_RS },
  { id: 'rs:cargo', name: 'Cargo.toml', parentId: 'dir:projects', kind: 'file', backend: 'local', size: 836, modifiedAt: d(2026, 3, 14, 14, 30), content: `[workspace]\nresolver = "3"\nmembers = ["crates/*"]\nexclude = []\n\n[workspace.package]\nversion = "0.1.0"\nedition = "2024"\nlicense = "MIT"\npublish = false\n\n[profile.dev]\ndebug = "line-tables-only"` },

  // Hidden file
  { id: 'hid:1', name: '.thumb-index-lock', parentId: 'dir:nomedia', kind: 'file', backend: 'local', hidden: true, size: 128, modifiedAt: d(2026, 3, 14, 8, 12), content: 'locked=false\nbudget_mb=64\n' },

  // Pre-seeded Trash items (matches Home preview "Trash · 3 items")
  {
    id: 'tr:1',
    name: 'draft_budget_old.xlsx',
    parentId: 'dir:documents',
    kind: 'file',
    backend: 'trash',
    size: 46_080,
    modifiedAt: d(2026, 3, 6, 11, 20),
    trashedFromParentId: 'dir:documents',
    trashedFromPath: 'Internal storage / Documents',
    trashedAt: d(2026, 3, 13, 18, 0),
  },
  {
    id: 'tr:2',
    name: 'IMG_20260302_blur.jpg',
    parentId: 'dir:camera',
    kind: 'file',
    backend: 'trash',
    size: 2_810_000,
    modifiedAt: d(2026, 3, 2, 19, 10),
    imageUrl: IMG_BRIDGE,
    trashedFromParentId: 'dir:camera',
    trashedFromPath: 'Internal storage / Pictures / Camera',
    trashedAt: d(2026, 3, 12, 22, 15),
  },
  {
    id: 'tr:3',
    name: 'temp_export.log',
    parentId: 'dir:download',
    kind: 'file',
    backend: 'trash',
    size: 18_432,
    modifiedAt: d(2026, 3, 7, 14, 4),
    content: '[info] cache warm finished in 42ms\n[info] 0 stale handles remaining',
    trashedFromParentId: 'dir:download',
    trashedFromPath: 'Internal storage / Download',
    trashedAt: d(2026, 3, 14, 7, 30),
  },

  // Remote SFTP sample root (WP-13, shown when Remote Locations feature flag is enabled)
  { id: 'remote:nas', name: 'studio-nas.local', parentId: null, kind: 'dir', backend: 'remote', remoteId: 'conn:nas', size: 0, modifiedAt: d(2026, 3, 14, 10, 0) },
  { id: 'remote:nas:builds', name: 'android-builds', parentId: 'remote:nas', kind: 'dir', backend: 'remote', remoteId: 'conn:nas', size: 0, modifiedAt: d(2026, 3, 14, 9, 45) },
  { id: 'remote:nas:apk', name: 'rustyfiles-arm64-release.apk', parentId: 'remote:nas:builds', kind: 'file', backend: 'remote', remoteId: 'conn:nas', size: 12_480_000, modifiedAt: d(2026, 3, 14, 9, 42) },
  { id: 'remote:nas:notes', name: 'deploy-checklist.md', parentId: 'remote:nas', kind: 'file', backend: 'remote', remoteId: 'conn:nas', size: 1_120, modifiedAt: d(2026, 3, 13, 16, 15), content: '# Deployment Checklist\n- Verify SHA-256 checksum before sideloading.\n- Keep credentials strictly in Android Keystore.\n- Run bench/gate.py against release binary.' },
];

export const INITIAL_FERRY_PEERS: FerryPeer[] = [
  { id: 'peer:1', name: 'Pixel 9 Pro', device: 'Android · Wi-Fi Direct', trusted: true, pairingPin: '482-910', distanceLabel: 'Same desk' },
  { id: 'peer:2', name: 'Workstation', device: 'Linux · Local LAN', trusted: true, pairingPin: '719-304', distanceLabel: '2 m away' },
  { id: 'peer:3', name: 'Tab S9', device: 'Android · Nearby', trusted: false, pairingPin: '605-218', distanceLabel: 'Nearby' },
];

export const INITIAL_REMOTES: RemoteConnection[] = [
  {
    id: 'conn:nas',
    label: 'Studio NAS',
    protocol: 'sftp',
    host: 'studio-nas.local',
    port: 22,
    username: 'deploy',
    authMethod: 'key',
    credentialStoredInKeystore: true,
    connected: true,
    rootNodeId: 'remote:nas',
    lastConnectedAt: d(2026, 3, 14, 10, 0),
  },
];

export const DEFAULT_SETTINGS: AppSettings = {
  theme: 'dark',
  defaultSort: 'name',
  defaultSortDir: 'asc',
  showHidden: false,
  thumbnailsEnabled: true,
  density: 'standard',
  nameIndexEnabled: true,
  cacheBudgetMb: 64,
  cacheUsedMb: 18,
  ferryVisibility: 'trusted',
  trashRetentionDays: 30,
  remoteEnabled: false,
  dynamicColor: false,
};
