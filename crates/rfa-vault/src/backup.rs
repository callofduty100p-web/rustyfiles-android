//! Backup, sync planning, and restore engine (initial P13 implementation).
//!
//! # What is real
//!
//! - Full recursive scan with include/exclude glob patterns (`crate::glob`).
//! - Per-run manifest of plaintext sizes, SHA-256 hashes and per-side modification times,
//!   stored at `<destination>/.rfa-backup/manifest.json`.
//! - Incremental scans reuse the manifest hash only when size and side-specific mtime match;
//!   `BackupKind::Full` always re-hashes.
//! - One-way, two-way and mirror plans with change, deletion and conflict detection.
//!   Planning has no side effects and can be shown as a preview.
//! - Applying copies writes and fsyncs a temp file in the destination directory, verifies the
//!   stored (decoded) bytes against the planned size/SHA-256, and only then commits atomically.
//! - Mirror/two-way deletions are **never** unlinked directly: every delete is routed through
//!   the injected [`TrashSink`] callback. If no sink is injected, applying a plan with
//!   deletions fails before touching anything.
//! - Restore decodes each backup file into a temp file, verifies plaintext size and SHA-256
//!   against the manifest byte for byte, and only then commits; existing destinations are not
//!   overwritten unless [`RestoreOptions::overwrite`] is explicitly true.
//! - Optional single [`Transform`] hook for compression/encryption of stored backup payloads.
//!   Manifests record the transform id and refuse mismatched transforms.
//! - Scheduling is a plain data hook ([`crate::settings::JobScheduler`]); no Android calls.

use crate::atomic::{commit_new_file, create_temp_file, replace_file_atomic, write_atomic};
use crate::crypto::{SecretKey32, hex_decode, hex_encode};
use crate::error::VaultError;
use crate::glob::PatternSet;
use crate::settings::{BackupKind, BackupProfile, SyncMode};
use ring::hmac;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, BufReader, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

/// Current manifest format version.
pub const MANIFEST_FORMAT_VERSION: u32 = 1;
/// Directory (inside the backup destination root) holding engine state.
pub const BACKUP_STATE_DIR: &str = ".rfa-backup";
/// Manifest file name inside [`BACKUP_STATE_DIR`].
pub const MANIFEST_FILE_NAME: &str = "manifest.json";
/// Detached HMAC-SHA256 tag file name for authenticated manifests.
pub const MANIFEST_MAC_FILE_NAME: &str = "manifest.json.mac";
/// Refuse to load manifests larger than this (corruption / memory guard).
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024 * 1024;

/// Typed errors from backup/sync planning, apply and restore.
#[derive(Debug, Error)]
pub enum BackupError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("vault error: {0}")]
    Vault(#[from] VaultError),
    #[error("invalid backup profile: {0}")]
    InvalidProfile(String),
    #[error("invalid backup settings: {0}")]
    InvalidSettings(String),
    #[error("manifest error: {0}")]
    Manifest(String),
    #[error("transform '{0}' failed")]
    Transform(String),
    #[error("transform mismatch: manifest expects {expected:?}, engine has {actual:?}")]
    TransformMismatch {
        expected: Option<String>,
        actual: Option<String>,
    },
    #[error("unresolved conflict for '{path}': {kind:?}; choose a conflict policy before applying")]
    UnresolvedConflict { path: String, kind: ConflictKind },
    #[error("no trash sink is configured; refusing to delete files permanently")]
    NoTrashSink,
    #[error("moving '{path}' to trash failed: {message}")]
    TrashFailed { path: PathBuf, message: String },
    #[error("destination already exists: {0}")]
    DestinationExists(PathBuf),
    #[error("checksum mismatch for '{path}': expected {expected}, got {actual}")]
    ChecksumMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    #[error("size mismatch for '{path}': expected {expected} bytes, got {actual}")]
    SizeMismatch {
        path: String,
        expected: u64,
        actual: u64,
    },
    #[error("manifest authentication failed: {0}")]
    ManifestAuthentication(String),
    #[error("restore was cancelled")]
    RestoreCancelled,
    #[error("manifest entry is missing or its backup file is gone: {0}")]
    ManifestEntryMissing(String),
    #[error("unsafe relative path: {0}")]
    UnsafePath(String),
    #[error("invalid plan: {0}")]
    InvalidPlan(String),
    #[error("scheduler error: {0}")]
    Scheduler(String),
    #[error("source changed while reading '{path}'")]
    SourceChanged { path: String },
    #[error("source root does not exist: {0}")]
    SourceMissing(PathBuf),
    #[error("not a directory: {0}")]
    NotADirectory(PathBuf),
}

/// A conflict between source and destination state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictKind {
    /// Both sides differ from the last synced manifest state and from each other.
    BothChanged,
    /// Destination differs from the last backup while source is unchanged (one-way backup),
    /// or destination has an unknown pre-existing file.
    DestinationDiverged,
    /// Two-way: destination was deleted while the source was modified since the manifest.
    DestinationDeleted,
    /// Two-way: source was deleted while the destination was modified since the manifest.
    SourceDeleted,
}

/// How a [`PlanAction::Conflict`] was resolved. Unresolved conflicts block `apply`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictResolution {
    Unresolved,
    Skip,
}

/// Policy used while planning to resolve conflicts. Default is `Manual` (never overwrite
/// silently; applying fails until the user picks a policy).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    #[default]
    Manual,
    Skip,
    PreferSource,
    PreferDestination,
}

/// Which root a path or action refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Source,
    Destination,
    Both,
}

/// Why a destination/source file is being sent to trash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrashReason {
    /// Two-way: file existed in the manifest and was deleted on the source side.
    RemovedFromSource,
    /// Two-way: file existed in the manifest and was deleted on the destination side.
    RemovedFromDestination,
    /// Mirror: destination has a file that is not present in the source.
    ExtraInDestination,
}

/// One previewable action in a [`SyncPlan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanAction {
    /// Copy `source_path` to `destination_path` after verifying the written bytes.
    Copy {
        path: String,
        from: Side,
        to: Side,
        source_path: PathBuf,
        destination_path: PathBuf,
        size: u64,
        sha256: String,
        overwrite: bool,
    },
    /// Move a file on one side to trash through the injected [`TrashSink`].
    Trash {
        path: String,
        side: Side,
        target_path: PathBuf,
        reason: TrashReason,
    },
    /// Conflict that could not be resolved automatically.
    Conflict {
        path: String,
        kind: ConflictKind,
        resolution: ConflictResolution,
    },
    /// Drop the manifest entry without touching files (for example one-way source deletion,
    /// or both sides deleted in two-way/mirror).
    Forget { path: String },
    /// Both sides already have identical content.
    Unchanged { path: String },
    /// Deliberately no action; `reason` explains why.
    Skip { path: String, reason: String },
}

/// Per-path manifest entry describing the last known synced/backed-up state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestEntry {
    /// Plaintext size in bytes.
    pub size: u64,
    /// Lower-case hex SHA-256 of the plaintext.
    pub sha256: String,
    /// Source-file modification time in nanoseconds since the Unix epoch (0 = unknown).
    pub source_mtime_ns: u64,
    /// Destination-file modification time in nanoseconds since the Unix epoch (0 = unknown).
    pub dest_mtime_ns: u64,
    /// Raw size in bytes of the file stored in the destination root (includes transform
    /// framing/overhead when a transform is configured; equals `size` without one).
    #[serde(default)]
    pub dest_stored_size: u64,
}

/// Hashes and metadata recorded for one backup/sync run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub profile_id: String,
    /// Transform id used for stored destination files (`None` = plaintext copies).
    pub transform: Option<String>,
    pub updated_unix_secs: u64,
    pub entries: BTreeMap<String, ManifestEntry>,
}

impl Manifest {
    fn empty(profile_id: &str, transform: Option<String>) -> Self {
        Self {
            format: MANIFEST_FORMAT_VERSION,
            profile_id: profile_id.to_string(),
            transform,
            updated_unix_secs: 0,
            entries: BTreeMap::new(),
        }
    }
}

/// Counts for showing a plan preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PlanSummary {
    pub copy: usize,
    pub overwrite: usize,
    pub trash: usize,
    pub conflicts: usize,
    pub unresolved_conflicts: usize,
    pub unchanged: usize,
    pub forget: usize,
    pub skip: usize,
    pub bytes_to_copy: u64,
}

/// A dry-run plan. Applying it is the only step that touches files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncPlan {
    pub profile_id: String,
    pub mode: SyncMode,
    pub actions: Vec<PlanAction>,
    /// Manifest that will be written if every action succeeds.
    pub manifest: Manifest,
}

impl SyncPlan {
    /// True when at least one conflict is unresolved (applying will fail).
    pub fn has_unresolved_conflicts(&self) -> bool {
        self.actions.iter().any(|action| {
            matches!(
                action,
                PlanAction::Conflict {
                    resolution: ConflictResolution::Unresolved,
                    ..
                }
            )
        })
    }

    /// Counts actions for preview UI.
    pub fn summary(&self) -> PlanSummary {
        let mut summary = PlanSummary::default();
        for action in &self.actions {
            match action {
                PlanAction::Copy {
                    size, overwrite, ..
                } => {
                    summary.copy += 1;
                    if *overwrite {
                        summary.overwrite += 1;
                    }
                    summary.bytes_to_copy = summary.bytes_to_copy.saturating_add(*size);
                }
                PlanAction::Trash { .. } => summary.trash += 1,
                PlanAction::Conflict { resolution, .. } => {
                    summary.conflicts += 1;
                    if *resolution == ConflictResolution::Unresolved {
                        summary.unresolved_conflicts += 1;
                    }
                }
                PlanAction::Forget { .. } => summary.forget += 1,
                PlanAction::Unchanged { .. } => summary.unchanged += 1,
                PlanAction::Skip { .. } => summary.skip += 1,
            }
        }
        summary
    }
}

/// One copied/updated file in a [`RunReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopiedFile {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

/// Outcome of applying a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunReport {
    pub profile_id: String,
    pub mode: SyncMode,
    pub copied: Vec<CopiedFile>,
    pub trashed: Vec<String>,
    pub conflicts_skipped: Vec<String>,
    pub unchanged: usize,
    pub forgotten: usize,
    pub skipped: usize,
    pub manifest_path: PathBuf,
}

/// Restore options. `overwrite` defaults to false: existing files are never replaced silently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RestoreOptions {
    pub overwrite: bool,
}

/// Progress/cancellation hook for [`BackupEngine::restore_with_control`] and
/// [`BackupEngine::restore_paths_with_control`].
///
/// A restore is all-or-nothing within one call: if an entry fails verification,
/// an I/O error occurs, `on_progress` returns `false`, or `is_cancelled` returns
/// `true` while decoding, every file committed by that call is rolled back and
/// overwritten destinations are restored to their previous contents.
pub trait RestoreControl {
    /// Called once before each selected entry is restored.
    ///
    /// `entries_done` is the number of entries already committed by this call,
    /// `entries_total` is the number of selected entries, and `path` is the manifest
    /// relative path about to be restored. Return `false` to cancel before this
    /// entry; already-committed entries are rolled back.
    fn on_progress(&self, entries_done: usize, entries_total: usize, path: &str) -> bool;

    /// Polled between reads while decoding a file. Return `true` to cancel the
    /// restore; the partial temp file and committed entries are discarded/rolled back.
    fn is_cancelled(&self) -> bool {
        false
    }
}

/// A [`RestoreControl`] that reports no progress and never cancels.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopRestoreControl;

impl RestoreControl for NoopRestoreControl {
    fn on_progress(&self, _entries_done: usize, _entries_total: usize, _path: &str) -> bool {
        true
    }
}

/// One restored file in a [`RestoreReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoredFile {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

/// Outcome of a restore run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreReport {
    pub restored: Vec<RestoredFile>,
    pub total_bytes: u64,
}

/// Optional payload transform applied to files stored in the backup destination.
///
/// Use this hook for compression or encryption. Implementations must:
/// - stream data (do not load whole files into memory);
/// - consume all input bytes and return an error on truncated/invalid input;
/// - make `decode(encode(x)) == x` and fail loudly (never return partial data) on tampering.
///
/// The manifest records `id()`. Restoring or incrementally syncing with a different transform
/// id fails with [`BackupError::TransformMismatch`].
pub trait Transform: Send + Sync {
    fn id(&self) -> &str;
    fn encode(&self, input: &mut dyn Read, output: &mut dyn Write) -> Result<(), BackupError>;
    fn decode(&self, input: &mut dyn Read, output: &mut dyn Write) -> Result<(), BackupError>;
}

/// Deletion callback. Mirror and two-way deletions are routed here; the engine never calls
/// `fs::remove_file` on user files.
pub trait TrashSink: Send + Sync {
    /// Moves `path` to the platform/user trash. Must not permanently delete it and must not
    /// overwrite another trashed item. Returns an error message on failure.
    fn move_to_trash(&self, path: &Path) -> Result<(), String>;
}

/// Manifest path inside a backup destination root.
pub fn manifest_path(destination_root: &Path) -> PathBuf {
    destination_root
        .join(BACKUP_STATE_DIR)
        .join(MANIFEST_FILE_NAME)
}

/// Detached manifest HMAC tag path inside a backup destination root.
pub fn manifest_mac_path(destination_root: &Path) -> PathBuf {
    destination_root
        .join(BACKUP_STATE_DIR)
        .join(MANIFEST_MAC_FILE_NAME)
}

fn read_manifest_bytes(destination_root: &Path) -> Result<Option<Vec<u8>>, BackupError> {
    let path = manifest_path(destination_root);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(BackupError::Io(err)),
    };
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(BackupError::Manifest(format!(
            "manifest at {} is larger than {MAX_MANIFEST_BYTES} bytes",
            path.display()
        )));
    }
    Ok(Some(bytes))
}

fn parse_manifest(bytes: &[u8]) -> Result<Manifest, BackupError> {
    let manifest: Manifest = serde_json::from_slice(bytes)
        .map_err(|err| BackupError::Manifest(format!("cannot parse manifest: {err}")))?;
    if manifest.format != MANIFEST_FORMAT_VERSION {
        return Err(BackupError::Manifest(format!(
            "unsupported manifest format version {}",
            manifest.format
        )));
    }
    for (rel, entry) in &manifest.entries {
        validate_rel_path(rel)?;
        let valid_sha = hex_decode(&entry.sha256)
            .map(|bytes| bytes.len() == 32)
            .unwrap_or(false);
        if !valid_sha {
            return Err(BackupError::Manifest(format!(
                "manifest entry '{rel}' has an invalid sha256"
            )));
        }
    }
    Ok(manifest)
}

/// Loads the manifest from a backup destination root, or `None` if no manifest exists yet.
///
/// This legacy entry point does not verify an HMAC tag. Engines configured with
/// [`BackupEngine::with_manifest_key`] use [`load_manifest_authenticated`] instead.
pub fn load_manifest(destination_root: &Path) -> Result<Option<Manifest>, BackupError> {
    let Some(bytes) = read_manifest_bytes(destination_root)? else {
        return Ok(None);
    };
    parse_manifest(&bytes).map(Some)
}

fn manifest_mac_tag(key: &SecretKey32, bytes: &[u8]) -> [u8; 32] {
    let signing_key = hmac::Key::new(hmac::HMAC_SHA256, key.expose());
    let tag = hmac::sign(&signing_key, bytes);
    let mut out = [0u8; 32];
    out.copy_from_slice(tag.as_ref());
    out
}

/// Loads the manifest and verifies its detached HMAC-SHA256 tag with `key`.
///
/// Returns `Ok(None)` only when the manifest itself does not exist. A missing,
/// malformed or mismatching tag is an error (fail-closed: an attacker cannot
/// bypass authentication by deleting `manifest.json.mac`).
pub fn load_manifest_authenticated(
    destination_root: &Path,
    key: &SecretKey32,
) -> Result<Option<Manifest>, BackupError> {
    let path = manifest_path(destination_root);
    let Some(bytes) = read_manifest_bytes(destination_root)? else {
        return Ok(None);
    };
    let mac_path = manifest_mac_path(destination_root);
    let mac_bytes = match fs::read(&mac_path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            return Err(BackupError::ManifestAuthentication(format!(
                "manifest at {} has no authentication tag ({})",
                path.display(),
                mac_path.display()
            )));
        }
        Err(err) => return Err(BackupError::Io(err)),
    };
    if mac_bytes.len() > 4096 {
        return Err(BackupError::ManifestAuthentication(format!(
            "manifest authentication tag at {} is too large",
            mac_path.display()
        )));
    }
    let mac_text = std::str::from_utf8(&mac_bytes).map_err(|_| {
        BackupError::ManifestAuthentication(format!(
            "manifest authentication tag at {} is not valid UTF-8",
            mac_path.display()
        ))
    })?;
    let tag = hex_decode(mac_text.trim()).map_err(|_| {
        BackupError::ManifestAuthentication(format!(
            "manifest authentication tag at {} is not valid hexadecimal",
            mac_path.display()
        ))
    })?;
    if tag.len() != 32 {
        return Err(BackupError::ManifestAuthentication(format!(
            "manifest authentication tag at {} has the wrong length",
            mac_path.display()
        )));
    }
    let signing_key = hmac::Key::new(hmac::HMAC_SHA256, key.expose());
    hmac::verify(&signing_key, &bytes, &tag).map_err(|_| {
        BackupError::ManifestAuthentication(format!(
            "manifest at {} failed HMAC verification",
            path.display()
        ))
    })?;
    parse_manifest(&bytes).map(Some)
}

fn store_manifest(
    destination_root: &Path,
    manifest: &Manifest,
    key: Option<&SecretKey32>,
) -> Result<(), BackupError> {
    let state_dir = destination_root.join(BACKUP_STATE_DIR);
    fs::create_dir_all(&state_dir)?;
    let bytes = serde_json::to_vec_pretty(manifest)?;
    write_atomic(&manifest_path(destination_root), &bytes)?;
    let mac_path = manifest_mac_path(destination_root);
    if let Some(key) = key {
        let tag = manifest_mac_tag(key, &bytes);
        let body = format!("{}\n", hex_encode(&tag));
        write_atomic(&mac_path, body.as_bytes())?;
    } else {
        // Never leave a stale tag that would claim an unauthenticated manifest is signed.
        match fs::remove_file(&mac_path) {
            Ok(()) => {}
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(BackupError::Io(err)),
        }
    }
    Ok(())
}

/// Validates a manifest/profile relative path and converts it to a native relative path.
///
/// Rejects empty paths, absolute paths, empty components, `.`/`..`, NUL bytes and the
/// reserved backup state directory, so a hostile manifest cannot escape the restore root.
pub fn validate_rel_path(rel: &str) -> Result<PathBuf, BackupError> {
    if rel.is_empty() {
        return Err(BackupError::UnsafePath("path is empty".into()));
    }
    if rel.contains('\0') {
        return Err(BackupError::UnsafePath(format!(
            "path contains a NUL byte: {rel:?}"
        )));
    }
    let mut out = PathBuf::new();
    for component in rel.split('/') {
        if component.is_empty() || component == "." || component == ".." {
            return Err(BackupError::UnsafePath(rel.to_string()));
        }
        if component == BACKUP_STATE_DIR {
            return Err(BackupError::UnsafePath(format!(
                "path uses reserved directory '{BACKUP_STATE_DIR}': {rel}"
            )));
        }
        out.push(component);
    }
    if out.as_os_str().is_empty() {
        return Err(BackupError::UnsafePath(rel.to_string()));
    }
    Ok(out)
}

/// Converts an already validated relative path to a native path without re-checking.
fn native_rel(rel: &str) -> PathBuf {
    let mut out = PathBuf::new();
    for component in rel.split('/') {
        out.push(component);
    }
    out
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn mtime_ns(metadata: &fs::Metadata) -> u64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0)
}

fn path_mtime_ns(path: &Path) -> u64 {
    fs::symlink_metadata(path)
        .map(|metadata| mtime_ns(&metadata))
        .unwrap_or(0)
}

fn side_mtime(entry: &ManifestEntry, side: Side) -> u64 {
    match side {
        Side::Destination => entry.dest_mtime_ns,
        _ => entry.source_mtime_ns,
    }
}

#[derive(Debug, Clone)]
struct ScannedFile {
    /// Plaintext size in bytes.
    size: u64,
    mtime_ns: u64,
    sha256: String,
    /// Raw on-disk size in bytes for files in the destination root (encoded size with a
    /// transform); for source files this equals `size`.
    stored_size: u64,
}

struct DigestWriter {
    context: ring::digest::Context,
    bytes: u64,
}

impl DigestWriter {
    fn new() -> Self {
        Self {
            context: ring::digest::Context::new(&ring::digest::SHA256),
            bytes: 0,
        }
    }

    fn finish(self) -> (u64, String) {
        let digest = self.context.finish();
        (self.bytes, hex_encode(digest.as_ref()))
    }
}

impl Write for DigestWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.context.update(buf);
        self.bytes += buf.len() as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Hashes the plaintext of `path`, applying `transform.decode` when a transform is configured
/// (destination files are stored encoded; source files are plaintext and pass `None`).
fn hash_plain_path(
    path: &Path,
    transform: Option<&Arc<dyn Transform>>,
) -> Result<(u64, String), BackupError> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut writer = DigestWriter::new();
    match transform {
        Some(transform) => {
            transform.decode(&mut reader, &mut writer)?;
        }
        None => {
            io::copy(&mut reader, &mut writer)?;
        }
    }
    Ok(writer.finish())
}

struct ScanParams<'a> {
    root: &'a Path,
    side: Side,
    /// Base manifest for incremental hash reuse (already filtered for transform equality).
    manifest: Option<&'a Manifest>,
    patterns: &'a PatternSet,
    /// Transform used to decode destination files while hashing. Source scans pass `None`.
    transform: Option<&'a Arc<dyn Transform>>,
    force_full: bool,
    /// Skip the top-level `.rfa-backup` state directory (destination scans).
    skip_state_dir: bool,
}

fn scan_tree(params: ScanParams<'_>) -> Result<BTreeMap<String, ScannedFile>, BackupError> {
    let mut files = BTreeMap::new();
    if !params.root.exists() {
        return Ok(files);
    }
    let mut stack: Vec<(PathBuf, String)> = vec![(params.root.to_path_buf(), String::new())];
    while let Some((dir_path, rel_dir)) = stack.pop() {
        let mut entries: Vec<fs::DirEntry> =
            fs::read_dir(&dir_path)?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let file_name_os = entry.file_name();
            // Non-UTF-8 names are skipped (documented limitation; see docs/initial-code/rfa-vault.md).
            let Some(file_name) = file_name_os.to_str() else {
                continue;
            };
            if params.skip_state_dir && rel_dir.is_empty() && file_name == BACKUP_STATE_DIR {
                continue;
            }
            let rel = if rel_dir.is_empty() {
                file_name.to_string()
            } else {
                format!("{rel_dir}/{file_name}")
            };
            let path = entry.path();
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(err) if err.kind() == ErrorKind::NotFound => continue,
                Err(err) => return Err(BackupError::Io(err)),
            };
            let file_type = metadata.file_type();
            if file_type.is_symlink() {
                // Never follow symlinks: avoids loops and escaping the profile root.
                continue;
            }
            if file_type.is_dir() {
                if !params.patterns.should_descend(&rel) {
                    continue;
                }
                stack.push((path, rel));
            } else if file_type.is_file() {
                if !params.patterns.accepts_file(&rel) {
                    continue;
                }
                let raw_size = metadata.len();
                let mtime = mtime_ns(&metadata);
                let side_transform = if params.side == Side::Destination {
                    params.transform
                } else {
                    None
                };
                let reused: Option<(u64, String)> = if params.force_full {
                    None
                } else {
                    params.manifest.and_then(|manifest| {
                        manifest.entries.get(&rel).and_then(|entry| {
                            if mtime == 0 || side_mtime(entry, params.side) != mtime {
                                return None;
                            }
                            if params.side == Side::Destination {
                                // Reject when the stored (possibly encoded) file changed size;
                                // 0 means the stored size is unknown, so re-hash.
                                if entry.dest_stored_size == 0 || entry.dest_stored_size != raw_size
                                {
                                    return None;
                                }
                            } else if entry.size != raw_size {
                                return None;
                            }
                            Some((entry.size, entry.sha256.clone()))
                        })
                    })
                };
                let (size, sha256) = match reused {
                    Some(reused) => reused,
                    None => {
                        let hashed = hash_plain_path(&path, side_transform)?;
                        if params.side == Side::Source && hashed.0 != raw_size {
                            // The file changed between metadata read and hashing.
                            return Err(BackupError::SourceChanged { path: rel });
                        }
                        hashed
                    }
                };
                files.insert(
                    rel,
                    ScannedFile {
                        size,
                        mtime_ns: mtime,
                        sha256,
                        stored_size: raw_size,
                    },
                );
            } else {
                // Sockets, FIFOs and device nodes are not backed up.
                continue;
            }
        }
    }
    Ok(files)
}

fn entry_unchanged(source: &ScannedFile, dest: &ScannedFile) -> ManifestEntry {
    ManifestEntry {
        size: source.size,
        sha256: source.sha256.clone(),
        source_mtime_ns: source.mtime_ns,
        dest_mtime_ns: dest.mtime_ns,
        dest_stored_size: dest.stored_size,
    }
}

fn entry_after_copy(file: &ScannedFile, from: Side) -> ManifestEntry {
    match from {
        Side::Destination => ManifestEntry {
            size: file.size,
            sha256: file.sha256.clone(),
            source_mtime_ns: 0,
            dest_mtime_ns: file.mtime_ns,
            dest_stored_size: file.stored_size,
        },
        _ => ManifestEntry {
            size: file.size,
            sha256: file.sha256.clone(),
            source_mtime_ns: file.mtime_ns,
            dest_mtime_ns: 0,
            // Filled from disk after the copy is written.
            dest_stored_size: 0,
        },
    }
}

struct PlanContext<'a> {
    source_root: &'a Path,
    dest_root: &'a Path,
    policy: ConflictPolicy,
}

impl PlanContext<'_> {
    fn copy(
        &self,
        actions: &mut Vec<PlanAction>,
        next: &mut BTreeMap<String, ManifestEntry>,
        path: &str,
        from: Side,
        file: &ScannedFile,
        overwrite: bool,
    ) {
        let native = native_rel(path);
        let (source_path, destination_path, to) = if from == Side::Destination {
            (
                self.dest_root.join(&native),
                self.source_root.join(&native),
                Side::Source,
            )
        } else {
            (
                self.source_root.join(&native),
                self.dest_root.join(&native),
                Side::Destination,
            )
        };
        next.insert(path.to_string(), entry_after_copy(file, from));
        actions.push(PlanAction::Copy {
            path: path.to_string(),
            from,
            to,
            source_path,
            destination_path,
            size: file.size,
            sha256: file.sha256.clone(),
            overwrite,
        });
    }

    fn trash(&self, actions: &mut Vec<PlanAction>, path: &str, side: Side, reason: TrashReason) {
        let native = native_rel(path);
        let target_path = if side == Side::Destination {
            self.dest_root.join(native)
        } else {
            self.source_root.join(native)
        };
        actions.push(PlanAction::Trash {
            path: path.to_string(),
            side,
            target_path,
            reason,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn conflict(
        &self,
        actions: &mut Vec<PlanAction>,
        next: &mut BTreeMap<String, ManifestEntry>,
        path: &str,
        old_entry: Option<&ManifestEntry>,
        kind: ConflictKind,
        source_file: &ScannedFile,
        dest_file: &ScannedFile,
    ) {
        match self.policy {
            ConflictPolicy::Manual => {
                actions.push(PlanAction::Conflict {
                    path: path.to_string(),
                    kind,
                    resolution: ConflictResolution::Unresolved,
                });
                if let Some(entry) = old_entry {
                    next.insert(path.to_string(), entry.clone());
                }
            }
            ConflictPolicy::Skip => {
                actions.push(PlanAction::Conflict {
                    path: path.to_string(),
                    kind,
                    resolution: ConflictResolution::Skip,
                });
                if let Some(entry) = old_entry {
                    next.insert(path.to_string(), entry.clone());
                }
            }
            ConflictPolicy::PreferSource => {
                self.copy(actions, next, path, Side::Source, source_file, true);
            }
            ConflictPolicy::PreferDestination => {
                self.copy(actions, next, path, Side::Destination, dest_file, true);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn deletion_conflict(
        &self,
        actions: &mut Vec<PlanAction>,
        next: &mut BTreeMap<String, ManifestEntry>,
        path: &str,
        old_entry: Option<&ManifestEntry>,
        kind: ConflictKind,
        present: &ScannedFile,
        present_side: Side,
    ) {
        match self.policy {
            ConflictPolicy::Manual => {
                actions.push(PlanAction::Conflict {
                    path: path.to_string(),
                    kind,
                    resolution: ConflictResolution::Unresolved,
                });
                if let Some(entry) = old_entry {
                    next.insert(path.to_string(), entry.clone());
                }
            }
            ConflictPolicy::Skip => {
                actions.push(PlanAction::Conflict {
                    path: path.to_string(),
                    kind,
                    resolution: ConflictResolution::Skip,
                });
                if let Some(entry) = old_entry {
                    next.insert(path.to_string(), entry.clone());
                }
            }
            ConflictPolicy::PreferSource => {
                if present_side == Side::Source {
                    // Source still has the modified file, destination deleted it: restore copy.
                    self.copy(actions, next, path, Side::Source, present, false);
                } else {
                    // Source is the deleted side; source preference means deletion wins.
                    self.trash(
                        actions,
                        path,
                        Side::Destination,
                        TrashReason::RemovedFromSource,
                    );
                }
            }
            ConflictPolicy::PreferDestination => {
                if present_side == Side::Destination {
                    // Destination still has the modified file, source deleted it: restore copy.
                    self.copy(actions, next, path, Side::Destination, present, false);
                } else {
                    // Destination is the deleted side; destination preference means deletion wins.
                    self.trash(
                        actions,
                        path,
                        Side::Source,
                        TrashReason::RemovedFromDestination,
                    );
                }
            }
        }
    }
}

fn plan_one_way(
    ctx: &PlanContext<'_>,
    actions: &mut Vec<PlanAction>,
    next: &mut BTreeMap<String, ManifestEntry>,
    path: &str,
    source: Option<&ScannedFile>,
    dest: Option<&ScannedFile>,
    old: Option<&ManifestEntry>,
) {
    match (source, dest) {
        (Some(source_file), Some(dest_file)) => {
            if source_file.sha256 == dest_file.sha256 {
                next.insert(path.to_string(), entry_unchanged(source_file, dest_file));
                actions.push(PlanAction::Unchanged {
                    path: path.to_string(),
                });
                return;
            }
            let dest_matches_base = old
                .map(|entry| entry.sha256 == dest_file.sha256)
                .unwrap_or(false);
            let source_matches_base = old
                .map(|entry| entry.sha256 == source_file.sha256)
                .unwrap_or(false);
            if dest_matches_base {
                // Destination is unchanged since the last backup; updating it is safe.
                ctx.copy(actions, next, path, Side::Source, source_file, true);
            } else if source_matches_base {
                // Source unchanged, destination modified since the backup.
                ctx.conflict(
                    actions,
                    next,
                    path,
                    old,
                    ConflictKind::DestinationDiverged,
                    source_file,
                    dest_file,
                );
            } else if old.is_some() {
                ctx.conflict(
                    actions,
                    next,
                    path,
                    old,
                    ConflictKind::BothChanged,
                    source_file,
                    dest_file,
                );
            } else {
                // Destination has an unknown pre-existing file with different content.
                ctx.conflict(
                    actions,
                    next,
                    path,
                    old,
                    ConflictKind::DestinationDiverged,
                    source_file,
                    dest_file,
                );
            }
        }
        (Some(source_file), None) => {
            // New destination copy, or the destination copy is missing again.
            ctx.copy(actions, next, path, Side::Source, source_file, false);
        }
        (None, Some(_)) => {
            if old.is_some() {
                // Source deleted since the last backup. One-way backup keeps the destination
                // copy (never deletes) and forgets it in the manifest.
                actions.push(PlanAction::Forget {
                    path: path.to_string(),
                });
            } else {
                actions.push(PlanAction::Skip {
                    path: path.to_string(),
                    reason:
                        "not present in source; one-way backup leaves destination files untouched"
                            .into(),
                });
            }
        }
        (None, None) => {
            if old.is_some() {
                actions.push(PlanAction::Forget {
                    path: path.to_string(),
                });
            }
        }
    }
}

fn plan_mirror(
    ctx: &PlanContext<'_>,
    actions: &mut Vec<PlanAction>,
    next: &mut BTreeMap<String, ManifestEntry>,
    path: &str,
    source: Option<&ScannedFile>,
    dest: Option<&ScannedFile>,
    old: Option<&ManifestEntry>,
) {
    match (source, dest) {
        (Some(source_file), Some(dest_file)) => {
            if source_file.sha256 == dest_file.sha256 {
                next.insert(path.to_string(), entry_unchanged(source_file, dest_file));
                actions.push(PlanAction::Unchanged {
                    path: path.to_string(),
                });
            } else {
                ctx.copy(actions, next, path, Side::Source, source_file, true);
            }
        }
        (Some(source_file), None) => {
            ctx.copy(actions, next, path, Side::Source, source_file, false);
        }
        (None, Some(_)) => {
            let reason = if old.is_some() {
                TrashReason::RemovedFromSource
            } else {
                TrashReason::ExtraInDestination
            };
            ctx.trash(actions, path, Side::Destination, reason);
        }
        (None, None) => {
            if old.is_some() {
                actions.push(PlanAction::Forget {
                    path: path.to_string(),
                });
            }
        }
    }
}

fn plan_two_way(
    ctx: &PlanContext<'_>,
    actions: &mut Vec<PlanAction>,
    next: &mut BTreeMap<String, ManifestEntry>,
    path: &str,
    source: Option<&ScannedFile>,
    dest: Option<&ScannedFile>,
    old: Option<&ManifestEntry>,
) {
    match (source, dest) {
        (Some(source_file), Some(dest_file)) => {
            if source_file.sha256 == dest_file.sha256 {
                next.insert(path.to_string(), entry_unchanged(source_file, dest_file));
                actions.push(PlanAction::Unchanged {
                    path: path.to_string(),
                });
                return;
            }
            let source_changed = !old
                .map(|entry| entry.sha256 == source_file.sha256)
                .unwrap_or(false);
            let dest_changed = !old
                .map(|entry| entry.sha256 == dest_file.sha256)
                .unwrap_or(false);
            if source_changed && !dest_changed {
                ctx.copy(actions, next, path, Side::Source, source_file, true);
            } else if dest_changed && !source_changed {
                ctx.copy(actions, next, path, Side::Destination, dest_file, true);
            } else {
                // Both sides changed relative to the base (or no base exists).
                ctx.conflict(
                    actions,
                    next,
                    path,
                    old,
                    ConflictKind::BothChanged,
                    source_file,
                    dest_file,
                );
            }
        }
        (Some(source_file), None) => match old {
            None => {
                // New file on the source side.
                ctx.copy(actions, next, path, Side::Source, source_file, false);
            }
            Some(entry) => {
                if entry.sha256 == source_file.sha256 {
                    // Source unchanged, destination deleted its copy: propagate deletion.
                    ctx.trash(
                        actions,
                        path,
                        Side::Source,
                        TrashReason::RemovedFromDestination,
                    );
                } else {
                    ctx.deletion_conflict(
                        actions,
                        next,
                        path,
                        old,
                        ConflictKind::DestinationDeleted,
                        source_file,
                        Side::Source,
                    );
                }
            }
        },
        (None, Some(dest_file)) => match old {
            None => {
                // New file on the destination side.
                ctx.copy(actions, next, path, Side::Destination, dest_file, false);
            }
            Some(entry) => {
                if entry.sha256 == dest_file.sha256 {
                    // Destination unchanged, source deleted its copy: propagate deletion.
                    ctx.trash(
                        actions,
                        path,
                        Side::Destination,
                        TrashReason::RemovedFromSource,
                    );
                } else {
                    ctx.deletion_conflict(
                        actions,
                        next,
                        path,
                        old,
                        ConflictKind::SourceDeleted,
                        dest_file,
                        Side::Destination,
                    );
                }
            }
        },
        (None, None) => {
            if old.is_some() {
                actions.push(PlanAction::Forget {
                    path: path.to_string(),
                });
            }
        }
    }
}

/// Backup/sync engine. Holds only injected hooks (trash callback, optional transform) and
/// the conflict policy; it performs no platform calls and starts no threads.
pub struct BackupEngine {
    trash: Option<Arc<dyn TrashSink>>,
    transform: Option<Arc<dyn Transform>>,
    conflict_policy: ConflictPolicy,
    manifest_key: Option<SecretKey32>,
}

impl Default for BackupEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl BackupEngine {
    /// Creates an engine with no trash sink, no transform and `ConflictPolicy::Manual`.
    pub fn new() -> Self {
        Self {
            trash: None,
            transform: None,
            conflict_policy: ConflictPolicy::Manual,
            manifest_key: None,
        }
    }

    /// Injects the trash callback required for mirror/two-way deletions.
    pub fn with_trash(mut self, trash: Arc<dyn TrashSink>) -> Self {
        self.trash = Some(trash);
        self
    }

    /// Injects an optional compression/encryption transform for destination payloads.
    pub fn with_transform(mut self, transform: Arc<dyn Transform>) -> Self {
        self.transform = Some(transform);
        self
    }

    /// Sets how conflicts are resolved while planning.
    pub fn with_conflict_policy(mut self, policy: ConflictPolicy) -> Self {
        self.conflict_policy = policy;
        self
    }

    /// Conflict policy configured on this engine.
    pub fn conflict_policy(&self) -> ConflictPolicy {
        self.conflict_policy
    }

    /// Enables HMAC-SHA256 authentication for the backup manifest.
    ///
    /// Manifests written by this engine include a detached `manifest.json.mac`
    /// tag; planning, applying and restoring with this engine reject a missing
    /// or mismatching tag. Without a key the manifest stays compatible with
    /// legacy unauthenticated manifests.
    pub fn with_manifest_key(mut self, key: SecretKey32) -> Self {
        self.manifest_key = Some(key);
        self
    }

    fn load_verified_manifest(
        &self,
        destination_root: &Path,
    ) -> Result<Option<Manifest>, BackupError> {
        match &self.manifest_key {
            Some(key) => load_manifest_authenticated(destination_root, key),
            None => load_manifest(destination_root),
        }
    }

    fn transform_id(&self) -> Option<String> {
        self.transform
            .as_ref()
            .map(|transform| transform.id().to_string())
    }

    /// Computes a dry-run sync plan. Does not create, modify, move or delete any file.
    pub fn plan(&self, profile: &BackupProfile) -> Result<SyncPlan, BackupError> {
        profile.validate()?;
        let source_root_canon = fs::canonicalize(&profile.source_root).map_err(|err| {
            if err.kind() == ErrorKind::NotFound {
                BackupError::SourceMissing(profile.source_root.clone())
            } else {
                BackupError::Io(err)
            }
        })?;
        if !source_root_canon.is_dir() {
            return Err(BackupError::NotADirectory(profile.source_root.clone()));
        }
        let dest_exists = profile.destination_root.exists();
        if dest_exists && !profile.destination_root.is_dir() {
            return Err(BackupError::NotADirectory(profile.destination_root.clone()));
        }
        if dest_exists {
            let dest_root_canon = fs::canonicalize(&profile.destination_root)?;
            if dest_root_canon == source_root_canon
                || dest_root_canon.starts_with(&source_root_canon)
                || source_root_canon.starts_with(&dest_root_canon)
            {
                return Err(BackupError::InvalidProfile(
                    "source and destination roots must not overlap".into(),
                ));
            }
        }

        let transform_id = self.transform_id();
        let existing_manifest = if dest_exists {
            self.load_verified_manifest(&profile.destination_root)?
        } else {
            None
        };
        if let Some(manifest) = &existing_manifest {
            if manifest.profile_id != profile.id {
                return Err(BackupError::Manifest(format!(
                    "destination manifest belongs to profile '{}', not '{}'",
                    manifest.profile_id, profile.id
                )));
            }
            if manifest.transform != transform_id {
                return Err(BackupError::TransformMismatch {
                    expected: manifest.transform.clone(),
                    actual: transform_id.clone(),
                });
            }
        }
        let base_manifest =
            existing_manifest.unwrap_or_else(|| Manifest::empty(&profile.id, transform_id.clone()));
        let patterns = PatternSet::new(&profile.include, &profile.exclude);
        let force_full = profile.kind == BackupKind::Full;
        let reuse = if force_full {
            None
        } else {
            Some(&base_manifest)
        };
        let source_files = scan_tree(ScanParams {
            root: &profile.source_root,
            side: Side::Source,
            manifest: reuse,
            patterns: &patterns,
            transform: None,
            force_full,
            skip_state_dir: false,
        })?;
        let dest_files = if dest_exists {
            scan_tree(ScanParams {
                root: &profile.destination_root,
                side: Side::Destination,
                manifest: reuse,
                patterns: &patterns,
                transform: self.transform.as_ref(),
                force_full,
                skip_state_dir: true,
            })?
        } else {
            BTreeMap::new()
        };

        let ctx = PlanContext {
            source_root: &profile.source_root,
            dest_root: &profile.destination_root,
            policy: self.conflict_policy,
        };
        let mut actions = Vec::new();
        let mut next_entries: BTreeMap<String, ManifestEntry> = BTreeMap::new();
        let mut excluded_manifest_paths: BTreeSet<String> = BTreeSet::new();
        // Preserve manifest entries that are currently excluded by patterns, and skip them in
        // planning so exclusion changes do not lose base information.
        for (rel, entry) in &base_manifest.entries {
            if !patterns.accepts_file(rel) {
                next_entries.insert(rel.clone(), entry.clone());
                excluded_manifest_paths.insert(rel.clone());
            }
        }
        let mut all_paths: BTreeSet<String> = BTreeSet::new();
        all_paths.extend(source_files.keys().cloned());
        all_paths.extend(dest_files.keys().cloned());
        all_paths.extend(base_manifest.entries.keys().cloned());
        for path in all_paths {
            if excluded_manifest_paths.contains(&path) {
                continue;
            }
            let source = source_files.get(&path);
            let dest = dest_files.get(&path);
            let old = base_manifest.entries.get(&path);
            match profile.mode {
                SyncMode::OneWay => plan_one_way(
                    &ctx,
                    &mut actions,
                    &mut next_entries,
                    &path,
                    source,
                    dest,
                    old,
                ),
                SyncMode::TwoWay => plan_two_way(
                    &ctx,
                    &mut actions,
                    &mut next_entries,
                    &path,
                    source,
                    dest,
                    old,
                ),
                SyncMode::Mirror => plan_mirror(
                    &ctx,
                    &mut actions,
                    &mut next_entries,
                    &path,
                    source,
                    dest,
                    old,
                ),
            }
        }
        let manifest = Manifest {
            format: MANIFEST_FORMAT_VERSION,
            profile_id: profile.id.clone(),
            transform: transform_id,
            updated_unix_secs: now_unix_secs(),
            entries: next_entries,
        };
        Ok(SyncPlan {
            profile_id: profile.id.clone(),
            mode: profile.mode,
            actions,
            manifest,
        })
    }

    /// Applies a plan produced by [`BackupEngine::plan`].
    ///
    /// Preflight checks run before any action: unresolved conflicts, missing trash sink for
    /// deletions, and action paths that do not match the profile roots all abort with no
    /// changes. Copies are verified before commit; deletions go only through the trash sink.
    pub fn apply(
        &self,
        profile: &BackupProfile,
        plan: &SyncPlan,
    ) -> Result<RunReport, BackupError> {
        profile.validate()?;
        if plan.profile_id != profile.id {
            return Err(BackupError::InvalidPlan(format!(
                "plan is for profile '{}', not '{}'",
                plan.profile_id, profile.id
            )));
        }
        if plan.mode != profile.mode {
            return Err(BackupError::InvalidPlan(
                "plan mode does not match the profile mode".into(),
            ));
        }
        if plan.manifest.profile_id != profile.id {
            return Err(BackupError::InvalidPlan(
                "plan manifest does not belong to this profile".into(),
            ));
        }
        let transform_id = self.transform_id();
        if plan.manifest.transform != transform_id {
            return Err(BackupError::TransformMismatch {
                expected: plan.manifest.transform.clone(),
                actual: transform_id,
            });
        }
        for action in &plan.actions {
            if let PlanAction::Conflict {
                path,
                kind,
                resolution: ConflictResolution::Unresolved,
            } = action
            {
                return Err(BackupError::UnresolvedConflict {
                    path: path.clone(),
                    kind: *kind,
                });
            }
        }
        let needs_trash = plan
            .actions
            .iter()
            .any(|action| matches!(action, PlanAction::Trash { .. }));
        if needs_trash && self.trash.is_none() {
            return Err(BackupError::NoTrashSink);
        }
        // Validate every path in the plan against the profile roots so a hand-edited or stale
        // plan cannot copy/trash files outside the profile.
        for action in &plan.actions {
            match action {
                PlanAction::Copy {
                    path,
                    from,
                    to,
                    source_path,
                    destination_path,
                    ..
                } => {
                    let native = validate_rel_path(path)?;
                    let expected_source = profile.source_root.join(&native);
                    let expected_dest = profile.destination_root.join(&native);
                    let valid = match (*from, *to) {
                        (Side::Source, Side::Destination) => {
                            *source_path == expected_source && *destination_path == expected_dest
                        }
                        (Side::Destination, Side::Source) => {
                            *source_path == expected_dest && *destination_path == expected_source
                        }
                        _ => false,
                    };
                    if !valid {
                        return Err(BackupError::InvalidPlan(format!(
                            "copy action for '{path}' does not match the profile roots"
                        )));
                    }
                }
                PlanAction::Trash {
                    path,
                    side,
                    target_path,
                    ..
                } => {
                    let native = validate_rel_path(path)?;
                    let valid = match *side {
                        Side::Source => *target_path == profile.source_root.join(&native),
                        Side::Destination => *target_path == profile.destination_root.join(&native),
                        Side::Both => false,
                    };
                    if !valid {
                        return Err(BackupError::InvalidPlan(format!(
                            "trash action for '{path}' does not match the profile roots"
                        )));
                    }
                }
                PlanAction::Conflict { .. }
                | PlanAction::Forget { .. }
                | PlanAction::Unchanged { .. }
                | PlanAction::Skip { .. } => {}
            }
        }

        let mut manifest = plan.manifest.clone();
        let mut copied = Vec::new();
        let mut trashed = Vec::new();
        let mut conflicts_skipped = Vec::new();
        let mut unchanged = 0usize;
        let mut forgotten = 0usize;
        let mut skipped = 0usize;

        for action in &plan.actions {
            match action {
                PlanAction::Copy {
                    path,
                    to,
                    source_path,
                    destination_path,
                    size,
                    sha256,
                    overwrite,
                    ..
                } => {
                    let parent = destination_path
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or(Path::new("."));
                    fs::create_dir_all(parent)?;
                    let (actual_size, actual_sha) = copy_file_verified(
                        source_path,
                        destination_path,
                        *overwrite,
                        self.transform.as_ref(),
                        *to == Side::Destination,
                        *size,
                        sha256,
                        path,
                    )?;
                    // The file inside the backup destination root is `destination_path`
                    // for source-to-destination copies, and `source_path` when an encoded
                    // destination copy is decoded back into the source root.
                    let destination_root_file = if *to == Side::Destination {
                        destination_path
                    } else {
                        source_path
                    };
                    let dest_stored_size = fs::symlink_metadata(destination_root_file)
                        .map(|metadata| metadata.len())
                        .unwrap_or(0);
                    manifest.entries.insert(
                        path.clone(),
                        ManifestEntry {
                            size: actual_size,
                            sha256: actual_sha.clone(),
                            source_mtime_ns: path_mtime_ns(source_path),
                            dest_mtime_ns: path_mtime_ns(destination_path),
                            dest_stored_size,
                        },
                    );
                    copied.push(CopiedFile {
                        path: path.clone(),
                        bytes: actual_size,
                        sha256: actual_sha,
                    });
                }
                PlanAction::Trash {
                    path, target_path, ..
                } => {
                    let trash = self.trash.as_ref().ok_or(BackupError::NoTrashSink)?;
                    trash.move_to_trash(target_path).map_err(|message| {
                        BackupError::TrashFailed {
                            path: target_path.clone(),
                            message,
                        }
                    })?;
                    manifest.entries.remove(path);
                    trashed.push(path.clone());
                }
                PlanAction::Conflict {
                    path, resolution, ..
                } => {
                    if *resolution == ConflictResolution::Skip {
                        conflicts_skipped.push(path.clone());
                    }
                }
                PlanAction::Forget { path } => {
                    manifest.entries.remove(path);
                    forgotten += 1;
                }
                PlanAction::Unchanged { .. } => unchanged += 1,
                PlanAction::Skip { .. } => skipped += 1,
            }
        }
        manifest.updated_unix_secs = now_unix_secs();
        store_manifest(
            &profile.destination_root,
            &manifest,
            self.manifest_key.as_ref(),
        )?;
        Ok(RunReport {
            profile_id: profile.id.clone(),
            mode: profile.mode,
            copied,
            trashed,
            conflicts_skipped,
            unchanged,
            forgotten,
            skipped,
            manifest_path: manifest_path(&profile.destination_root),
        })
    }

    /// Plans and immediately applies a backup/sync run.
    pub fn run(&self, profile: &BackupProfile) -> Result<RunReport, BackupError> {
        let plan = self.plan(profile)?;
        self.apply(profile, &plan)
    }

    /// Restores every entry in the destination manifest into `dest_root`.
    ///
    /// The restore is all-or-nothing: on any error every file committed by this
    /// call is rolled back and overwritten destinations are restored.
    pub fn restore(
        &self,
        profile: &BackupProfile,
        dest_root: &Path,
        options: &RestoreOptions,
    ) -> Result<RestoreReport, BackupError> {
        self.restore_with_control(profile, dest_root, options, &NoopRestoreControl)
    }

    /// Restores every manifest entry with progress and cancellation control.
    pub fn restore_with_control(
        &self,
        profile: &BackupProfile,
        dest_root: &Path,
        options: &RestoreOptions,
        control: &dyn RestoreControl,
    ) -> Result<RestoreReport, BackupError> {
        self.restore_filtered(profile, None, dest_root, options, control)
    }

    /// Restores only the selected manifest-relative `paths` into `dest_root`.
    pub fn restore_paths(
        &self,
        profile: &BackupProfile,
        paths: &[String],
        dest_root: &Path,
        options: &RestoreOptions,
    ) -> Result<RestoreReport, BackupError> {
        self.restore_paths_with_control(profile, paths, dest_root, options, &NoopRestoreControl)
    }

    /// Restores selected manifest-relative `paths` with progress and cancellation control.
    pub fn restore_paths_with_control(
        &self,
        profile: &BackupProfile,
        paths: &[String],
        dest_root: &Path,
        options: &RestoreOptions,
        control: &dyn RestoreControl,
    ) -> Result<RestoreReport, BackupError> {
        self.restore_filtered(profile, Some(paths), dest_root, options, control)
    }

    fn restore_filtered(
        &self,
        profile: &BackupProfile,
        selected: Option<&[String]>,
        dest_root: &Path,
        options: &RestoreOptions,
        control: &dyn RestoreControl,
    ) -> Result<RestoreReport, BackupError> {
        profile.validate()?;
        if dest_root.as_os_str().is_empty() {
            return Err(BackupError::InvalidProfile(
                "restore destination directory must not be empty".into(),
            ));
        }
        if dest_root.exists() && !dest_root.is_dir() {
            return Err(BackupError::NotADirectory(dest_root.to_path_buf()));
        }
        let manifest = self
            .load_verified_manifest(&profile.destination_root)?
            .ok_or_else(|| {
                BackupError::Manifest(format!(
                    "no backup manifest found at {}",
                    manifest_path(&profile.destination_root).display()
                ))
            })?;
        if manifest.profile_id != profile.id {
            return Err(BackupError::Manifest(format!(
                "manifest belongs to profile '{}', not '{}'",
                manifest.profile_id, profile.id
            )));
        }
        let transform_id = self.transform_id();
        if manifest.transform != transform_id {
            return Err(BackupError::TransformMismatch {
                expected: manifest.transform.clone(),
                actual: transform_id,
            });
        }

        let mut entries: Vec<(String, ManifestEntry)> = Vec::new();
        match selected {
            Some(paths) => {
                for path in paths {
                    validate_rel_path(path)?;
                    let entry = manifest
                        .entries
                        .get(path)
                        .ok_or_else(|| BackupError::ManifestEntryMissing(path.clone()))?;
                    entries.push((path.clone(), entry.clone()));
                }
            }
            None => {
                for (path, entry) in &manifest.entries {
                    entries.push((path.clone(), entry.clone()));
                }
            }
        }
        // De-duplicate selected paths while keeping deterministic (manifest-sorted) order.
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        entries.dedup_by(|a, b| a.0 == b.0);

        // Preflight: never overwrite an existing destination unless explicitly requested,
        // and never write through a symlink inside the restore root.
        for (path, _) in &entries {
            let native = validate_rel_path(path)?;
            let target = dest_root.join(&native);
            reject_symlink_path(dest_root, &target)?;
            if !options.overwrite && target.exists() {
                return Err(BackupError::DestinationExists(target));
            }
        }

        struct CommittedRestore {
            target: PathBuf,
            previous: Option<PathBuf>,
        }

        let total = entries.len();
        let mut restored: Vec<RestoredFile> = Vec::new();
        let mut total_bytes = 0u64;
        let mut committed: Vec<CommittedRestore> = Vec::new();
        let mut created_dirs: Vec<PathBuf> = Vec::new();

        let outcome = (|| -> Result<(), BackupError> {
            for (index, (path, entry)) in entries.iter().enumerate() {
                if control.is_cancelled() || !control.on_progress(index, total, path) {
                    return Err(BackupError::RestoreCancelled);
                }
                let native = validate_rel_path(path)?;
                let backup_file = profile.destination_root.join(&native);
                let target = dest_root.join(&native);
                let parent = target
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new("."));
                create_dir_all_tracked(parent, &mut created_dirs)?;
                let (temp_file, guard) = create_temp_file(&target, "restore")?;
                restore_entry_to_temp(
                    &backup_file,
                    temp_file,
                    guard.path(),
                    self.transform.as_ref(),
                    entry,
                    path,
                    control,
                )?;
                // Preserve an overwritten destination until the whole restore commits.
                let mut previous: Option<PathBuf> = None;
                if options.overwrite && target.exists() {
                    let previous_path = unique_side_path(&target, "restore-backup")?;
                    fs::rename(&target, &previous_path)?;
                    previous = Some(previous_path);
                }
                let commit_result = if options.overwrite {
                    replace_file_atomic(guard.path(), &target)
                } else {
                    commit_new_file(guard.path(), &target)
                };
                if let Err(err) = commit_result {
                    if let Some(previous_path) = previous {
                        let _ = fs::rename(&previous_path, &target);
                    }
                    return Err(err.into());
                }
                committed.push(CommittedRestore { target, previous });
                total_bytes = total_bytes.saturating_add(entry.size);
                restored.push(RestoredFile {
                    path: path.clone(),
                    bytes: entry.size,
                    sha256: entry.sha256.clone(),
                });
            }
            Ok(())
        })();

        match outcome {
            Ok(()) => {
                // All entries committed: discard the preserved previous files.
                for entry in &committed {
                    if let Some(previous) = &entry.previous {
                        let _ = fs::remove_file(previous);
                    }
                }
                Ok(RestoreReport {
                    restored,
                    total_bytes,
                })
            }
            Err(err) => {
                for entry in committed.into_iter().rev() {
                    let _ = fs::remove_file(&entry.target);
                    if let Some(previous) = entry.previous {
                        let _ = fs::rename(&previous, &entry.target);
                    }
                }
                for dir in created_dirs.into_iter().rev() {
                    let _ = fs::remove_dir(&dir);
                }
                Err(err)
            }
        }
    }
}

fn reject_symlink_path(dest_root: &Path, target: &Path) -> Result<(), BackupError> {
    match fs::symlink_metadata(dest_root) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(BackupError::UnsafePath(format!(
                "restore destination root is a symlink: {}",
                dest_root.display()
            )));
        }
        _ => {}
    }
    let relative = target.strip_prefix(dest_root).map_err(|_| {
        BackupError::UnsafePath(format!(
            "restore target {} is outside destination root",
            target.display()
        ))
    })?;
    let mut current = dest_root.to_path_buf();
    for component in relative.components() {
        current.push(component);
        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(BackupError::UnsafePath(format!(
                    "refusing to restore through symlink: {}",
                    current.display()
                )));
            }
            Ok(_) => {}
            Err(err) if err.kind() == ErrorKind::NotFound => break,
            Err(err) => return Err(BackupError::Io(err)),
        }
    }
    Ok(())
}

fn create_dir_all_tracked(dir: &Path, created_dirs: &mut Vec<PathBuf>) -> Result<(), BackupError> {
    if dir.as_os_str().is_empty() || dir == Path::new(".") || dir.exists() {
        return Ok(());
    }
    let mut missing = Vec::new();
    let mut current: Option<&Path> = Some(dir);
    while let Some(path) = current {
        if path.as_os_str().is_empty() || path == Path::new(".") || path.exists() {
            break;
        }
        missing.push(path.to_path_buf());
        current = path.parent();
    }
    for path in missing.into_iter().rev() {
        match fs::create_dir(&path) {
            Ok(()) => created_dirs.push(path),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
            Err(err) => return Err(BackupError::Io(err)),
        }
    }
    Ok(())
}

fn unique_side_path(target: &Path, tag: &str) -> Result<PathBuf, BackupError> {
    let (_file, guard) = create_temp_file(target, tag)?;
    let path = guard.path().to_path_buf();
    // Drop the guard to remove the placeholder; the random path is then free for rename.
    drop(guard);
    Ok(path)
}

struct CancelReader<'a, R> {
    inner: R,
    control: &'a dyn RestoreControl,
}

impl<R: Read> Read for CancelReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.control.is_cancelled() {
            return Err(io::Error::new(ErrorKind::Interrupted, "restore cancelled"));
        }
        self.inner.read(buf)
    }
}

#[allow(clippy::too_many_arguments)]
fn copy_file_verified(
    source_path: &Path,
    destination_path: &Path,
    overwrite: bool,
    transform: Option<&Arc<dyn Transform>>,
    to_destination: bool,
    expected_size: u64,
    expected_sha256: &str,
    label: &str,
) -> Result<(u64, String), BackupError> {
    if !overwrite && destination_path.exists() {
        return Err(BackupError::DestinationExists(
            destination_path.to_path_buf(),
        ));
    }
    let source_file = File::open(source_path)?;
    let mut reader = BufReader::new(source_file);
    let (temp_file, guard) = create_temp_file(destination_path, "backup")?;
    let mut writer = temp_file;
    // Destination payloads are stored through the transform (encode). Writing toward the
    // source root must produce plaintext, so an encoded destination copy is decoded instead.
    match (transform, to_destination) {
        (Some(transform), true) => transform.encode(&mut reader, &mut writer)?,
        (Some(transform), false) => transform.decode(&mut reader, &mut writer)?,
        (None, _) => {
            io::copy(&mut reader, &mut writer)?;
        }
    }
    writer.sync_all()?;
    drop(writer);

    // Verify the written payload before it can replace anything. A temp file for the
    // destination holds encoded bytes (decode to hash plaintext); a temp file for the source
    // holds plaintext bytes directly.
    let verify_transform = if to_destination { transform } else { None };
    let (plain_size, plain_sha) = hash_plain_path(guard.path(), verify_transform)?;
    if plain_size != expected_size {
        return Err(BackupError::SizeMismatch {
            path: label.to_string(),
            expected: expected_size,
            actual: plain_size,
        });
    }
    if plain_sha != expected_sha256 {
        return Err(BackupError::ChecksumMismatch {
            path: label.to_string(),
            expected: expected_sha256.to_string(),
            actual: plain_sha,
        });
    }
    if overwrite {
        replace_file_atomic(guard.path(), destination_path)?;
    } else {
        commit_new_file(guard.path(), destination_path)?;
    }
    Ok((plain_size, plain_sha))
}

fn restore_entry_to_temp(
    backup_path: &Path,
    temp_file: File,
    temp_path: &Path,
    transform: Option<&Arc<dyn Transform>>,
    entry: &ManifestEntry,
    label: &str,
    control: &dyn RestoreControl,
) -> Result<(), BackupError> {
    let backup_file = File::open(backup_path).map_err(|err| {
        if err.kind() == ErrorKind::NotFound {
            BackupError::ManifestEntryMissing(format!(
                "backup file is missing for '{label}' ({})",
                backup_path.display()
            ))
        } else {
            BackupError::Io(err)
        }
    })?;
    let mut reader = CancelReader {
        inner: BufReader::new(backup_file),
        control,
    };
    let mut writer = temp_file;
    let copy_result: Result<(), BackupError> = match transform {
        Some(transform) => transform.decode(&mut reader, &mut writer),
        None => io::copy(&mut reader, &mut writer)
            .map(|_| ())
            .map_err(BackupError::Io),
    };
    if let Err(err) = copy_result {
        if control.is_cancelled() {
            return Err(BackupError::RestoreCancelled);
        }
        return Err(err);
    }
    writer.sync_all()?;
    drop(writer);

    // Byte-for-byte verification of the decoded plaintext against the manifest.
    let (plain_size, plain_sha) = hash_plain_path(temp_path, None)?;
    if plain_size != entry.size {
        return Err(BackupError::SizeMismatch {
            path: label.to_string(),
            expected: entry.size,
            actual: plain_size,
        });
    }
    if plain_sha != entry.sha256 {
        return Err(BackupError::ChecksumMismatch {
            path: label.to_string(),
            expected: entry.sha256.clone(),
            actual: plain_sha,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_reject_traversal_and_reserved_names() {
        assert_eq!(
            validate_rel_path("a/b/c.txt").expect("valid"),
            PathBuf::from("a").join("b").join("c.txt")
        );
        for bad in [
            "",
            "/abs/path",
            "../escape",
            "a/../b",
            "a/./b",
            "a//b",
            "a/",
            "a\0b",
            ".rfa-backup/manifest.json",
            ".rfa-backup",
        ] {
            assert!(
                matches!(validate_rel_path(bad), Err(BackupError::UnsafePath(_))),
                "should reject {bad:?}"
            );
        }
        assert!(
            validate_rel_path("a\\b.txt").is_ok(),
            "backslash is an ordinary character on Android/Linux"
        );
        assert!(validate_rel_path("résumé/файл.txt").is_ok());
    }

    #[test]
    fn manifest_round_trip_and_unsafe_manifest_rejected() {
        let dir = tempfile::tempdir().expect("tempdir");
        let manifest = Manifest {
            format: MANIFEST_FORMAT_VERSION,
            profile_id: "photos".into(),
            transform: None,
            updated_unix_secs: 123,
            entries: BTreeMap::from([(
                "a/b.txt".to_string(),
                ManifestEntry {
                    size: 3,
                    sha256: "00".repeat(32),
                    source_mtime_ns: 10,
                    dest_mtime_ns: 20,
                    dest_stored_size: 3,
                },
            )]),
        };
        store_manifest(dir.path(), &manifest, None).expect("store");
        let loaded = load_manifest(dir.path()).expect("load").expect("some");
        assert_eq!(loaded, manifest);

        // Hostile manifest with a traversal path is rejected on load.
        let mut hostile = manifest.clone();
        hostile
            .entries
            .insert("../outside.txt".into(), manifest.entries["a/b.txt"].clone());
        fs::write(
            manifest_path(dir.path()),
            serde_json::to_vec(&hostile).expect("json"),
        )
        .expect("write hostile");
        assert!(matches!(
            load_manifest(dir.path()),
            Err(BackupError::UnsafePath(_))
        ));
    }

    #[test]
    fn missing_manifest_returns_none() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(load_manifest(dir.path()).expect("load").is_none());
    }
}
