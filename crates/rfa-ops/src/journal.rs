//! Persistent undo/redo journal with crash-safe writes.

use crate::error::{ConflictError, JournalError, OpError, OpResult};
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

/// Maximum journal entries to keep in memory and on disk.
const MAX_JOURNAL_ENTRIES: usize = 1000;
/// Journal file name.
const JOURNAL_FILE: &str = "operations.journal";
/// Journal version for format compatibility.
const JOURNAL_VERSION: u32 = 2;

/// Operation type for journal entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OpType {
    Copy,
    Move,
    Delete,
    Trash,
    Rename,
    Mkdir,
}

/// Status of a journal entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OpStatus {
    /// Operation is in progress (not yet committed).
    Pending,
    /// Operation completed successfully.
    Committed,
    /// Operation was rolled back.
    RolledBack,
    /// Operation failed.
    Failed,
}

/// A single journal entry representing an operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JournalEntry {
    pub id: String,
    pub op_type: OpType,
    pub status: OpStatus,
    pub timestamp_ms: u64,
    /// Source paths (for copy/move/delete/trash/rename).
    pub sources: Vec<PathBuf>,
    /// Destination path (for copy/move/rename/mkdir).
    pub destination: Option<PathBuf>,
    /// For trash: the trash entry ID to restore.
    pub trash_id: Option<String>,
    /// For rename: the old name.
    pub old_name: Option<String>,
    /// Conflict policy used.
    pub conflict_policy: Option<String>,
    /// Bytes processed (for progress/resume).
    pub bytes_processed: u64,
    /// Total bytes (for progress).
    pub total_bytes: u64,
    /// Error message if failed.
    pub error: Option<String>,
    /// For copy: the retained copy of the pre-existing destination that was
    /// replaced, so undo can restore it (DL-2). Stored as a sibling staging
    /// path on the same backend/volume.
    pub replaced_backup: Option<PathBuf>,
}

impl JournalEntry {
    pub fn new(op_type: OpType, sources: Vec<PathBuf>, destination: Option<PathBuf>) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            op_type,
            status: OpStatus::Pending,
            timestamp_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            sources,
            destination,
            trash_id: None,
            old_name: None,
            conflict_policy: None,
            bytes_processed: 0,
            total_bytes: 0,
            error: None,
            replaced_backup: None,
        }
    }

    pub fn trash_restore(trash_id: String, original_path: PathBuf) -> Self {
        let mut entry = Self::new(OpType::Trash, vec![original_path], None);
        entry.trash_id = Some(trash_id);
        entry
    }

    pub fn rename_op(old_path: PathBuf, new_path: PathBuf, old_name: String) -> Self {
        let mut entry = Self::new(OpType::Rename, vec![old_path], Some(new_path));
        entry.old_name = Some(old_name);
        entry
    }

    pub fn mkdir_op(path: PathBuf) -> Self {
        Self::new(OpType::Mkdir, vec![], Some(path))
    }
}

/// Version 1 journal entry layout, kept only for reading existing journals.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct LegacyJournalEntryV1 {
    id: String,
    op_type: OpType,
    status: OpStatus,
    timestamp_ms: u64,
    sources: Vec<PathBuf>,
    destination: Option<PathBuf>,
    trash_id: Option<String>,
    old_name: Option<String>,
    conflict_policy: Option<String>,
    bytes_processed: u64,
    total_bytes: u64,
    error: Option<String>,
}

impl From<LegacyJournalEntryV1> for JournalEntry {
    fn from(entry: LegacyJournalEntryV1) -> Self {
        Self {
            id: entry.id,
            op_type: entry.op_type,
            status: entry.status,
            timestamp_ms: entry.timestamp_ms,
            sources: entry.sources,
            destination: entry.destination,
            trash_id: entry.trash_id,
            old_name: entry.old_name,
            conflict_policy: entry.conflict_policy,
            bytes_processed: entry.bytes_processed,
            total_bytes: entry.total_bytes,
            error: entry.error,
            replaced_backup: None,
        }
    }
}

/// Crash-safe journal with write-ahead logging.
#[derive(Clone)]
pub struct Journal {
    path: PathBuf,
    entries: Arc<Mutex<VecDeque<JournalEntry>>>,
    max_entries: usize,
    dirty: Arc<Mutex<bool>>,
    /// Serializes temp-file writes + renames so concurrent `add`/`commit`
    /// calls cannot race on the shared temp journal path.
    persist_lock: Arc<Mutex<()>>,
}

impl Journal {
    /// Opens or creates a journal at the given directory.
    pub fn new(journal_dir: &Path) -> OpResult<Self> {
        fs::create_dir_all(journal_dir)
            .map_err(|e| OpError::Journal(JournalError::Io(e.to_string())))?;
        let path = journal_dir.join(JOURNAL_FILE);

        let entries = if path.exists() {
            Self::load_entries(&path)?
        } else {
            VecDeque::new()
        };

        Ok(Self {
            path,
            entries: Arc::new(Mutex::new(entries)),
            max_entries: MAX_JOURNAL_ENTRIES,
            dirty: Arc::new(Mutex::new(false)),
            persist_lock: Arc::new(Mutex::new(())),
        })
    }

    /// Loads journal entries from disk.
    fn load_entries(path: &Path) -> OpResult<VecDeque<JournalEntry>> {
        let file =
            File::open(path).map_err(|e| OpError::Journal(JournalError::Io(e.to_string())))?;
        let mut reader = BufReader::new(file);

        // Read header
        let mut header = [0u8; 8];
        reader
            .read_exact(&mut header)
            .map_err(|e| OpError::Journal(JournalError::Io(e.to_string())))?;
        let version = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
        let entry_count = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);

        if version != 1 && version != JOURNAL_VERSION {
            return Err(OpError::Journal(JournalError::Corruption(format!(
                "unsupported journal version: {}",
                version
            ))));
        }

        let mut entries = VecDeque::with_capacity(entry_count as usize);
        for _ in 0..entry_count {
            // Read entry length
            let mut len_bytes = [0u8; 4];
            reader
                .read_exact(&mut len_bytes)
                .map_err(|e| OpError::Journal(JournalError::Io(e.to_string())))?;
            let len = u32::from_le_bytes(len_bytes) as usize;

            // Read entry data
            let mut buf = vec![0u8; len];
            reader
                .read_exact(&mut buf)
                .map_err(|e| OpError::Journal(JournalError::Io(e.to_string())))?;

            let entry: JournalEntry = if version == 1 {
                // v1 entries predate `replaced_backup`; keep reading them so
                // existing journals stay usable (RISKS/MIGRATION data policy).
                let legacy: LegacyJournalEntryV1 = bincode::deserialize(&buf)
                    .map_err(|e| OpError::Journal(JournalError::Corruption(e.to_string())))?;
                legacy.into()
            } else {
                bincode::deserialize(&buf)
                    .map_err(|e| OpError::Journal(JournalError::Corruption(e.to_string())))?
            };
            entries.push_back(entry);
        }

        Ok(entries)
    }

    /// Writes all entries to disk atomically (write to temp, then rename).
    fn persist(&self) -> OpResult<()> {
        let _persist_guard = self.persist_lock.lock().unwrap();
        // Unique temp path: separate Journal instances sharing a directory
        // cannot clobber each other's in-flight snapshot.
        let temp_path =
            self.path
                .with_file_name(format!("{}.{}.tmp", JOURNAL_FILE, Uuid::new_v4()));
        {
            let file = OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&temp_path)
                .map_err(|e| OpError::Journal(JournalError::Io(e.to_string())))?;
            let mut writer = BufWriter::new(file);

            // Write header
            let entries = self.entries.lock().unwrap();
            writer
                .write_all(&JOURNAL_VERSION.to_le_bytes())
                .map_err(|e| OpError::Journal(JournalError::Io(e.to_string())))?;
            writer
                .write_all(&(entries.len() as u32).to_le_bytes())
                .map_err(|e| OpError::Journal(JournalError::Io(e.to_string())))?;

            // Write entries
            for entry in entries.iter() {
                let data = bincode::serialize(entry)
                    .map_err(|e| OpError::Journal(JournalError::Corruption(e.to_string())))?;
                writer
                    .write_all(&(data.len() as u32).to_le_bytes())
                    .map_err(|e| OpError::Journal(JournalError::Io(e.to_string())))?;
                writer
                    .write_all(&data)
                    .map_err(|e| OpError::Journal(JournalError::Io(e.to_string())))?;
            }

            writer
                .flush()
                .map_err(|e| OpError::Journal(JournalError::Io(e.to_string())))?;
            // Ensure data is on disk
            writer
                .get_ref()
                .sync_all()
                .map_err(|e| OpError::Journal(JournalError::Io(e.to_string())))?;
        }

        // Atomic rename
        if let Err(error) = fs::rename(&temp_path, &self.path) {
            let _ = fs::remove_file(&temp_path);
            return Err(OpError::Journal(JournalError::Io(error.to_string())));
        }
        *self.dirty.lock().unwrap() = false;
        Ok(())
    }

    /// Adds a new entry to the journal (Pending status).
    pub fn add(&self, entry: JournalEntry) -> OpResult<String> {
        let id = entry.id.clone();
        {
            let mut entries = self.entries.lock().unwrap();
            // Enforce max entries (remove oldest committed/rolled back)
            while entries.len() >= self.max_entries {
                let evict = entries.front().is_some_and(|e| {
                    e.status == OpStatus::Committed || e.status == OpStatus::RolledBack
                });
                if !evict {
                    break; // Don't remove pending/failed entries
                }
                entries.pop_front();
            }
            entries.push_back(entry);
        }
        *self.dirty.lock().unwrap() = true;
        self.persist()?;
        Ok(id)
    }

    /// Updates an entry's status and progress.
    pub fn update(
        &self,
        id: &str,
        status: OpStatus,
        bytes_processed: u64,
        error: Option<String>,
    ) -> OpResult<()> {
        let mut updated = false;
        {
            let mut entries = self.entries.lock().unwrap();
            for entry in entries.iter_mut() {
                if entry.id == id {
                    entry.status = status;
                    entry.bytes_processed = bytes_processed;
                    entry.error = error;
                    updated = true;
                    break;
                }
            }
        }
        if updated {
            *self.dirty.lock().unwrap() = true;
            self.persist()?;
        }
        Ok(())
    }

    /// Records the actual copy outcome (resolved destination and any retained
    /// replaced-original backup) before the entry is committed.
    pub fn record_copy_outcome(
        &self,
        id: &str,
        destination: Option<PathBuf>,
        replaced_backup: Option<PathBuf>,
    ) -> OpResult<()> {
        let mut updated = false;
        {
            let mut entries = self.entries.lock().unwrap();
            for entry in entries.iter_mut() {
                if entry.id == id {
                    entry.destination = destination;
                    entry.replaced_backup = replaced_backup;
                    updated = true;
                    break;
                }
            }
        }
        if updated {
            *self.dirty.lock().unwrap() = true;
            self.persist()?;
        }
        Ok(())
    }

    /// Marks an entry as committed (successful).
    pub fn commit(&self, id: &str) -> OpResult<()> {
        self.update(id, OpStatus::Committed, 0, None)
    }

    /// Marks an entry as failed.
    pub fn fail(&self, id: &str, error: String) -> OpResult<()> {
        self.update(id, OpStatus::Failed, 0, Some(error))
    }

    /// Marks an entry as rolled back.
    pub fn rollback(&self, id: &str) -> OpResult<()> {
        self.update(id, OpStatus::RolledBack, 0, None)
    }

    /// Gets an entry by ID.
    pub fn get(&self, id: &str) -> OpResult<Option<JournalEntry>> {
        let entries = self.entries.lock().unwrap();
        Ok(entries.iter().find(|e| e.id == id).cloned())
    }

    /// Gets the most recent undoable entry (Committed, not Trash restore).
    pub fn last_undoable(&self) -> OpResult<Option<JournalEntry>> {
        let entries = self.entries.lock().unwrap();
        Ok(entries
            .iter()
            .rev()
            .find(|e| {
                e.status == OpStatus::Committed
                    && matches!(
                        e.op_type,
                        OpType::Copy
                            | OpType::Move
                            | OpType::Delete
                            | OpType::Trash
                            | OpType::Rename
                            | OpType::Mkdir
                    )
                    // A hard delete is only undoable when a trash entry was
                    // recorded for it; delete() itself leaves trash_id empty
                    // and is therefore not offered as undoable (BUG-5).
                    && (e.op_type != OpType::Delete || e.trash_id.is_some())
                    // A copy skipped by a conflict policy copied nothing, so
                    // there is no destination to remove on undo.
                    && !(e.op_type == OpType::Copy && e.destination.is_none())
            })
            .cloned())
    }

    /// Gets the most recent redoable entry (RolledBack).
    pub fn last_redoable(&self) -> OpResult<Option<JournalEntry>> {
        let entries = self.entries.lock().unwrap();
        Ok(entries
            .iter()
            .rev()
            .find(|e| e.status == OpStatus::RolledBack)
            .cloned())
    }

    /// Lists all entries (for UI).
    pub fn list(&self) -> OpResult<Vec<JournalEntry>> {
        let entries = self.entries.lock().unwrap();
        Ok(entries.iter().cloned().collect())
    }

    /// Reconciles non-terminal entries on startup (marks pending as failed).
    pub fn reconcile(&self) -> OpResult<Vec<JournalEntry>> {
        let mut reconciled = Vec::new();
        {
            let mut entries = self.entries.lock().unwrap();
            for entry in entries.iter_mut() {
                if entry.status == OpStatus::Pending {
                    entry.status = OpStatus::Failed;
                    entry.error = Some("Process crashed during operation".into());
                    reconciled.push(entry.clone());
                }
            }
        }
        if !reconciled.is_empty() {
            *self.dirty.lock().unwrap() = true;
            self.persist()?;
        }
        Ok(reconciled)
    }

    /// Clears old committed/rolled-back entries beyond max_entries.
    pub fn compact(&self) -> OpResult<usize> {
        let removed = {
            let mut entries = self.entries.lock().unwrap();
            let original_len = entries.len();
            entries.retain(|e| e.status == OpStatus::Pending || e.status == OpStatus::Failed);
            original_len - entries.len()
        };
        if removed > 0 {
            *self.dirty.lock().unwrap() = true;
            self.persist()?;
        }
        Ok(removed)
    }

    /// Forces a persist if dirty.
    pub fn flush(&self) -> OpResult<()> {
        let dirty = *self.dirty.lock().unwrap();
        if dirty {
            self.persist()?;
        }
        Ok(())
    }
}

/// One source→destination mapping for a multi-source copy/move into a directory.
/// Additive helper type: existing `JournalEntry` still stores a single
/// `destination` for backwards-compatible journal v1/v2 persistence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DestinationMapping {
    pub source: PathBuf,
    pub destination: PathBuf,
}

/// Builds safe per-source destinations for copying/moving multiple sources
/// into `destination_dir` (each source keeps its own file name). Rejects empty
/// source lists, duplicate destination names, missing/invalid names, and
/// copying a directory into itself or one of its descendants.
pub fn map_sources_into_directory(
    sources: &[PathBuf],
    destination_dir: &Path,
) -> OpResult<Vec<DestinationMapping>> {
    if sources.is_empty() {
        return Err(OpError::InvalidState(
            "multi-source operation requires at least one source".into(),
        ));
    }
    let mut seen = HashSet::new();
    let mut mappings = Vec::with_capacity(sources.len());
    for source in sources {
        let name = source.file_name().ok_or_else(|| {
            OpError::InvalidName(format!("source has no file name: {}", source.display()))
        })?;
        crate::conflict::validate_name(name)
            .map_err(|_| OpError::InvalidName(name.to_string_lossy().into_owned()))?;
        let destination = destination_dir.join(name);
        if source == &destination {
            return Err(OpError::InvalidState(format!(
                "source and destination are identical: {}",
                source.display()
            )));
        }
        if !seen.insert(destination.clone()) {
            return Err(OpError::Conflict(ConflictError::FileExists {
                path: destination,
            }));
        }
        let source_is_dir = fs::symlink_metadata(source)
            .map(|m| m.is_dir())
            .unwrap_or(false);
        if source_is_dir && (destination.starts_with(source) || destination_dir.starts_with(source))
        {
            return Err(OpError::InvalidState(
                "cannot copy or move a directory into itself".into(),
            ));
        }
        mappings.push(DestinationMapping {
            source: source.clone(),
            destination,
        });
    }
    Ok(mappings)
}

/// Creates an undo action from a journal entry.
pub fn create_undo_action(entry: &JournalEntry) -> OpResult<UndoAction> {
    match entry.op_type {
        OpType::Copy => {
            let destination = entry
                .destination
                .as_ref()
                .ok_or_else(|| {
                    OpError::Journal(JournalError::InvalidState("copy has no destination".into()))
                })?
                .clone();
            if let Some(backup) = entry.replaced_backup.clone() {
                // Undo copy-with-replace = remove the new copy and put the
                // overwritten original back in place (DL-2).
                Ok(UndoAction::UndoCopyReplace {
                    destination,
                    backup,
                })
            } else {
                // Undo copy into a new destination = delete the destination.
                Ok(UndoAction::Delete {
                    paths: vec![destination],
                })
            }
        }
        OpType::Move => {
            // Undo move = move back from destination to source
            Ok(UndoAction::MoveBack {
                from: entry
                    .destination
                    .as_ref()
                    .ok_or_else(|| {
                        OpError::Journal(JournalError::InvalidState(
                            "move has no destination".into(),
                        ))
                    })?
                    .clone(),
                to: entry
                    .sources
                    .first()
                    .ok_or_else(|| {
                        OpError::Journal(JournalError::InvalidState("move has no source".into()))
                    })?
                    .clone(),
            })
        }
        OpType::Delete => {
            // A hard delete cannot be undone from the journal: it has no trash
            // entry to restore from. Report that explicitly instead of failing
            // with a misleading "delete has no trash ID" (BUG-5). (If a future
            // caller records a trash_id for a reversible delete, honour it.)
            let trash_id = entry.trash_id.clone().ok_or_else(|| {
                OpError::Journal(JournalError::InvalidState(
                    "hard delete is not undoable (no trash ID)".into(),
                ))
            })?;
            Ok(UndoAction::RestoreFromTrash {
                trash_id,
                original_path: entry
                    .sources
                    .first()
                    .ok_or_else(|| {
                        OpError::Journal(JournalError::InvalidState("delete has no source".into()))
                    })?
                    .clone(),
            })
        }
        OpType::Trash => {
            // Undo trash = restore from trash
            Ok(UndoAction::RestoreFromTrash {
                trash_id: entry.trash_id.clone().ok_or_else(|| {
                    OpError::Journal(JournalError::InvalidState("trash has no trash ID".into()))
                })?,
                original_path: entry
                    .sources
                    .first()
                    .ok_or_else(|| {
                        OpError::Journal(JournalError::InvalidState("trash has no source".into()))
                    })?
                    .clone(),
            })
        }
        OpType::Rename => {
            // Undo rename = rename back to old name
            Ok(UndoAction::RenameBack {
                path: entry
                    .destination
                    .as_ref()
                    .ok_or_else(|| {
                        OpError::Journal(JournalError::InvalidState(
                            "rename has no destination".into(),
                        ))
                    })?
                    .clone(),
                old_name: entry.old_name.clone().ok_or_else(|| {
                    OpError::Journal(JournalError::InvalidState("rename has no old name".into()))
                })?,
            })
        }
        OpType::Mkdir => {
            // Undo mkdir = remove directory
            Ok(UndoAction::Delete {
                paths: vec![
                    entry
                        .destination
                        .as_ref()
                        .ok_or_else(|| {
                            OpError::Journal(JournalError::InvalidState(
                                "mkdir has no destination".into(),
                            ))
                        })?
                        .clone(),
                ],
            })
        }
    }
}

/// Creates a redo action from a journal entry (re-applies the original operation).
pub fn create_redo_action(entry: &JournalEntry) -> OpResult<RedoAction> {
    match entry.op_type {
        OpType::Copy => Ok(RedoAction::Copy {
            sources: entry.sources.clone(),
            destination: entry.destination.clone().ok_or_else(|| {
                OpError::Journal(JournalError::InvalidState("copy has no destination".into()))
            })?,
            conflict_policy: entry.conflict_policy.clone().unwrap_or_default(),
        }),
        OpType::Move => Ok(RedoAction::Move {
            sources: entry.sources.clone(),
            destination: entry.destination.clone().ok_or_else(|| {
                OpError::Journal(JournalError::InvalidState("move has no destination".into()))
            })?,
            conflict_policy: entry.conflict_policy.clone().unwrap_or_default(),
        }),
        OpType::Delete => Ok(RedoAction::Delete {
            paths: entry.sources.clone(),
        }),
        OpType::Trash => Ok(RedoAction::Trash {
            paths: entry.sources.clone(),
        }),
        OpType::Rename => Ok(RedoAction::Rename {
            path: entry
                .sources
                .first()
                .ok_or_else(|| {
                    OpError::Journal(JournalError::InvalidState("rename has no source".into()))
                })?
                .clone(),
            new_name: entry
                .destination
                .as_ref()
                .ok_or_else(|| {
                    OpError::Journal(JournalError::InvalidState(
                        "rename has no destination".into(),
                    ))
                })?
                .file_name()
                .ok_or_else(|| {
                    OpError::Journal(JournalError::InvalidState(
                        "rename destination has no filename".into(),
                    ))
                })?
                .to_string_lossy()
                .into_owned(),
        }),
        OpType::Mkdir => Ok(RedoAction::Mkdir {
            path: entry.destination.clone().ok_or_else(|| {
                OpError::Journal(JournalError::InvalidState(
                    "mkdir has no destination".into(),
                ))
            })?,
        }),
    }
}

/// Action to perform for undo.
#[derive(Debug, Clone)]
pub enum UndoAction {
    Delete {
        paths: Vec<PathBuf>,
    },
    /// Undo of a copy that replaced an existing destination: remove the copied
    /// destination and restore the retained original from `backup`.
    UndoCopyReplace {
        destination: PathBuf,
        backup: PathBuf,
    },
    MoveBack {
        from: PathBuf,
        to: PathBuf,
    },
    RestoreFromTrash {
        trash_id: String,
        original_path: PathBuf,
    },
    RenameBack {
        path: PathBuf,
        old_name: String,
    },
}

/// Action to perform for redo.
#[derive(Debug, Clone)]
pub enum RedoAction {
    Copy {
        sources: Vec<PathBuf>,
        destination: PathBuf,
        conflict_policy: String,
    },
    Move {
        sources: Vec<PathBuf>,
        destination: PathBuf,
        conflict_policy: String,
    },
    Delete {
        paths: Vec<PathBuf>,
    },
    Trash {
        paths: Vec<PathBuf>,
    },
    Rename {
        path: PathBuf,
        new_name: String,
    },
    Mkdir {
        path: PathBuf,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_journal_basic() {
        let dir = tempdir().unwrap();
        let journal = Journal::new(dir.path()).unwrap();

        let entry = JournalEntry::new(
            OpType::Copy,
            vec![PathBuf::from("/src/file.txt")],
            Some(PathBuf::from("/dst/file.txt")),
        );
        let id = journal.add(entry).unwrap();

        let retrieved = journal.get(&id).unwrap().unwrap();
        assert_eq!(retrieved.op_type, OpType::Copy);
        assert_eq!(retrieved.status, OpStatus::Pending);

        journal.commit(&id).unwrap();
        let retrieved = journal.get(&id).unwrap().unwrap();
        assert_eq!(retrieved.status, OpStatus::Committed);
    }

    #[test]
    fn test_journal_persist_and_reload() {
        let dir = tempdir().unwrap();
        {
            let journal = Journal::new(dir.path()).unwrap();
            let entry = JournalEntry::new(
                OpType::Move,
                vec![PathBuf::from("/src/file.txt")],
                Some(PathBuf::from("/dst/file.txt")),
            );
            journal.add(entry).unwrap();
        }

        // Reload
        let journal = Journal::new(dir.path()).unwrap();
        let entries = journal.list().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].op_type, OpType::Move);
    }

    #[test]
    fn test_journal_reconcile() {
        let dir = tempdir().unwrap();
        {
            let journal = Journal::new(dir.path()).unwrap();
            let mut entry = JournalEntry::new(
                OpType::Copy,
                vec![PathBuf::from("/src/file.txt")],
                Some(PathBuf::from("/dst/file.txt")),
            );
            entry.status = OpStatus::Pending; // Simulate crash
            journal.add(entry).unwrap();
        }

        // Reload and reconcile
        let journal = Journal::new(dir.path()).unwrap();
        let reconciled = journal.reconcile().unwrap();
        assert_eq!(reconciled.len(), 1);
        assert_eq!(reconciled[0].status, OpStatus::Failed);
    }

    #[test]
    fn test_journal_max_entries() {
        let dir = tempdir().unwrap();
        let journal = Journal::new(dir.path()).unwrap();

        // Add more than max entries, committing as we go
        for i in 0..MAX_JOURNAL_ENTRIES + 10 {
            let entry = JournalEntry::new(
                OpType::Copy,
                vec![PathBuf::from(format!("/src/file{}.txt", i))],
                Some(PathBuf::from(format!("/dst/file{}.txt", i))),
            );
            let id = journal.add(entry).unwrap();
            journal.commit(&id).unwrap();
        }

        let entries = journal.list().unwrap();
        // Should not exceed max_entries (old committed entries removed during add)
        assert!(entries.len() <= MAX_JOURNAL_ENTRIES);
    }

    #[test]
    fn test_journal_reads_v1_entries_without_replaced_backup() {
        let dir = tempdir().unwrap();
        let legacy = LegacyJournalEntryV1 {
            id: "legacy-1".into(),
            op_type: OpType::Copy,
            status: OpStatus::Committed,
            timestamp_ms: 123,
            sources: vec![PathBuf::from("/src/a.txt")],
            destination: Some(PathBuf::from("/dst/a.txt")),
            trash_id: None,
            old_name: None,
            conflict_policy: Some("Replace".into()),
            bytes_processed: 5,
            total_bytes: 5,
            error: None,
        };
        let data = bincode::serialize(&legacy).unwrap();
        let mut raw = Vec::new();
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&(data.len() as u32).to_le_bytes());
        raw.extend_from_slice(&data);
        fs::write(dir.path().join(JOURNAL_FILE), raw).unwrap();

        let journal = Journal::new(dir.path()).unwrap();
        let entries = journal.list().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "legacy-1");
        assert_eq!(entries[0].status, OpStatus::Committed);
        assert!(entries[0].replaced_backup.is_none());
    }

    #[test]
    fn test_undo_action_creation() {
        let entry = JournalEntry::new(
            OpType::Copy,
            vec![PathBuf::from("/src/file.txt")],
            Some(PathBuf::from("/dst/file.txt")),
        );
        let action = create_undo_action(&entry).unwrap();
        assert!(matches!(action, UndoAction::Delete { .. }));

        let mut replaced = JournalEntry::new(
            OpType::Copy,
            vec![PathBuf::from("/src/file.txt")],
            Some(PathBuf::from("/dst/file.txt")),
        );
        replaced.replaced_backup = Some(PathBuf::from("/dst/.rfa-backup-1"));
        let action = create_undo_action(&replaced).unwrap();
        assert!(matches!(
            action,
            UndoAction::UndoCopyReplace { backup, .. }
                if backup == Path::new("/dst/.rfa-backup-1")
        ));

        let entry = JournalEntry::new(
            OpType::Move,
            vec![PathBuf::from("/src/file.txt")],
            Some(PathBuf::from("/dst/file.txt")),
        );
        let action = create_undo_action(&entry).unwrap();
        assert!(matches!(action, UndoAction::MoveBack { .. }));

        let mut entry =
            JournalEntry::new(OpType::Trash, vec![PathBuf::from("/src/file.txt")], None);
        entry.trash_id = Some("trash-123".into());
        let action = create_undo_action(&entry).unwrap();
        assert!(matches!(action, UndoAction::RestoreFromTrash { .. }));
    }

    #[test]
    fn test_map_sources_into_directory_rejects_self_copy_and_duplicates() {
        let dir = tempdir().unwrap();
        let src_dir = dir.path().join("folder");
        fs::create_dir(&src_dir).unwrap();
        let file = src_dir.join("a.txt");
        fs::write(&file, b"x").unwrap();
        let dest_dir = dir.path().join("dest");
        fs::create_dir(&dest_dir).unwrap();

        let mappings = map_sources_into_directory(std::slice::from_ref(&file), &dest_dir).unwrap();
        assert_eq!(mappings.len(), 1);
        assert_eq!(mappings[0].destination, dest_dir.join("a.txt"));

        // Copying a folder into itself or its descendant is rejected.
        assert!(map_sources_into_directory(std::slice::from_ref(&src_dir), &src_dir).is_err());
        let nested = src_dir.join("nested");
        assert!(map_sources_into_directory(std::slice::from_ref(&src_dir), &nested).is_err());

        // Duplicate base names conflict instead of silently overwriting.
        let other_dir = dir.path().join("other");
        fs::create_dir(&other_dir).unwrap();
        let other_file = other_dir.join("a.txt");
        fs::write(&other_file, b"y").unwrap();
        assert!(map_sources_into_directory(&[file, other_file], &dest_dir).is_err());
    }
}
