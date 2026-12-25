/*!
 * Core data model for RustyFiles Android UI (rfa-ui crate).
 * Mirrors prototype/src/lib/fsTypes.ts, fsOps.ts, and related logic modules.
 * Edition 2024, #![forbid(unsafe_code)], std + regex only.
 */

/// Root internal storage virtual node ID.
pub const ROOT_INTERNAL_ID: &str = "root:internal";
/// 100k benchmark virtual folder ID.
pub const BENCH_100K_ID: &str = "virtual:bench-100k";

/// Backend kind: local filesystem, virtual archive, trash, or remote.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BackendKind {
    Local,
    Archive,
    Trash,
    Remote,
}

impl BackendKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            BackendKind::Local => "local",
            BackendKind::Archive => "archive",
            BackendKind::Trash => "trash",
            BackendKind::Remote => "remote",
        }
    }
}

/// Node kind: directory, file, or archive container.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeKind {
    Dir,
    File,
    Archive,
}

impl NodeKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            NodeKind::Dir => "dir",
            NodeKind::File => "file",
            NodeKind::Archive => "archive",
        }
    }
}

/// Supported archive formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArchiveFormat {
    Zip,
    TarGz,
    SevenZ,
}

impl ArchiveFormat {
    pub fn as_str(&self) -> &'static str {
        match self {
            ArchiveFormat::Zip => "zip",
            ArchiveFormat::TarGz => "tar.gz",
            ArchiveFormat::SevenZ => "7z",
        }
    }
}

/// High-level file category for UI chips and storage breakdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileCategory {
    Folder,
    Image,
    Document,
    Code,
    Archive,
    Audio,
    Video,
    Other,
}

impl FileCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            FileCategory::Folder => "folder",
            FileCategory::Image => "image",
            FileCategory::Document => "document",
            FileCategory::Code => "code",
            FileCategory::Archive => "archive",
            FileCategory::Audio => "audio",
            FileCategory::Video => "video",
            FileCategory::Other => "other",
        }
    }
}

/// Sort field for directory listings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SortField {
    Name,
    Size,
    ModifiedAt,
    Type,
}

impl SortField {
    pub fn as_str(&self) -> &'static str {
        match self {
            SortField::Name => "name",
            SortField::Size => "size",
            SortField::ModifiedAt => "modifiedAt",
            SortField::Type => "type",
        }
    }
}

/// Sort direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SortDir {
    Asc,
    Desc,
}

impl SortDir {
    pub fn as_str(&self) -> &'static str {
        match self {
            SortDir::Asc => "asc",
            SortDir::Desc => "desc",
        }
    }
}

/// View mode: list or grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ViewMode {
    List,
    Grid,
}

impl ViewMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ViewMode::List => "list",
            ViewMode::Grid => "grid",
        }
    }
}

/// Density: standard or compact.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Density {
    Standard,
    Compact,
}

impl Density {
    pub fn as_str(&self) -> &'static str {
        match self {
            Density::Standard => "standard",
            Density::Compact => "compact",
        }
    }
}

/// Theme mode: system, light, or dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ThemeMode::System => "system",
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
    }
}

/// Conflict resolution policy for copy/move operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConflictPolicy {
    Replace,
    KeepBoth,
    Skip,
}

impl ConflictPolicy {
    pub fn as_str(&self) -> &'static str {
        match self {
            ConflictPolicy::Replace => "replace",
            ConflictPolicy::KeepBoth => "keep_both",
            ConflictPolicy::Skip => "skip",
        }
    }
}

/// Transfer mode: copy or move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransferMode {
    Copy,
    Move,
}

impl TransferMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            TransferMode::Copy => "copy",
            TransferMode::Move => "move",
        }
    }
}

/// Job kind for operations queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JobKind {
    Copy,
    Move,
    Trash,
    Restore,
    Delete,
    Rename,
    Extract,
    Compress,
    Ferry,
}

impl JobKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            JobKind::Copy => "copy",
            JobKind::Move => "move",
            JobKind::Trash => "trash",
            JobKind::Restore => "restore",
            JobKind::Delete => "delete",
            JobKind::Rename => "rename",
            JobKind::Extract => "extract",
            JobKind::Compress => "compress",
            JobKind::Ferry => "ferry",
        }
    }
}

/// Job status.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JobStatus {
    Queued,
    Running,
    Paused,
    Done,
    Cancelled,
    Error,
}

impl JobStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            JobStatus::Queued => "queued",
            JobStatus::Running => "running",
            JobStatus::Paused => "paused",
            JobStatus::Done => "done",
            JobStatus::Cancelled => "cancelled",
            JobStatus::Error => "error",
        }
    }
}

/// Journal entry kind for undo/redo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JournalKind {
    Rename,
    BulkRename,
    Trash,
    Restore,
    Mkdir,
    Move,
    Copy,
    Compress,
    Extract,
}

impl JournalKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            JournalKind::Rename => "rename",
            JournalKind::BulkRename => "bulk_rename",
            JournalKind::Trash => "trash",
            JournalKind::Restore => "restore",
            JournalKind::Mkdir => "mkdir",
            JournalKind::Move => "move",
            JournalKind::Copy => "copy",
            JournalKind::Compress => "compress",
            JournalKind::Extract => "extract",
        }
    }
}

/// Ferry visibility setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FerryVisibility {
    Off,
    Trusted,
    Everyone,
}

impl FerryVisibility {
    pub fn as_str(&self) -> &'static str {
        match self {
            FerryVisibility::Off => "off",
            FerryVisibility::Trusted => "trusted",
            FerryVisibility::Everyone => "everyone",
        }
    }
}

/// App route for navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AppRoute {
    Home,
    Favorites,
    Browser,
    Trash,
    Recent,
    Archives,
    Large,
    Search,
    Operations,
    Ferry,
    Remote,
    Settings,
}

impl AppRoute {
    pub fn as_str(&self) -> &'static str {
        match self {
            AppRoute::Home => "home",
            AppRoute::Favorites => "favorites",
            AppRoute::Browser => "browser",
            AppRoute::Trash => "trash",
            AppRoute::Recent => "recent",
            AppRoute::Archives => "archives",
            AppRoute::Large => "large",
            AppRoute::Search => "search",
            AppRoute::Operations => "operations",
            AppRoute::Ferry => "ferry",
            AppRoute::Remote => "remote",
            AppRoute::Settings => "settings",
        }
    }
}

/// Remote protocol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RemoteProtocol {
    Sftp,
    Ftp,
}

impl RemoteProtocol {
    pub fn as_str(&self) -> &'static str {
        match self {
            RemoteProtocol::Sftp => "sftp",
            RemoteProtocol::Ftp => "ftp",
        }
    }
}

/// Authentication method for remote connections.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AuthMethod {
    Key,
    Password,
}

impl AuthMethod {
    pub fn as_str(&self) -> &'static str {
        match self {
            AuthMethod::Key => "key",
            AuthMethod::Password => "password",
        }
    }
}

/// Search filter category.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SearchFilter {
    All,
    Folder,
    Image,
    Document,
    Code,
    Archive,
    Media,
}

impl SearchFilter {
    pub fn as_str(&self) -> &'static str {
        match self {
            SearchFilter::All => "all",
            SearchFilter::Folder => "folder",
            SearchFilter::Image => "image",
            SearchFilter::Document => "document",
            SearchFilter::Code => "code",
            SearchFilter::Archive => "archive",
            SearchFilter::Media => "media",
        }
    }
}

/// Case transform for bulk rename.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CaseTransform {
    None,
    Lower,
    Upper,
    Title,
    Kebab,
    Snake,
}

impl CaseTransform {
    pub fn as_str(&self) -> &'static str {
        match self {
            CaseTransform::None => "none",
            CaseTransform::Lower => "lower",
            CaseTransform::Upper => "upper",
            CaseTransform::Title => "title",
            CaseTransform::Kebab => "kebab",
            CaseTransform::Snake => "snake",
        }
    }
}

/// Number position for bulk rename numbering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NumberPosition {
    Prefix,
    Suffix,
}

impl NumberPosition {
    pub fn as_str(&self) -> &'static str {
        match self {
            NumberPosition::Prefix => "prefix",
            NumberPosition::Suffix => "suffix",
        }
    }
}

/// Archive entry metadata (virtual browsing).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveEntry {
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub compressed_size: u64,
    pub modified_at: i64,
    pub content: Option<String>,
    pub image_url: Option<String>,
}

/// Filesystem node — the central data type.
#[derive(Clone, Debug, PartialEq)]
pub struct FsNode {
    pub id: String,
    pub name: String,
    pub parent_id: Option<String>,
    pub kind: NodeKind,
    pub backend: BackendKind,
    pub size: u64,
    pub modified_at: i64,
    pub hidden: bool,
    pub mime: Option<String>,
    pub content: Option<String>,
    pub image_url: Option<String>,
    pub dimensions: Option<(u32, u32)>,
    pub duration_sec: Option<u32>,
    pub archive_format: Option<ArchiveFormat>,
    pub archive_entries: Option<Vec<ArchiveEntry>>,
    pub trashed_from_parent_id: Option<String>,
    pub trashed_from_path: Option<String>,
    pub trashed_at: Option<i64>,
    pub remote_id: Option<String>,
}

/// Application settings.
#[derive(Clone, Debug, PartialEq)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub default_sort: SortField,
    pub default_sort_dir: SortDir,
    pub show_hidden: bool,
    pub thumbnails_enabled: bool,
    pub density: Density,
    pub name_index_enabled: bool,
    pub cache_budget_mb: u32,
    pub cache_used_mb: u32,
    pub ferry_visibility: FerryVisibility,
    pub trash_retention_days: u32,
    pub remote_enabled: bool,
    pub dynamic_color: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            default_sort: SortField::Name,
            default_sort_dir: SortDir::Asc,
            show_hidden: false,
            thumbnails_enabled: true,
            density: Density::Standard,
            name_index_enabled: true,
            cache_budget_mb: 64,
            cache_used_mb: 18,
            ferry_visibility: FerryVisibility::Trusted,
            trash_retention_days: 30,
            remote_enabled: false,
            dynamic_color: false,
        }
    }
}

/// Pane state for split-view browsing.
#[derive(Clone, Debug, PartialEq)]
pub struct PaneState {
    pub location_id: String,
    pub archive_sub_path: String,
    pub history: Vec<(String, String)>,
    pub history_index: usize,
    pub selected_ids: Vec<String>,
}

impl PaneState {
    pub fn new(location_id: String) -> Self {
        Self {
            location_id,
            archive_sub_path: String::new(),
            history: Vec::new(),
            history_index: 0,
            selected_ids: Vec::new(),
        }
    }
}

/// Tab state.
#[derive(Clone, Debug, PartialEq)]
pub struct TabState {
    pub id: String,
    pub label: String,
    pub location_id: String,
    pub archive_sub_path: String,
}

/// Ferry peer for nearby transfers.
#[derive(Clone, Debug, PartialEq)]
pub struct FerryPeer {
    pub id: String,
    pub name: String,
    pub device: String,
    pub trusted: bool,
    pub pairing_pin: String,
    pub distance_label: String,
}

/// Remote connection configuration.
#[derive(Clone, Debug, PartialEq)]
pub struct RemoteConnection {
    pub id: String,
    pub label: String,
    pub protocol: RemoteProtocol,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub auth_method: AuthMethod,
    pub credential_stored_in_keystore: bool,
    pub connected: bool,
    pub root_node_id: String,
    pub last_connected_at: Option<i64>,
}

/// Incoming transfer (Ferry nearby receive).
#[derive(Clone, Debug, PartialEq)]
pub struct IncomingTransfer {
    pub id: String,
    pub sender_name: String,
    pub sender_device: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub status: TransferStatus,
    pub progress: u32,
    pub created_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransferStatus {
    Pending,
    Accepted,
    Declined,
    Done,
}

impl TransferStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            TransferStatus::Pending => "pending",
            TransferStatus::Accepted => "accepted",
            TransferStatus::Declined => "declined",
            TransferStatus::Done => "done",
        }
    }
}

/// Job entry for operations queue.
#[derive(Clone, Debug, PartialEq)]
pub struct JobEntry {
    pub id: String,
    pub kind: JobKind,
    pub label: String,
    pub detail: String,
    pub status: JobStatus,
    pub progress: u32,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub item_count: u32,
    pub created_at: i64,
    pub error_message: Option<String>,
}

/// Journal entry for undo/redo.
#[derive(Clone, Debug, PartialEq)]
pub struct JournalEntry {
    pub id: String,
    pub label: String,
    pub timestamp: i64,
    pub kind: JournalKind,
    pub undo_patch: JournalPatch,
    pub redo_patch: JournalPatch,
}

#[derive(Clone, Debug, PartialEq)]
pub struct JournalPatch {
    pub added_ids: Vec<String>,
    pub removed_nodes: Vec<FsNode>,
    pub updated_before: Vec<FsNode>,
    pub added_nodes: Vec<FsNode>,
    pub removed_ids: Vec<String>,
    pub updated_after: Vec<FsNode>,
}

impl JournalPatch {
    pub fn new_undo(
        added_ids: Vec<String>,
        removed_nodes: Vec<FsNode>,
        updated_before: Vec<FsNode>,
    ) -> Self {
        Self {
            added_ids,
            removed_nodes,
            updated_before,
            added_nodes: Vec::new(),
            removed_ids: Vec::new(),
            updated_after: Vec::new(),
        }
    }
    pub fn new_redo(
        added_nodes: Vec<FsNode>,
        removed_ids: Vec<String>,
        updated_after: Vec<FsNode>,
    ) -> Self {
        Self {
            added_ids: Vec::new(),
            removed_nodes: Vec::new(),
            updated_before: Vec::new(),
            added_nodes,
            removed_ids,
            updated_after,
        }
    }
}

/// Pending conflict for copy/move operations.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingConflict {
    pub source_node_id: String,
    pub source_name: String,
    pub source_size: u64,
    pub source_modified_at: i64,
    pub existing_node_id: String,
    pub existing_name: String,
    pub existing_size: u64,
    pub existing_modified_at: i64,
    pub target_parent_id: String,
    pub mode: TransferMode,
    pub remaining_count: usize,
}

/// Bulk rename options.
#[derive(Clone, Debug, PartialEq)]
pub struct BulkRenameOptions {
    pub find: String,
    pub replace: String,
    pub use_regex: bool,
    pub case_sensitive: bool,
    pub prefix: String,
    pub suffix: String,
    pub case_transform: CaseTransform,
    pub enable_numbering: bool,
    pub number_start: u32,
    pub number_step: u32,
    pub number_pad: u32,
    pub number_position: NumberPosition,
    pub number_separator: String,
    pub preserve_extension: bool,
}

impl Default for BulkRenameOptions {
    fn default() -> Self {
        Self {
            find: String::new(),
            replace: String::new(),
            use_regex: false,
            case_sensitive: false,
            prefix: String::new(),
            suffix: String::new(),
            case_transform: CaseTransform::None,
            enable_numbering: false,
            number_start: 1,
            number_step: 1,
            number_pad: 2,
            number_position: NumberPosition::Suffix,
            number_separator: "_".to_string(),
            preserve_extension: true,
        }
    }
}

/// Single row in bulk rename preview.
#[derive(Clone, Debug, PartialEq)]
pub struct BulkRenameRow {
    pub id: String,
    pub old_name: String,
    pub new_name: String,
    pub changed: bool,
    pub error: Option<String>,
}

/// Bulk rename preview result.
#[derive(Clone, Debug, PartialEq)]
pub struct BulkRenamePreview {
    pub rows: Vec<BulkRenameRow>,
    pub regex_error: Option<String>,
    pub has_errors: bool,
    pub change_count: usize,
}

/// Size threshold option for big files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SizeThreshold {
    pub id: &'static str,
    pub label: &'static str,
    pub min_bytes: u64,
}

/// Big files summary.
#[derive(Clone, Debug, PartialEq)]
pub struct BigFilesSummary {
    pub count: usize,
    pub total_bytes: u64,
    pub largest: Option<FsNode>,
}

/// Storage bucket.
#[derive(Clone, Debug, PartialEq)]
pub struct StorageBucket {
    pub key: StorageBucketKey,
    pub label: String,
    pub bytes: u64,
    pub count: usize,
    pub percent: f32,
    pub color: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StorageBucketKey {
    Archive,
    Video,
    Audio,
    Image,
    Document,
    Code,
    Other,
    Trash,
}

impl StorageBucketKey {
    pub fn as_str(&self) -> &'static str {
        match self {
            StorageBucketKey::Archive => "archive",
            StorageBucketKey::Video => "video",
            StorageBucketKey::Audio => "audio",
            StorageBucketKey::Image => "image",
            StorageBucketKey::Document => "document",
            StorageBucketKey::Code => "code",
            StorageBucketKey::Other => "other",
            StorageBucketKey::Trash => "trash",
        }
    }

    pub fn meta(&self) -> (&'static str, &'static str) {
        match self {
            StorageBucketKey::Archive => ("Archives", "#FF9800"),
            StorageBucketKey::Video => ("Video", "#9C27B0"),
            StorageBucketKey::Audio => ("Audio", "#00C853"),
            StorageBucketKey::Image => ("Images", "#FB8C00"),
            StorageBucketKey::Document => ("Documents", "#5E6E82"),
            StorageBucketKey::Code => ("Code", "#7E57C2"),
            StorageBucketKey::Other => ("Other", "#8E8A94"),
            StorageBucketKey::Trash => ("Trash", "#D32F2F"),
        }
    }
}

/// Storage breakdown summary.
#[derive(Clone, Debug, PartialEq)]
pub struct StorageBreakdown {
    pub total_bytes: u64,
    pub total_files: usize,
    pub local_bytes: u64,
    pub trash_bytes: u64,
    pub buckets: Vec<StorageBucket>,
}

/// File chip metadata for UI.
#[derive(Clone, Debug, PartialEq)]
pub struct ChipMeta {
    pub label: String,
    pub type_label: String,
    pub bg_token: &'static str,
    pub fg_token: &'static str,
}

/// Search hit result.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchHit {
    pub node_id: String,
    pub parent_path: String,
}

/// Archive listing entry for virtual archive browsing.
#[derive(Clone, Debug, PartialEq)]
pub struct ArchiveListingEntry {
    pub name: String,
    pub full_path: String,
    pub is_dir: bool,
    pub size: u64,
    pub compressed_size: u64,
    pub modified_at: i64,
    pub content: Option<String>,
    pub image_url: Option<String>,
}

/// Hex dump row.
#[derive(Clone, Debug, PartialEq)]
pub struct HexRow {
    pub offset: String,
    pub hex_bytes: String,
    pub ascii: String,
}

/// Code token for syntax highlighting.
#[derive(Clone, Debug, PartialEq)]
pub struct CodeToken {
    pub kind: TokenKind,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TokenKind {
    Plain,
    Keyword,
    String,
    Comment,
    Number,
    Type,
}

/// Windowed text result for preview.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowedText {
    pub lines: Vec<String>,
    pub total_lines: usize,
    pub truncated: bool,
}
