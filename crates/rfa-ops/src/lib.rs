//! `rfa-ops` — file operations, trash and undo journal for RustyFiles Android.
//!
//! This crate provides:
//! - **Copy/Move/Delete/Rename/Mkdir** jobs with conflict resolution, pause/resume/cancel
//! - **Trash** per-volume with restore metadata (freedesktop.org trash spec compatible)
//! - **Undo/Redo journal** persisted to disk, crash-safe with write-ahead logging
//! - **Progress reporting** throttled to ~10 updates/sec via `rfa_api::JobHost`
//!
//! # Design principles
//!
//! - No `unsafe` code (only `rfa-fs` and `rfa-android` may use `unsafe`)
//! - Std threads + `crossbeam-channel`, no async runtime
//! - Crash-safe: journal uses atomic writes (temp file + rename), fsync on commit
//! - Bounded memory: journal capped at 1000 entries, progress channel bounded
//! - Typed errors: all errors are `OpError` with context, no panics

#![forbid(unsafe_code)]

mod conflict;
mod error;
mod journal;
mod operations;
mod progress;
mod trash;

pub use conflict::{ConflictPolicy, ConflictResolver, generate_unique_name, resolve_conflict};
pub use error::{ConflictError, JournalError, OpError, OpResult, TrashError};
pub use journal::{
    Journal, JournalEntry, OpStatus, OpType, RedoAction, UndoAction, create_redo_action,
    create_undo_action,
};
pub use operations::{
    JobHandle, JobState, copy, delete, execute_redo, execute_undo, mkdir, move_op, rename, trash_op,
};
pub use progress::{ProgressProcessor, ProgressReporter, ProgressUpdate};
pub use trash::{Trash, TrashEntry, TrashInfo};

use rfa_api::{CancelToken, FsBackend, JobHost, Location};
use std::path::Path;
use std::sync::Arc;

/// High-level operations engine that coordinates backends, trash, journal and progress.
pub struct OperationsEngine {
    backend: Arc<dyn FsBackend>,
    trash: Option<Trash>,
    journal: Option<Journal>,
    job_host: Option<Arc<dyn JobHost>>,
}

impl OperationsEngine {
    /// Creates a new operations engine.
    pub fn new(backend: Arc<dyn FsBackend>) -> Self {
        Self {
            backend,
            trash: None,
            journal: None,
            job_host: None,
        }
    }

    /// Sets the trash manager for a volume.
    pub fn with_trash(mut self, trash: Trash) -> Self {
        self.trash = Some(trash);
        self
    }

    /// Sets the journal for undo/redo.
    pub fn with_journal(mut self, journal: Journal) -> Self {
        self.journal = Some(journal);
        self
    }

    /// Sets the job host for progress reporting.
    pub fn with_job_host(mut self, host: Arc<dyn JobHost>) -> Self {
        self.job_host = Some(host);
        self
    }

    /// Starts a copy job.
    pub fn copy(
        &self,
        sources: Vec<Location>,
        destination: Location,
        conflict_policy: ConflictPolicy,
    ) -> OpResult<JobHandle> {
        let cancel = CancelToken::new();
        let (progress_tx, _progress_rx) = crossbeam_channel::bounded(100);
        let job = JobHandle::new(cancel.clone(), progress_tx);

        let backend = self.backend.clone();
        let journal = self.journal.clone();
        let job_clone = job.clone();

        std::thread::spawn(move || {
            let result = copy(
                &*backend,
                sources,
                destination,
                conflict_policy,
                &job_clone,
                journal.as_ref(),
            );
            job_clone.set_state(match result {
                Ok(_) => JobState::Completed,
                Err(_) => JobState::Failed,
            });
        });

        Ok(job)
    }

    /// Starts a move job.
    pub fn move_op(
        &self,
        sources: Vec<Location>,
        destination: Location,
        conflict_policy: ConflictPolicy,
    ) -> OpResult<JobHandle> {
        let cancel = CancelToken::new();
        let (progress_tx, _progress_rx) = crossbeam_channel::bounded(100);
        let job = JobHandle::new(cancel.clone(), progress_tx);

        let backend = self.backend.clone();
        let journal = self.journal.clone();
        let trash = self.trash.clone();
        let job_clone = job.clone();

        std::thread::spawn(move || {
            let result = move_op(
                &*backend,
                sources,
                destination,
                conflict_policy,
                &job_clone,
                journal.as_ref(),
                trash.as_ref(),
            );
            job_clone.set_state(match result {
                Ok(_) => JobState::Completed,
                Err(_) => JobState::Failed,
            });
        });

        Ok(job)
    }

    /// Starts a delete job.
    pub fn delete(&self, sources: Vec<Location>) -> OpResult<JobHandle> {
        let cancel = CancelToken::new();
        let (progress_tx, _progress_rx) = crossbeam_channel::bounded(100);
        let job = JobHandle::new(cancel.clone(), progress_tx);

        let backend = self.backend.clone();
        let journal = self.journal.clone();
        let job_clone = job.clone();

        std::thread::spawn(move || {
            let result = delete(&*backend, sources, &job_clone, journal.as_ref());
            job_clone.set_state(match result {
                Ok(_) => JobState::Completed,
                Err(_) => JobState::Failed,
            });
        });

        Ok(job)
    }

    /// Starts a trash job.
    pub fn trash(&self, sources: Vec<Location>) -> OpResult<JobHandle> {
        let trash = self
            .trash
            .as_ref()
            .ok_or_else(|| OpError::InvalidState("Trash not configured".into()))?;

        let cancel = CancelToken::new();
        let (progress_tx, _progress_rx) = crossbeam_channel::bounded(100);
        let job = JobHandle::new(cancel.clone(), progress_tx);

        let backend = self.backend.clone();
        let journal = self.journal.clone();
        let trash = trash.clone();
        let job_clone = job.clone();

        std::thread::spawn(move || {
            let result = trash_op(&*backend, sources, &job_clone, journal.as_ref(), &trash);
            job_clone.set_state(match result {
                Ok(_) => JobState::Completed,
                Err(_) => JobState::Failed,
            });
        });

        Ok(job)
    }

    /// Starts a rename job.
    pub fn rename(&self, source: Location, new_name: &str) -> OpResult<JobHandle> {
        let cancel = CancelToken::new();
        let (progress_tx, _progress_rx) = crossbeam_channel::bounded(100);
        let job = JobHandle::new(cancel.clone(), progress_tx);

        let backend = self.backend.clone();
        let journal = self.journal.clone();
        let job_clone = job.clone();
        let new_name = new_name.to_string();

        std::thread::spawn(move || {
            let result = rename(&*backend, source, &new_name, &job_clone, journal.as_ref());
            job_clone.set_state(match result {
                Ok(_) => JobState::Completed,
                Err(_) => JobState::Failed,
            });
        });

        Ok(job)
    }

    /// Starts a mkdir job.
    pub fn mkdir(&self, parent: Location, name: &str) -> OpResult<JobHandle> {
        let cancel = CancelToken::new();
        let (progress_tx, _progress_rx) = crossbeam_channel::bounded(100);
        let job = JobHandle::new(cancel.clone(), progress_tx);

        let backend = self.backend.clone();
        let journal = self.journal.clone();
        let job_clone = job.clone();
        let name = name.to_string();

        std::thread::spawn(move || {
            let result = mkdir(&*backend, parent, &name, &job_clone, journal.as_ref());
            job_clone.set_state(match result {
                Ok(_) => JobState::Completed,
                Err(_) => JobState::Failed,
            });
        });

        Ok(job)
    }

    /// Performs an undo of the last operation.
    pub fn undo(&self) -> OpResult<JobHandle> {
        let journal = self
            .journal
            .as_ref()
            .ok_or_else(|| OpError::InvalidState("Journal not configured".into()))?;
        let entry = journal
            .last_undoable()?
            .ok_or_else(|| OpError::InvalidState("Nothing to undo".into()))?;
        let action = create_undo_action(&entry)?;

        let cancel = CancelToken::new();
        let (progress_tx, _progress_rx) = crossbeam_channel::bounded(100);
        let job = JobHandle::new(cancel.clone(), progress_tx);

        let backend = self.backend.clone();
        let journal = self.journal.clone();
        let trash = self.trash.clone();
        let job_clone = job.clone();
        let entry_id = entry.id.clone();

        std::thread::spawn(move || {
            let result = execute_undo(
                &*backend,
                action,
                &job_clone,
                journal.as_ref(),
                trash.as_ref(),
            );
            let ok = result.is_ok();
            job_clone.set_state(if ok {
                JobState::Completed
            } else {
                JobState::Failed
            });
            // Only mark the entry as rolled back when undo actually succeeded;
            // a failed undo leaves it committed so the user can retry.
            if ok && let Some(j) = journal {
                let _ = j.rollback(&entry_id);
            }
        });

        Ok(job)
    }

    /// Performs a redo of the last undone operation.
    pub fn redo(&self, conflict_policy: ConflictPolicy) -> OpResult<JobHandle> {
        let journal = self
            .journal
            .as_ref()
            .ok_or_else(|| OpError::InvalidState("Journal not configured".into()))?;
        let entry = journal
            .last_redoable()?
            .ok_or_else(|| OpError::InvalidState("Nothing to redo".into()))?;
        let action = create_redo_action(&entry)?;

        let cancel = CancelToken::new();
        let (progress_tx, _progress_rx) = crossbeam_channel::bounded(100);
        let job = JobHandle::new(cancel.clone(), progress_tx);

        let backend = self.backend.clone();
        let journal = self.journal.clone();
        let trash = self.trash.clone();
        let job_clone = job.clone();
        let entry_id = entry.id.clone();

        std::thread::spawn(move || {
            let result = execute_redo(
                &*backend,
                action,
                &job_clone,
                journal.as_ref(),
                conflict_policy,
                trash.as_ref(),
            );
            let ok = result.is_ok();
            job_clone.set_state(if ok {
                JobState::Completed
            } else {
                JobState::Failed
            });
            // Only mark the entry as committed again when redo succeeded.
            if ok && let Some(j) = journal {
                let _ = j.commit(&entry_id);
            }
        });

        Ok(job)
    }

    /// Checks if undo is available.
    pub fn can_undo(&self) -> bool {
        self.journal
            .as_ref()
            .map(|j| j.last_undoable().map(|e| e.is_some()).unwrap_or(false))
            .unwrap_or(false)
    }

    /// Checks if redo is available.
    pub fn can_redo(&self) -> bool {
        self.journal
            .as_ref()
            .map(|j| j.last_redoable().map(|e| e.is_some()).unwrap_or(false))
            .unwrap_or(false)
    }

    /// Reconciles journal on startup (marks pending ops as failed).
    pub fn reconcile(&self) -> OpResult<Vec<JournalEntry>> {
        if let Some(ref journal) = self.journal {
            journal.reconcile()
        } else {
            Ok(Vec::new())
        }
    }
}

/// Creates a trash manager for a volume root.
pub fn create_trash(volume_root: &Path) -> OpResult<Trash> {
    Trash::new(volume_root)
}

/// Creates a journal in the given directory.
pub fn create_journal(journal_dir: &Path) -> OpResult<Journal> {
    Journal::new(journal_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_api::BackendId;
    use rfa_fs::DirectFs;
    use std::sync::Arc;
    use tempfile::tempdir;

    fn loc(backend: BackendId, path: &std::path::Path) -> rfa_api::Location {
        rfa_api::Location::new(backend, path)
    }

    fn wait_for_job(job: &JobHandle) -> JobState {
        for _ in 0..200 {
            let state = job.state();
            if matches!(
                state,
                JobState::Completed | JobState::Failed | JobState::Cancelled
            ) {
                return state;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        job.state()
    }

    #[test]
    fn test_operations_engine_copy() {
        let dir = tempdir().unwrap();
        let fs = Arc::new(DirectFs::new(BackendId(1)));
        let journal = Journal::new(dir.path()).unwrap();

        // Create test file
        std::fs::write(dir.path().join("file1.txt"), b"test content").unwrap();

        let engine = OperationsEngine::new(fs).with_journal(journal);

        let source = loc(BackendId(1), &dir.path().join("file1.txt"));
        let dest = loc(BackendId(1), &dir.path().join("copy_test.txt"));

        let job = engine
            .copy(vec![source], dest, ConflictPolicy::Replace)
            .unwrap();
        assert_eq!(wait_for_job(&job), JobState::Completed);
    }

    #[test]
    fn test_operations_engine_undo_redo() {
        let dir = tempdir().unwrap();
        let fs = Arc::new(DirectFs::new(BackendId(1)));
        let journal = Journal::new(dir.path()).unwrap();

        // Create test file
        std::fs::write(dir.path().join("file1.txt"), b"test content").unwrap();

        let engine = OperationsEngine::new(fs).with_journal(journal);

        let source = loc(BackendId(1), &dir.path().join("file1.txt"));
        let dest = loc(BackendId(1), &dir.path().join("undo_test.txt"));

        let job = engine
            .copy(vec![source], dest, ConflictPolicy::Replace)
            .unwrap();
        assert_eq!(wait_for_job(&job), JobState::Completed);
        assert!(engine.can_undo());

        let undo_job = engine.undo().unwrap();
        assert_eq!(wait_for_job(&undo_job), JobState::Completed);
        assert!(engine.can_redo());

        let redo_job = engine.redo(ConflictPolicy::Replace).unwrap();
        assert_eq!(wait_for_job(&redo_job), JobState::Completed);
    }
}
