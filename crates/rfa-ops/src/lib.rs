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
mod jobs;
mod journal;
mod operations;
mod progress;
mod trash;

pub use conflict::{
    ConflictComparison, ConflictPlan, ConflictPolicy, ConflictResolver, compare_entries,
    generate_unique_name, resolve_conflict,
};
pub use error::{ConflictError, JournalError, OpError, OpResult, TrashError};
pub use jobs::{
    IoThrottle, OperationCenter, OperationCenterConfig, OperationErrorDetail, OperationDraft,
    OperationNotifier, OperationNotice, OperationProgress, OperationRecord, OperationSnapshot,
    OperationState, SkippedFile,
};
pub use journal::{
    DestinationMapping, Journal, JournalEntry, OpStatus, OpType, RedoAction, UndoAction,
    create_redo_action, create_undo_action, map_sources_into_directory,
};
pub use operations::{
    JobHandle, JobState, copy, delete, execute_redo, execute_undo, mkdir, move_op, rename, trash_op,
};
pub use progress::{ProgressProcessor, ProgressReporter, ProgressUpdate};
pub use trash::{
    RestoreConflict, Trash, TrashEntry, TrashInfo, TrashPolicy, TrashPolicyHook, TrashPurgeHook,
    TrashUsage,
};

use crossbeam_channel::{Receiver, RecvTimeoutError};
use rfa_api::{CancelToken, FsBackend, JobHost, JobId, Location};
use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// High-level operations engine that coordinates backends, trash, journal and progress.
pub struct OperationsEngine {
    backend: Arc<dyn FsBackend>,
    trash: Option<Trash>,
    journal: Option<Journal>,
    job_host: Option<Arc<dyn JobHost>>,
    operation_center: Option<OperationCenter>,
    next_job_id: AtomicU64,
}

impl OperationsEngine {
    /// Creates a new operations engine.
    pub fn new(backend: Arc<dyn FsBackend>) -> Self {
        Self {
            backend,
            trash: None,
            journal: None,
            job_host: None,
            operation_center: None,
            next_job_id: AtomicU64::new(1),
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

    /// Sets the operation center for job registry and progress tracking.
    pub fn with_operation_center(mut self, center: OperationCenter) -> Self {
        self.operation_center = Some(center);
        self
    }

    /// Spawns a job body, forwarding throttled progress updates to the configured
    /// `JobHost` and Operation Center and transitioning the job handle to a
    /// terminal state when the body finishes. Returns a `JobHandle` the caller
    /// can use to observe/cancel the job.
    fn run_job(
        &self,
        title: &str,
        job: JobHandle,
        progress_rx: Receiver<ProgressUpdate>,
        body: impl FnOnce(&JobHandle) -> OpResult<()> + Send + 'static,
    ) -> OpResult<JobHandle> {
        let job_id = JobId(self.next_job_id.fetch_add(1, Ordering::Relaxed));
        let job_state = job.clone();
        let job_for_caller = job.clone();

        // Register in Operation Center if configured.
        let center = self.operation_center.clone();
        let center_job_id = if let Some(ref c) = center {
            let draft = OperationDraft::new(title)
                .with_kind(title)
                .with_totals(0, 0);
            let cid = c.register(draft);
            job.attach_center_job(cid);
            Some(cid)
        } else {
            None
        };

        // Single progress-forwarding thread for JobHost and/or Operation Center.
        if self.job_host.is_some() || center.is_some() {
            let host = self.job_host.clone();
            let center_for_progress = center.clone();
            let forward_state = job.clone();
            let title_owned = title.to_string();
            if let Some(ref h) = host {
                h.job_started(job_id, &title_owned);
            }
            std::thread::spawn(move || {
                loop {
                    match progress_rx.recv_timeout(Duration::from_millis(200)) {
                        Ok(update) => {
                            if let Some(ref h) = host {
                                h.job_progress(job_id, update.bytes_done, update.bytes_total);
                            }
                            if let (Some(c), Some(cid)) = (&center_for_progress, center_job_id) {
                                let _ = c.update_bytes_progress(
                                    cid,
                                    update.bytes_done,
                                    update.bytes_total,
                                );
                            }
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                        Err(RecvTimeoutError::Timeout) => {
                            if matches!(
                                forward_state.state(),
                                JobState::Completed | JobState::Failed | JobState::Cancelled
                            ) {
                                break;
                            }
                        }
                    }
                }
                if let Some(ref h) = host {
                    h.job_finished(job_id);
                }
            });
        }

        // Bridge center controls (pause/resume/cancel) to the JobHandle and
        // reflect JobHandle pause/resume/bytes back into the center.
        if let (Some(c), Some(cid)) = (center.clone(), center_job_id) {
            let control_job = job.clone();
            std::thread::spawn(move || {
                loop {
                    let cstate = c.state(cid);
                    let hstate = control_job.state();
                    match cstate {
                        Some(OperationState::Paused) if hstate == JobState::Running => {
                            let _ = control_job.pause();
                        }
                        Some(OperationState::Running) if hstate == JobState::Paused => {
                            let _ = control_job.resume();
                        }
                        Some(OperationState::Cancelled)
                            if !matches!(
                                hstate,
                                JobState::Cancelled | JobState::Completed | JobState::Failed
                            ) =>
                        {
                            control_job.cancel();
                        }
                        _ => {}
                    }
                    match hstate {
                        JobState::Paused if cstate == Some(OperationState::Running) => {
                            let _ = c.pause(cid);
                        }
                        JobState::Running if cstate == Some(OperationState::Paused) => {
                            let _ = c.resume(cid);
                        }
                        _ => {}
                    }
                    if matches!(
                        hstate,
                        JobState::Completed | JobState::Failed | JobState::Cancelled
                    ) {
                        break;
                    }
                    if c.state(cid).is_some_and(|s| !s.is_terminal()) {
                        let _ = c.update_bytes_progress(
                            cid,
                            control_job.bytes_processed(),
                            control_job.total_bytes(),
                        );
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            });
        }

        std::thread::spawn(move || {
            // Wait for a concurrency slot when attached to the center.
            if let (Some(c), Some(cid)) = (&center, center_job_id) {
                loop {
                    match c.state(cid) {
                        Some(OperationState::Queued) => {
                            if job_state.is_cancelled() {
                                let _ = c.cancel(cid);
                                job_state.set_state(JobState::Cancelled);
                                return;
                            }
                            match c.try_start(cid) {
                                Ok(true) => break,
                                Ok(false) => {
                                    std::thread::sleep(Duration::from_millis(20));
                                }
                                Err(_) => break,
                            }
                        }
                        Some(OperationState::Running) | Some(OperationState::Paused) => break,
                        Some(OperationState::Cancelled) => {
                            job_state.set_state(JobState::Cancelled);
                            return;
                        }
                        _ => break,
                    }
                }
            }
            let result = body(&job);
            if job_state.is_cancelled() {
                // Cancellation is sticky and takes precedence over the partial
                // operation's Ok/Err result (BUG-5).
                job_state.set_state(JobState::Cancelled);
                if let (Some(c), Some(cid)) = (&center, center_job_id) {
                    let _ = c.cancel(cid);
                    let _ = c.admit_next();
                }
                return;
            }
            match result {
                Ok(()) => {
                    job_state.set_state(JobState::Completed);
                    if let (Some(c), Some(cid)) = (&center, center_job_id) {
                        let _ = c.complete(cid);
                        let _ = c.admit_next();
                    }
                }
                Err(error) => {
                    job_state.set_error(error.to_string());
                    job_state.set_state(JobState::Failed);
                    if let (Some(c), Some(cid)) = (&center, center_job_id) {
                        let _ = c.fail_message(cid, error.to_string());
                        let _ = c.admit_next();
                    }
                }
            }
        });

        Ok(job_for_caller)
    }

    /// Starts a copy job.
    pub fn copy(
        &self,
        sources: Vec<Location>,
        destination: Location,
        conflict_policy: ConflictPolicy,
    ) -> OpResult<JobHandle> {
        let cancel = CancelToken::new();
        let (progress_tx, progress_rx) = crossbeam_channel::bounded(100);
        let job = JobHandle::new(cancel.clone(), progress_tx);

        let backend = self.backend.clone();
        let journal = self.journal.clone();

        self.run_job("Copy", job, progress_rx, move |job| {
            copy(
                &*backend,
                sources,
                destination,
                conflict_policy,
                job,
                journal.as_ref(),
            )?;
            Ok(())
        })
    }

    /// Starts a move job.
    pub fn move_op(
        &self,
        sources: Vec<Location>,
        destination: Location,
        conflict_policy: ConflictPolicy,
    ) -> OpResult<JobHandle> {
        let cancel = CancelToken::new();
        let (progress_tx, progress_rx) = crossbeam_channel::bounded(100);
        let job = JobHandle::new(cancel.clone(), progress_tx);

        let backend = self.backend.clone();
        let journal = self.journal.clone();
        let trash = self.trash.clone();

        self.run_job("Move", job, progress_rx, move |job| {
            move_op(
                &*backend,
                sources,
                destination,
                conflict_policy,
                job,
                journal.as_ref(),
                trash.as_ref(),
            )?;
            Ok(())
        })
    }

    /// Starts a delete job.
    pub fn delete(&self, sources: Vec<Location>) -> OpResult<JobHandle> {
        let cancel = CancelToken::new();
        let (progress_tx, progress_rx) = crossbeam_channel::bounded(100);
        let job = JobHandle::new(cancel.clone(), progress_tx);

        let backend = self.backend.clone();
        let journal = self.journal.clone();

        self.run_job("Delete", job, progress_rx, move |job| {
            delete(&*backend, sources, job, journal.as_ref())?;
            Ok(())
        })
    }

    /// Starts a trash job.
    pub fn trash(&self, sources: Vec<Location>) -> OpResult<JobHandle> {
        let trash = self
            .trash
            .as_ref()
            .ok_or_else(|| OpError::InvalidState("Trash not configured".into()))?;

        let cancel = CancelToken::new();
        let (progress_tx, progress_rx) = crossbeam_channel::bounded(100);
        let job = JobHandle::new(cancel.clone(), progress_tx);

        let backend = self.backend.clone();
        let journal = self.journal.clone();
        let trash = trash.clone();

        self.run_job("Trash", job, progress_rx, move |job| {
            trash_op(&*backend, sources, job, journal.as_ref(), &trash)?;
            Ok(())
        })
    }

    /// Starts a rename job.
    pub fn rename(&self, source: Location, new_name: &str) -> OpResult<JobHandle> {
        let cancel = CancelToken::new();
        let (progress_tx, progress_rx) = crossbeam_channel::bounded(100);
        let job = JobHandle::new(cancel.clone(), progress_tx);

        let backend = self.backend.clone();
        let journal = self.journal.clone();
        let new_name = new_name.to_string();

        self.run_job("Rename", job, progress_rx, move |job| {
            rename(&*backend, source, &new_name, job, journal.as_ref())?;
            Ok(())
        })
    }

    /// Starts a mkdir job.
    pub fn mkdir(&self, parent: Location, name: &str) -> OpResult<JobHandle> {
        let cancel = CancelToken::new();
        let (progress_tx, progress_rx) = crossbeam_channel::bounded(100);
        let job = JobHandle::new(cancel.clone(), progress_tx);

        let backend = self.backend.clone();
        let journal = self.journal.clone();
        let name = name.to_string();

        self.run_job("Mkdir", job, progress_rx, move |job| {
            let _ = mkdir(&*backend, parent, &name, job, journal.as_ref())?;
            Ok(())
        })
    }

    /// Performs an undo of the last operation.
    pub fn undo(&self) -> OpResult<JobHandle> {
        let journal_opt = self
            .journal
            .clone()
            .ok_or_else(|| OpError::InvalidState("Journal not configured".into()))?;
        let entry = journal_opt
            .last_undoable()?
            .ok_or_else(|| OpError::InvalidState("Nothing to undo".into()))?;
        let action = create_undo_action(&entry)?;
        let entry_id = entry.id.clone();

        let cancel = CancelToken::new();
        let (progress_tx, progress_rx) = crossbeam_channel::bounded(100);
        let job = JobHandle::new(cancel.clone(), progress_tx);

        let backend = self.backend.clone();
        let trash = self.trash.clone();

        self.run_job("Undo", job, progress_rx, move |job| {
            let result = execute_undo(&*backend, action, job, Some(&journal_opt), trash.as_ref());
            let ok = result.is_ok();
            result?;
            // Only mark the entry as rolled back when undo actually succeeded;
            // a failed undo leaves it committed so the user can retry.
            if ok {
                let _ = journal_opt.rollback(&entry_id);
            }
            Ok(())
        })
    }

    /// Performs a redo of the last undone operation.
    pub fn redo(&self, conflict_policy: ConflictPolicy) -> OpResult<JobHandle> {
        let journal_opt = self
            .journal
            .clone()
            .ok_or_else(|| OpError::InvalidState("Journal not configured".into()))?;
        let entry = journal_opt
            .last_redoable()?
            .ok_or_else(|| OpError::InvalidState("Nothing to redo".into()))?;
        let action = create_redo_action(&entry)?;
        let entry_id = entry.id.clone();

        let cancel = CancelToken::new();
        let (progress_tx, progress_rx) = crossbeam_channel::bounded(100);
        let job = JobHandle::new(cancel.clone(), progress_tx);

        let backend = self.backend.clone();
        let trash = self.trash.clone();

        self.run_job("Redo", job, progress_rx, move |job| {
            match action {
                RedoAction::Copy {
                    sources,
                    destination,
                    conflict_policy: policy_name,
                } => {
                    let policy = ConflictPolicy::from_str(&policy_name).unwrap_or(conflict_policy);
                    let locs: Vec<Location> = sources
                        .into_iter()
                        .map(|p| Location::new(rfa_api::BackendId(1), p.into_os_string()))
                        .collect();
                    let dest_loc =
                        Location::new(rfa_api::BackendId(1), destination.into_os_string());
                    let (_, dest_path, backup_path) =
                        operations::copy_for_redo(&*backend, locs, dest_loc, policy, job)?;
                    journal_opt.record_copy_outcome(&entry_id, dest_path, backup_path)?;
                    journal_opt.commit(&entry_id)?;
                    Ok(())
                }
                other => {
                    let result = execute_redo(
                        &*backend,
                        other,
                        job,
                        Some(&journal_opt),
                        conflict_policy,
                        trash.as_ref(),
                    );
                    let ok = result.is_ok();
                    result?;
                    // Only mark the entry as committed again when redo succeeded.
                    if ok {
                        let _ = journal_opt.commit(&entry_id);
                    }
                    Ok(())
                }
            }
        })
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
