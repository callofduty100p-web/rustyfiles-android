//! Core file operations: copy, move, delete, rename, mkdir.

use crate::conflict::{ConflictPolicy, ConflictResolver};
use crate::error::{OpError, OpResult};
use crate::journal::{Journal, JournalEntry, OpType, RedoAction, UndoAction};
use crate::progress::ProgressUpdate;
use crate::trash::Trash;
use crossbeam_channel::Sender;
use rfa_api::{CancelToken, FsBackend, FsError, Kind, Location};
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};
use std::time::{Duration, Instant};

/// Buffer size for copy operations (32 KiB).
const COPY_BUFFER_SIZE: usize = 32 * 1024;

/// Job state for pause/resume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobState {
    Running,
    Paused,
    Cancelled,
    Completed,
    Failed,
}

/// Progress event throttle (100ms = 10 events/sec).
const PROGRESS_THROTTLE_MS: u64 = 100;

/// Job handle for external control.
#[derive(Clone)]
pub struct JobHandle {
    state: Arc<Mutex<JobState>>,
    cancel_token: CancelToken,
    progress_tx: Sender<ProgressUpdate>,
    bytes_processed: Arc<AtomicU64>,
    total_bytes: Arc<AtomicU64>,
    last_progress: Arc<Mutex<Instant>>,
    error: Arc<Mutex<Option<String>>>,
    center_job_id: Arc<Mutex<Option<rfa_api::JobId>>>,
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl JobHandle {
    pub fn new(cancel_token: CancelToken, progress_tx: Sender<ProgressUpdate>) -> Self {
        Self {
            state: Arc::new(Mutex::new(JobState::Running)),
            cancel_token,
            progress_tx,
            bytes_processed: Arc::new(AtomicU64::new(0)),
            total_bytes: Arc::new(AtomicU64::new(0)),
            last_progress: Arc::new(Mutex::new(Instant::now())),
            error: Arc::new(Mutex::new(None)),
            center_job_id: Arc::new(Mutex::new(None)),
        }
    }

    /// Associates this handle with an Operation Center job id (additive bridge
    /// used by `OperationsEngine::with_operation_center`).
    pub fn attach_center_job(&self, id: rfa_api::JobId) {
        *lock_unpoisoned(&self.center_job_id) = Some(id);
    }

    /// Returns the Operation Center job id when the engine registered this job.
    pub fn center_job_id(&self) -> Option<rfa_api::JobId> {
        *lock_unpoisoned(&self.center_job_id)
    }

    pub fn pause(&self) -> OpResult<()> {
        let mut state = lock_unpoisoned(&self.state);
        if *state == JobState::Running {
            *state = JobState::Paused;
            Ok(())
        } else {
            Err(OpError::InvalidState(format!(
                "Cannot pause from state: {:?}",
                *state
            )))
        }
    }

    pub fn resume(&self) -> OpResult<()> {
        let mut state = lock_unpoisoned(&self.state);
        if *state == JobState::Paused {
            *state = JobState::Running;
            Ok(())
        } else {
            Err(OpError::InvalidState(format!(
                "Cannot resume from state: {:?}",
                *state
            )))
        }
    }

    pub fn cancel(&self) {
        self.cancel_token.cancel();
        let mut state = lock_unpoisoned(&self.state);
        // Cancelling a finished job is a no-op: do not erase its terminal state.
        if !matches!(*state, JobState::Completed | JobState::Failed) {
            *state = JobState::Cancelled;
        }
    }

    pub fn state(&self) -> JobState {
        *lock_unpoisoned(&self.state)
    }

    /// Transitions to a terminal state. `Cancelled` is sticky: a job thread
    /// finishing after cancellation must not overwrite it with Completed/Failed
    /// (BUG-5).
    pub fn set_state(&self, new_state: JobState) {
        let mut state = lock_unpoisoned(&self.state);
        if *state == JobState::Cancelled && new_state != JobState::Cancelled {
            return;
        }
        *state = new_state;
    }

    /// Records the failure message before transitioning to `Failed`, so
    /// callers that observe `Failed` can always read the cause (BUG-5).
    pub fn set_error(&self, message: impl Into<String>) {
        *lock_unpoisoned(&self.error) = Some(message.into());
    }

    /// The failure message, if the job failed.
    pub fn error(&self) -> Option<String> {
        lock_unpoisoned(&self.error).clone()
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel_token.is_cancelled()
    }

    pub fn set_total_bytes(&self, total: u64) {
        self.total_bytes.store(total, Ordering::Relaxed);
    }

    pub fn add_bytes_processed(&self, bytes: u64) {
        let new_val = self.bytes_processed.fetch_add(bytes, Ordering::Relaxed) + bytes;
        let mut last_progress = lock_unpoisoned(&self.last_progress);
        if last_progress.elapsed() < Duration::from_millis(PROGRESS_THROTTLE_MS) {
            return;
        }
        *last_progress = Instant::now();
        let total = self.total_bytes.load(Ordering::Relaxed);
        let _ = self.progress_tx.try_send(ProgressUpdate {
            bytes_done: new_val,
            bytes_total: total,
        });
    }

    pub fn bytes_processed(&self) -> u64 {
        self.bytes_processed.load(Ordering::Relaxed)
    }

    pub fn total_bytes(&self) -> u64 {
        self.total_bytes.load(Ordering::Relaxed)
    }

    pub fn wait_while_paused(&self) {
        loop {
            if self.is_cancelled() {
                return;
            }
            let state = *lock_unpoisoned(&self.state);
            if state != JobState::Paused {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Builds a child location from parent and name.
fn child_location(parent: &Location, name: &std::ffi::OsStr) -> Result<Location, FsError> {
    crate::conflict::validate_name(name)?;
    let mut path: PathBuf = PathBuf::from(&parent.path);
    path.push(name);
    Ok(Location::new(parent.backend, path.into_os_string()))
}

/// Checks if two paths are on the same volume.
pub fn same_volume(path1: &Path, path2: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // A destination usually does not exist yet (rename target), so fall
        // back to its parent directory's device id.
        let meta1 = fs::metadata(path1)
            .ok()
            .or_else(|| path1.parent().and_then(|p| fs::metadata(p).ok()));
        let meta2 = fs::metadata(path2)
            .ok()
            .or_else(|| path2.parent().and_then(|p| fs::metadata(p).ok()));
        if let (Some(m1), Some(m2)) = (meta1, meta2) {
            return m1.dev() == m2.dev();
        }
        false
    }
    #[cfg(windows)]
    {
        // On Windows, compare drive letters as a simple approximation
        let p1 = path1.to_string_lossy();
        let p2 = path2.to_string_lossy();
        if p1.len() >= 2 && p2.len() >= 2 {
            return p1[..2].eq_ignore_ascii_case(&p2[..2]);
        }
        false
    }
}

/// Calculates total size of sources for progress reporting.
fn calculate_total_size(backend: &dyn FsBackend, sources: &[Location]) -> OpResult<u64> {
    let mut total = 0u64;
    for source in sources {
        let meta = backend.stat(source)?;
        // For directories, we'd need to walk - approximate with the directory size for now.
        total += meta.size;
    }
    Ok(total)
}

/// Finalizes a journal entry based on the operation result (commit or mark failed).
fn finish_journal<T>(
    journal: Option<&Journal>,
    entry_id: Option<String>,
    result: OpResult<T>,
) -> OpResult<T> {
    if let (Some(j), Some(id)) = (journal, entry_id) {
        match &result {
            Ok(_) => j.commit(&id)?,
            Err(err) => {
                let _ = j.fail(&id, err.to_string());
            }
        }
    }
    result
}

/// Removes a file entry that may hold a partial copy, ignoring "not found".
fn remove_partial(backend: &dyn FsBackend, location: &Location) {
    if matches!(backend.stat(location), Ok(meta) if meta.kind != Kind::Dir) {
        let _ = backend.remove(location);
    }
}

/// Recursively removes a directory tree through the backend.
fn remove_tree(backend: &dyn FsBackend, location: &Location) -> OpResult<()> {
    struct CollectSink {
        entries: Vec<(String, Kind)>,
    }
    impl rfa_api::ListingSink for CollectSink {
        fn batch(&mut self, raw: &[rfa_api::RawEntry<'_>]) {
            for entry in raw {
                self.entries
                    .push((entry.name.to_string_lossy().into_owned(), entry.kind));
            }
        }
        fn metadata(&mut self, _index: u32, _meta: &rfa_api::Meta) {}
    }

    let cancel = CancelToken::new();
    let mut sink = CollectSink {
        entries: Vec::new(),
    };
    backend.list(location, &mut sink, &cancel)?;
    for (name, kind) in sink.entries {
        let child = child_location(location, std::ffi::OsStr::new(&name))?;
        if kind == Kind::Dir {
            remove_tree(backend, &child)?;
        } else {
            backend.remove(&child)?;
        }
    }
    backend.remove(location)?;
    Ok(())
}

/// Result of a copy step. `dest` is `None` when conflict policy `Skip`
/// skipped the entry and no bytes were copied. `replaced` holds the sibling
/// staging location of a pre-existing destination that was swapped out, so the
/// caller can either retain the original for undo or remove it.
struct CopyOutcome {
    dest: Option<Location>,
    bytes: u64,
    replaced: Option<Location>,
}

/// Builds a same-directory staging location for a replaced original. The short
/// hidden name avoids exceeding filename limits for long destination names and
/// stays on the destination backend/volume so undo is a rename.
fn replacement_backup_location(dest: &Location) -> Location {
    let dest_path = PathBuf::from(&dest.path);
    let parent = dest_path.parent().unwrap_or(Path::new(""));
    let backup_name = format!(".rfa-backup-{}", uuid::Uuid::new_v4());
    Location::new(dest.backend, parent.join(backup_name).into_os_string())
}

/// Best-effort removal of a staging backup (directory or file).
fn remove_backup(backend: &dyn FsBackend, location: &Location) {
    match backend.stat(location) {
        Ok(meta) if meta.kind == Kind::Dir => {
            let _ = remove_tree(backend, location);
        }
        Ok(_) => {
            let _ = backend.remove(location);
        }
        Err(_) => {}
    }
}

/// Replaces `destination` (if present) with the retained original at `backup`.
fn restore_backup(
    backend: &dyn FsBackend,
    destination: &Location,
    backup: &Location,
) -> OpResult<()> {
    if backend.stat(backup).is_err() {
        return Err(OpError::InvalidState(
            "replaced original backup is missing".into(),
        ));
    }
    if let Ok(meta) = backend.stat(destination) {
        if meta.kind == Kind::Dir {
            remove_tree(backend, destination)?;
        } else {
            backend.remove(destination)?;
        }
    }
    backend.rename(backup, destination)?;
    Ok(())
}

/// Copies a single file with progress and cancellation.
///
/// The destination is only overwritten (after policy resolution) once the copy
/// has completed and the written size matches the source; on cancellation or
/// failure the partial destination is removed. With `ConflictPolicy::Replace`
/// an existing destination is preserved until the new data is complete.
fn copy_file(
    backend: &dyn FsBackend,
    source: &Location,
    dest: &Location,
    job: &JobHandle,
    conflict_policy: ConflictPolicy,
) -> OpResult<CopyOutcome> {
    // Open the source after policy resolution but before touching the
    // destination; Replace stages the new data so the destination is never
    // removed up front.
    let dest_path = PathBuf::from(&dest.path);
    let dest_meta = backend.stat(dest);
    let dest_exists = dest_meta.is_ok();
    let dest_is_dir = dest_meta.as_ref().is_ok_and(|meta| meta.kind == Kind::Dir);

    // Copying a path onto itself with Replace must not delete the source.
    if dest_exists
        && source.backend == dest.backend
        && source.path == dest.path
        && conflict_policy == ConflictPolicy::Replace
    {
        return Ok(CopyOutcome {
            dest: Some(dest.clone()),
            bytes: 0,
            replaced: None,
        });
    }

    let resolved = if dest_exists {
        match conflict_policy {
            ConflictPolicy::Replace => Some(dest.clone()),
            ConflictPolicy::Skip => None,
            ConflictPolicy::KeepBoth => {
                let unique = crate::conflict::generate_unique_name(&dest_path);
                Some(Location::new(dest.backend, unique.into_os_string()))
            }
            ConflictPolicy::Ask => {
                if dest_is_dir {
                    return Err(OpError::Conflict(
                        crate::error::ConflictError::CannotReplaceDirWithFile { path: dest_path },
                    ));
                }
                return Err(OpError::Conflict(crate::error::ConflictError::FileExists {
                    path: dest_path,
                }));
            }
        }
    } else {
        Some(dest.clone())
    };

    let Some(final_dest) = resolved else {
        return Ok(CopyOutcome {
            dest: None,
            bytes: 0,
            replaced: None,
        }); // Skipped
    };
    let replacing = dest_exists && conflict_policy == ConflictPolicy::Replace;

    let source_meta = backend.stat(source)?;
    let source_size = source_meta.size;
    let mut reader = backend.open_read(source)?;

    // For Replace, stage the new data in a sibling temp file and rename it over
    // the destination only after the copy is complete and verified.
    let staging_path = if replacing {
        let base = dest_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file");
        let parent = dest_path.parent().unwrap_or(Path::new(""));
        let candidate = parent.join(format!(".{}.rfa-tmp", base));
        if candidate.exists() {
            // Avoid clobbering a leftover staging file from a crashed run.
            Some(crate::conflict::generate_unique_name(&candidate))
        } else {
            Some(candidate)
        }
    } else {
        None
    };
    let write_dest = match &staging_path {
        Some(path) => Location::new(dest.backend, path.clone().into_os_string()),
        None => final_dest.clone(),
    };

    let mut writer = match backend.create(&write_dest, Kind::File) {
        Ok(writer) => writer,
        Err(err) => {
            remove_partial(backend, &write_dest);
            return Err(err.into());
        }
    };

    let mut buffer = [0u8; COPY_BUFFER_SIZE];
    let mut offset = 0u64;
    let mut total_copied = 0u64;

    loop {
        job.wait_while_paused();
        if job.is_cancelled() {
            drop(writer);
            if staging_path.is_some() {
                remove_partial(backend, &write_dest);
            } else {
                let _ = backend.remove(&write_dest);
            }
            return Err(OpError::Cancelled);
        }

        let read = match reader.read_at(offset, &mut buffer) {
            Ok(read) => read,
            Err(err) => {
                drop(writer);
                let _ = backend.remove(&write_dest);
                return Err(err.into());
            }
        };
        if read == 0 {
            break;
        }

        let mut written = 0;
        while written < read {
            job.wait_while_paused();
            if job.is_cancelled() {
                drop(writer);
                if staging_path.is_some() {
                    remove_partial(backend, &write_dest);
                } else {
                    let _ = backend.remove(&write_dest);
                }
                return Err(OpError::Cancelled);
            }
            let write_result = writer.write_at(offset + written as u64, &buffer[written..read]);
            let n = match write_result {
                Ok(n) => n,
                Err(err) => {
                    drop(writer);
                    let _ = backend.remove(&write_dest);
                    return Err(err.into());
                }
            };
            if n == 0 {
                drop(writer);
                let _ = backend.remove(&write_dest);
                return Err(OpError::Io {
                    code: -1,
                    context: "write_at made no progress".into(),
                });
            }
            written += n;
        }

        offset += read as u64;
        total_copied += read as u64;
        job.add_bytes_processed(read as u64);
    }

    let flush_result = writer.flush();
    if let Err(err) = flush_result {
        drop(writer);
        let _ = backend.remove(&write_dest);
        return Err(err.into());
    }
    if let Err(err) = writer.finish() {
        let _ = backend.remove(&write_dest);
        return Err(err.into());
    }

    // Verify the written size matches the source before committing the result.
    if total_copied != source_size {
        let _ = backend.remove(&write_dest);
        return Err(OpError::CrossVolumeVerificationFailed(format!(
            "copied {} bytes but source is {} bytes",
            total_copied, source_size
        )));
    }

    let mut replaced = None;
    if staging_path.is_some() {
        // Swap the completed copy into place while keeping the old destination
        // in a sibling backup so a failed swap can roll back and Copy-with-
        // Replace undo can restore the original (DL-2). The backup stays on
        // the same backend/volume so undo is a single rename.
        let backup_loc = replacement_backup_location(&final_dest);
        if let Err(err) = backend.rename(&final_dest, &backup_loc) {
            let _ = backend.remove(&write_dest);
            return Err(err.into());
        }
        if let Err(err) = backend.rename(&write_dest, &final_dest) {
            let _ = backend.rename(&backup_loc, &final_dest);
            let _ = backend.remove(&write_dest);
            return Err(err.into());
        }
        replaced = Some(backup_loc);
    }

    Ok(CopyOutcome {
        dest: Some(final_dest),
        bytes: total_copied,
        replaced,
    })
}

/// Copies a source directory's children into `final_dest` (which must be created).
fn copy_dir_contents(
    backend: &dyn FsBackend,
    source: &Location,
    final_dest: &Location,
    job: &JobHandle,
    conflict_policy: ConflictPolicy,
    conflict_resolver: &mut ConflictResolver,
) -> OpResult<u64> {
    let mut total_copied = 0u64;
    backend.create(final_dest, Kind::Dir)?;

    // List source directory
    struct CollectSink {
        entries: Vec<(String, Kind)>,
    }
    impl rfa_api::ListingSink for CollectSink {
        fn batch(&mut self, raw: &[rfa_api::RawEntry<'_>]) {
            for entry in raw {
                self.entries
                    .push((entry.name.to_string_lossy().into_owned(), entry.kind));
            }
        }
        fn metadata(&mut self, _index: u32, _meta: &rfa_api::Meta) {}
    }

    let mut sink = CollectSink {
        entries: Vec::new(),
    };
    backend.list(source, &mut sink, &job.cancel_token)?;

    // Copy each entry
    for (name, kind) in sink.entries {
        job.wait_while_paused();
        if job.is_cancelled() {
            return Err(OpError::Cancelled);
        }

        let child_source = child_location(source, std::ffi::OsStr::new(&name))?;
        let child_dest = child_location(final_dest, std::ffi::OsStr::new(&name))?;

        match kind {
            Kind::File => {
                let outcome = copy_file(backend, &child_source, &child_dest, job, conflict_policy)?;
                total_copied += outcome.bytes;
            }
            Kind::Dir => {
                let outcome = copy_dir(
                    backend,
                    &child_source,
                    &child_dest,
                    job,
                    conflict_policy,
                    conflict_resolver,
                )?;
                total_copied += outcome.bytes;
            }
            _ => {} // Skip symlinks, etc.
        }
    }

    Ok(total_copied)
}

/// Recursively copies a directory.
fn copy_dir(
    backend: &dyn FsBackend,
    source: &Location,
    dest: &Location,
    job: &JobHandle,
    conflict_policy: ConflictPolicy,
    conflict_resolver: &mut ConflictResolver,
) -> OpResult<CopyOutcome> {
    let source_path = PathBuf::from(&source.path);
    let dest_path = PathBuf::from(&dest.path);
    let dest_meta = backend.stat(dest);
    let dest_exists = dest_meta.is_ok();

    // Copying a directory onto itself with Replace must not delete the source.
    if dest_exists
        && source.backend == dest.backend
        && source.path == dest.path
        && conflict_policy == ConflictPolicy::Replace
    {
        return Ok(CopyOutcome {
            dest: Some(dest.clone()),
            bytes: 0,
            replaced: None,
        });
    }

    // Copying a directory into its own descendant would recurse forever.
    if dest_path != source_path && dest_path.starts_with(&source_path) {
        return Err(OpError::InvalidState(
            "cannot copy a directory into itself".into(),
        ));
    }

    if !dest_exists {
        let bytes = copy_dir_contents(
            backend,
            source,
            dest,
            job,
            conflict_policy,
            conflict_resolver,
        )?;
        return Ok(CopyOutcome {
            dest: Some(dest.clone()),
            bytes,
            replaced: None,
        });
    }

    if conflict_policy == ConflictPolicy::Replace {
        // Stage the new tree next to the destination, then swap it in only after
        // the complete copy succeeds; the old destination stays intact on failure.
        let parent = dest_path.parent().unwrap_or(Path::new(""));
        let base = dest_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("dir");
        let staging_candidate = parent.join(format!(".{}.rfa-tmp", base));
        let staging_path = if staging_candidate.exists() {
            crate::conflict::generate_unique_name(&staging_candidate)
        } else {
            staging_candidate
        };
        let staging_loc = Location::new(dest.backend, staging_path.into_os_string());

        let copied = match copy_dir_contents(
            backend,
            source,
            &staging_loc,
            job,
            conflict_policy,
            conflict_resolver,
        ) {
            Ok(copied) => copied,
            Err(err) => {
                let _ = remove_tree(backend, &staging_loc);
                return Err(err);
            }
        };

        let backup_loc = replacement_backup_location(dest);
        if let Err(err) = backend.rename(dest, &backup_loc) {
            let _ = remove_tree(backend, &staging_loc);
            return Err(err.into());
        }
        if let Err(err) = backend.rename(&staging_loc, dest) {
            let _ = backend.rename(&backup_loc, dest);
            let _ = remove_tree(backend, &staging_loc);
            return Err(err.into());
        }
        return Ok(CopyOutcome {
            dest: Some(dest.clone()),
            bytes: copied,
            replaced: Some(backup_loc),
        });
    }

    let resolved = conflict_resolver.resolve(&dest_path, true)?;
    match resolved {
        Some(path) => {
            let final_dest = Location::new(dest.backend, path.into_os_string());
            let bytes = copy_dir_contents(
                backend,
                source,
                &final_dest,
                job,
                conflict_policy,
                conflict_resolver,
            )?;
            Ok(CopyOutcome {
                dest: Some(final_dest),
                bytes,
                replaced: None,
            })
        }
        None => Ok(CopyOutcome {
            dest: None,
            bytes: 0,
            replaced: None,
        }), // Skipped
    }
}

/// Aggregated result of copying one or more sources to a destination.
struct CopyReport {
    bytes: u64,
    destination: Option<Location>,
    replaced_backup: Option<Location>,
}

fn record_outcome(
    backend: &dyn FsBackend,
    dest_preexisting: bool,
    report: &mut CopyReport,
    outcome: CopyOutcome,
) {
    report.bytes += outcome.bytes;
    if let Some(dest) = outcome.dest {
        report.destination = Some(dest);
    }
    if let Some(backup) = outcome.replaced {
        if dest_preexisting && report.replaced_backup.is_none() {
            // Keep the first backup: it is the destination that existed before
            // this copy operation, which undo must restore.
            report.replaced_backup = Some(backup);
        } else {
            remove_backup(backend, &backup);
        }
    }
}

/// Copies sources to `destination`, retaining a replaced original only when
/// `retain_replaced_backup` is set. On failure after a replacement, the
/// retained original is restored before returning the error.
fn copy_sources(
    backend: &dyn FsBackend,
    sources: Vec<Location>,
    destination: &Location,
    conflict_policy: ConflictPolicy,
    job: &JobHandle,
    retain_replaced_backup: bool,
) -> OpResult<CopyReport> {
    let mut conflict_resolver = ConflictResolver::new(conflict_policy);
    let dest_preexisting = retain_replaced_backup
        && conflict_policy == ConflictPolicy::Replace
        && backend.stat(destination).is_ok();
    let mut report = CopyReport {
        bytes: 0,
        destination: None,
        replaced_backup: None,
    };

    let result = (|| -> OpResult<()> {
        for source in sources {
            job.wait_while_paused();
            if job.is_cancelled() {
                return Err(OpError::Cancelled);
            }

            let meta = backend.stat(&source)?;
            match meta.kind {
                Kind::File => {
                    let outcome = copy_file(backend, &source, destination, job, conflict_policy)?;
                    record_outcome(backend, dest_preexisting, &mut report, outcome);
                }
                Kind::Dir => {
                    let outcome = copy_dir(
                        backend,
                        &source,
                        destination,
                        job,
                        conflict_policy,
                        &mut conflict_resolver,
                    )?;
                    record_outcome(backend, dest_preexisting, &mut report, outcome);
                }
                _ => {}
            }
        }
        Ok(())
    })();

    match result {
        Ok(()) => Ok(report),
        Err(err) => {
            if let Some(backup) = report.replaced_backup.take() {
                let _ = restore_backup(backend, destination, &backup);
            }
            Err(err)
        }
    }
}

/// Main copy operation.
pub fn copy(
    backend: &dyn FsBackend,
    sources: Vec<Location>,
    destination: Location,
    conflict_policy: ConflictPolicy,
    job: &JobHandle,
    journal: Option<&Journal>,
) -> OpResult<u64> {
    // Calculate total size for progress
    let total_size = calculate_total_size(backend, &sources)?;
    job.set_total_bytes(total_size);

    // Create journal entry if journal provided
    let journal_entry = journal.map(|_j| {
        let mut entry = JournalEntry::new(
            OpType::Copy,
            sources.iter().map(|s| PathBuf::from(&s.path)).collect(),
            Some(PathBuf::from(&destination.path)),
        );
        entry.conflict_policy = Some(format!("{:?}", conflict_policy));
        entry.total_bytes = total_size;
        entry
    });

    let entry_id = if let (Some(j), Some(e)) = (journal, &journal_entry) {
        Some(j.add(e.clone())?)
    } else {
        None
    };

    let report = match copy_sources(
        backend,
        sources,
        &destination,
        conflict_policy,
        job,
        journal.is_some(),
    ) {
        Ok(report) => report,
        Err(err) => {
            if let (Some(j), Some(id)) = (journal, entry_id.as_deref()) {
                let _ = j.fail(id, err.to_string());
            }
            return Err(err);
        }
    };

    if let (Some(j), Some(id)) = (journal, entry_id.as_deref()) {
        let dest_path = report.destination.as_ref().map(|l| PathBuf::from(&l.path));
        let backup_path = report
            .replaced_backup
            .as_ref()
            .map(|l| PathBuf::from(&l.path));
        let journal_result = j
            .record_copy_outcome(id, dest_path, backup_path)
            .and_then(|()| j.commit(id));
        if let Err(err) = journal_result {
            if let Some(backup) = report.replaced_backup.as_ref() {
                let _ = restore_backup(backend, &destination, backup);
            }
            let _ = j.fail(id, err.to_string());
            return Err(err);
        }
    }

    Ok(report.bytes)
}

/// Re-applies a Copy redo while retaining a replaced original so the same
/// journal entry can be undone again. Returns `(bytes, resolved destination,
/// replaced backup)`.
pub(crate) fn copy_for_redo(
    backend: &dyn FsBackend,
    sources: Vec<Location>,
    destination: Location,
    conflict_policy: ConflictPolicy,
    job: &JobHandle,
) -> OpResult<(u64, Option<PathBuf>, Option<PathBuf>)> {
    let report = copy_sources(backend, sources, &destination, conflict_policy, job, true)?;
    Ok((
        report.bytes,
        report.destination.map(|l| PathBuf::from(&l.path)),
        report.replaced_backup.map(|l| PathBuf::from(&l.path)),
    ))
}

/// Move operation (same volume = rename, cross volume = copy + delete).
pub fn move_op(
    backend: &dyn FsBackend,
    sources: Vec<Location>,
    destination: Location,
    conflict_policy: ConflictPolicy,
    job: &JobHandle,
    journal: Option<&Journal>,
    _trash: Option<&Trash>,
) -> OpResult<u64> {
    let mut total_moved = 0u64;
    let mut conflict_resolver = ConflictResolver::new(conflict_policy);

    // For each source, determine if same-volume or cross-volume
    for source in sources {
        job.wait_while_paused();
        if job.is_cancelled() {
            return Err(OpError::Cancelled);
        }

        let source_path = PathBuf::from(&source.path);
        let dest_path = PathBuf::from(&destination.path);
        let same_vol =
            source.backend == destination.backend && same_volume(&source_path, &dest_path);

        if same_vol {
            // Same volume: use rename
            let meta = backend.stat(&source)?;
            let dest_meta = backend.stat(&destination);
            let dest_exists = dest_meta.is_ok();
            let dest_is_file = dest_meta.as_ref().is_ok_and(|meta| meta.kind == Kind::File);
            let source_is_dir = meta.kind == Kind::Dir;
            // On Unix an atomic rename replaces an existing file, so avoid the
            // destructive pre-remove; on Windows remove the target first.
            let replace_file_in_place = dest_exists
                && conflict_policy == ConflictPolicy::Replace
                && dest_is_file
                && !source_is_dir;
            // Replacing an existing directory moves it aside first and restores
            // it if the source move fails, so a failed move loses nothing.
            let replace_dir_with_backup =
                dest_exists && conflict_policy == ConflictPolicy::Replace && !replace_file_in_place;

            let final_dest = if replace_file_in_place || replace_dir_with_backup {
                destination.clone()
            } else if dest_exists {
                let resolved = conflict_resolver.resolve(&dest_path, source_is_dir)?;
                match resolved {
                    Some(p) => Location::new(destination.backend, p.into_os_string()),
                    None => continue, // Skipped
                }
            } else {
                destination.clone()
            };

            // Journal entry
            let journal_entry = journal.map(|_j| {
                let mut entry = JournalEntry::new(
                    OpType::Move,
                    vec![source_path.clone()],
                    Some(PathBuf::from(&final_dest.path)),
                );
                entry.conflict_policy = Some(format!("{:?}", conflict_policy));
                entry
            });

            let entry_id = if let (Some(j), Some(e)) = (journal, &journal_entry) {
                Some(j.add(e.clone())?)
            } else {
                None
            };

            let result = (|| -> OpResult<u64> {
                #[cfg(windows)]
                if replace_file_in_place {
                    backend.remove(&final_dest)?;
                }
                if replace_dir_with_backup {
                    let backup_path =
                        crate::conflict::generate_unique_name(Path::new(&final_dest.path));
                    let backup_loc =
                        Location::new(destination.backend, backup_path.into_os_string());
                    backend.rename(&final_dest, &backup_loc)?;
                    if let Err(err) = backend.rename(&source, &final_dest) {
                        let _ = backend.rename(&backup_loc, &final_dest);
                        return Err(err.into());
                    }
                    let dest_is_dir = dest_meta.as_ref().is_ok_and(|m| m.kind == Kind::Dir);
                    if dest_is_dir {
                        let _ = remove_tree(backend, &backup_loc);
                    } else {
                        let _ = backend.remove(&backup_loc);
                    }
                } else {
                    backend.rename(&source, &final_dest)?;
                }
                Ok(meta.size)
            })();
            let moved = finish_journal(journal, entry_id, result)?;
            total_moved += moved;
        } else {
            // Cross volume: copy then delete source
            let meta = backend.stat(&source)?;
            job.set_total_bytes(meta.size);

            let journal_entry = journal.map(|_j| {
                let mut entry = JournalEntry::new(
                    OpType::Move,
                    vec![source_path.clone()],
                    Some(dest_path.clone()),
                );
                entry.conflict_policy = Some(format!("{:?}", conflict_policy));
                entry.total_bytes = meta.size;
                entry
            });

            let entry_id = if let (Some(j), Some(e)) = (journal, &journal_entry) {
                Some(j.add(e.clone())?)
            } else {
                None
            };

            let result = (|| -> OpResult<u64> {
                // Copy. `outcome.dest` is None when conflict policy `Skip`
                // skipped the destination; the source must then be left intact.
                let outcome = if meta.kind == Kind::Dir {
                    copy_dir(
                        backend,
                        &source,
                        &destination,
                        job,
                        conflict_policy,
                        &mut conflict_resolver,
                    )?
                } else {
                    copy_file(backend, &source, &destination, job, conflict_policy)?
                };
                let Some(copy_dest) = outcome.dest else {
                    return Ok(0);
                };

                // Verify the actual copied destination (not the pre-existing
                // target, which may differ for KeepBoth or be untouched on Skip).
                let dest_meta = backend.stat(&copy_dest)?;
                if meta.kind == Kind::Dir && dest_meta.kind != Kind::Dir {
                    if let Some(backup) = outcome.replaced.as_ref() {
                        let _ = restore_backup(backend, &destination, backup);
                    }
                    return Err(OpError::CrossVolumeVerificationFailed(
                        "Destination is not a directory".into(),
                    ));
                }
                if meta.kind != Kind::Dir
                    && (dest_meta.size != meta.size || outcome.bytes != meta.size)
                {
                    if let Some(backup) = outcome.replaced.as_ref() {
                        let _ = restore_backup(backend, &destination, backup);
                    }
                    return Err(OpError::CrossVolumeVerificationFailed(
                        "Destination size does not match source".into(),
                    ));
                }

                // Delete source only after the destination copy is verified.
                if let Err(err) = if meta.kind == Kind::Dir {
                    remove_tree(backend, &source)
                } else {
                    backend.remove(&source).map_err(OpError::from)
                } {
                    if let Some(backup) = outcome.replaced.as_ref() {
                        let _ = restore_backup(backend, &destination, backup);
                    }
                    return Err(err);
                }

                // Moves overwrite the old destination without restoring it on
                // undo; drop the staging backup now (existing move semantics).
                if let Some(backup) = outcome.replaced.as_ref() {
                    remove_backup(backend, backup);
                }

                Ok(outcome.bytes)
            })();

            let moved = finish_journal(journal, entry_id, result)?;
            total_moved += moved;
        }
    }

    Ok(total_moved)
}

/// Delete operation (hard delete, not trash).
pub fn delete(
    backend: &dyn FsBackend,
    sources: Vec<Location>,
    job: &JobHandle,
    journal: Option<&Journal>,
) -> OpResult<u64> {
    let mut total_deleted = 0u64;

    for source in sources {
        job.wait_while_paused();
        if job.is_cancelled() {
            return Err(OpError::Cancelled);
        }

        let meta = backend.stat(&source)?;
        let source_path = PathBuf::from(&source.path);

        let journal_entry = journal.map(|_j| {
            let mut entry = JournalEntry::new(OpType::Delete, vec![source_path.clone()], None);
            entry.total_bytes = meta.size;
            entry
        });

        let entry_id = if let (Some(j), Some(e)) = (journal, &journal_entry) {
            Some(j.add(e.clone())?)
        } else {
            None
        };

        let result = backend
            .remove(&source)
            .map_err(OpError::from)
            .map(|()| meta.size);
        total_deleted += finish_journal(journal, entry_id, result)?;
    }

    Ok(total_deleted)
}

/// Trash operation (move to trash with restore metadata).
pub fn trash_op(
    backend: &dyn FsBackend,
    sources: Vec<Location>,
    job: &JobHandle,
    journal: Option<&Journal>,
    trash: &Trash,
) -> OpResult<u64> {
    let mut total_trashed = 0u64;

    for source in sources {
        job.wait_while_paused();
        if job.is_cancelled() {
            return Err(OpError::Cancelled);
        }

        let meta = backend.stat(&source)?;
        let source_path = PathBuf::from(&source.path);

        // Move to trash using the backend's remove (but we need to move to trash folder)
        // For now, we use the Trash struct directly which uses std::fs::rename
        // This works for direct backend; for SAF we'd need a different approach
        let trash_entry = trash.trash(&source_path, meta.mime.map(|s| s.to_string()))?;

        let journal_entry = journal.map(|_j| {
            let mut entry = JournalEntry::new(OpType::Trash, vec![source_path.clone()], None);
            entry.trash_id = Some(trash_entry.id.clone());
            entry.total_bytes = meta.size;
            entry
        });

        let entry_id = if let (Some(j), Some(e)) = (journal, &journal_entry) {
            Some(j.add(e.clone())?)
        } else {
            None
        };

        if let (Some(j), Some(id)) = (journal, entry_id) {
            j.commit(&id)?;
        }

        total_trashed += meta.size;
    }

    Ok(total_trashed)
}

/// Rename operation.
pub fn rename(
    backend: &dyn FsBackend,
    source: Location,
    new_name: &str,
    job: &JobHandle,
    journal: Option<&Journal>,
) -> OpResult<()> {
    job.wait_while_paused();
    if job.is_cancelled() {
        return Err(OpError::Cancelled);
    }

    crate::conflict::validate_name(std::ffi::OsStr::new(new_name))
        .map_err(|_| OpError::InvalidName(new_name.to_string()))?;

    let source_path = PathBuf::from(&source.path);
    let _meta = backend.stat(&source)?;
    let old_name = source_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let parent = source_path.parent().unwrap_or(Path::new("")).to_path_buf();
    let new_path = parent.join(new_name);
    let dest = Location::new(source.backend, new_path.clone().into_os_string());

    // Rename has no conflict policy: refuse to overwrite a different destination.
    if new_path != source_path
        && let Ok(meta) = backend.stat(&dest)
    {
        return Err(OpError::Conflict(match meta.kind {
            Kind::Dir => crate::error::ConflictError::DirectoryExists { path: new_path },
            _ => crate::error::ConflictError::FileExists { path: new_path },
        }));
    }

    let journal_entry = journal.map(|_j| {
        JournalEntry::rename_op(source_path.clone(), PathBuf::from(&dest.path), old_name)
    });

    let entry_id = if let (Some(j), Some(e)) = (journal, &journal_entry) {
        Some(j.add(e.clone())?)
    } else {
        None
    };

    let result = backend.rename(&source, &dest).map_err(OpError::from);
    finish_journal(journal, entry_id, result)?;

    Ok(())
}

/// Mkdir operation.
pub fn mkdir(
    backend: &dyn FsBackend,
    parent: Location,
    name: &str,
    job: &JobHandle,
    journal: Option<&Journal>,
) -> OpResult<Location> {
    job.wait_while_paused();
    if job.is_cancelled() {
        return Err(OpError::Cancelled);
    }

    crate::conflict::validate_name(std::ffi::OsStr::new(name))
        .map_err(|_| OpError::InvalidName(name.to_string()))?;

    let new_path = PathBuf::from(&parent.path).join(name);
    let dest = Location::new(parent.backend, new_path.clone().into_os_string());

    let journal_entry = journal.map(|_j| JournalEntry::mkdir_op(new_path.clone()));

    let entry_id = if let (Some(j), Some(e)) = (journal, &journal_entry) {
        Some(j.add(e.clone())?)
    } else {
        None
    };

    let result = backend
        .create(&dest, Kind::Dir)
        .map(|_| ())
        .map_err(OpError::from);
    finish_journal(journal, entry_id, result)?;

    Ok(dest)
}

/// Creates an undo action from a journal entry.
#[allow(dead_code)]
pub fn create_undo_action(entry: &JournalEntry) -> OpResult<UndoAction> {
    crate::journal::create_undo_action(entry)
}

/// Creates a redo action from a journal entry (re-applies the original operation).
#[allow(dead_code)]
pub fn create_redo_action(entry: &JournalEntry) -> OpResult<RedoAction> {
    crate::journal::create_redo_action(entry)
}

/// Executes an undo action.
pub fn execute_undo(
    backend: &dyn FsBackend,
    action: UndoAction,
    job: &JobHandle,
    _journal: Option<&Journal>,
    trash: Option<&Trash>,
) -> OpResult<()> {
    match action {
        UndoAction::Delete { paths } => {
            for path in paths {
                job.wait_while_paused();
                if job.is_cancelled() {
                    return Err(OpError::Cancelled);
                }
                let loc = Location::new(rfa_api::BackendId(1), path.into_os_string());
                if matches!(backend.stat(&loc), Ok(meta) if meta.kind == Kind::Dir) {
                    remove_tree(backend, &loc)?;
                } else {
                    backend.remove(&loc)?;
                }
            }
        }
        UndoAction::UndoCopyReplace {
            destination,
            backup,
        } => {
            job.wait_while_paused();
            if job.is_cancelled() {
                return Err(OpError::Cancelled);
            }
            let dest_loc = Location::new(rfa_api::BackendId(1), destination.into_os_string());
            let backup_loc = Location::new(rfa_api::BackendId(1), backup.into_os_string());
            restore_backup(backend, &dest_loc, &backup_loc)?;
        }
        UndoAction::MoveBack { from, to } => {
            job.wait_while_paused();
            if job.is_cancelled() {
                return Err(OpError::Cancelled);
            }
            let from_loc = Location::new(rfa_api::BackendId(1), from.into_os_string());
            let to_loc = Location::new(rfa_api::BackendId(1), to.into_os_string());
            backend.rename(&from_loc, &to_loc)?;
        }
        UndoAction::RestoreFromTrash {
            trash_id,
            original_path: _,
        } => {
            job.wait_while_paused();
            if job.is_cancelled() {
                return Err(OpError::Cancelled);
            }
            let trash =
                trash.ok_or_else(|| OpError::InvalidState("Trash not configured".into()))?;
            trash.restore(&trash_id)?;
        }
        UndoAction::RenameBack { path, old_name } => {
            job.wait_while_paused();
            if job.is_cancelled() {
                return Err(OpError::Cancelled);
            }
            let parent = path.parent().unwrap_or(Path::new(""));
            let old_path = parent.join(old_name);
            let from_loc = Location::new(rfa_api::BackendId(1), path.into_os_string());
            let to_loc = Location::new(rfa_api::BackendId(1), old_path.into_os_string());
            backend.rename(&from_loc, &to_loc)?;
        }
    }
    Ok(())
}

/// Executes a redo action.
pub fn execute_redo(
    backend: &dyn FsBackend,
    action: RedoAction,
    job: &JobHandle,
    journal: Option<&Journal>,
    conflict_policy: ConflictPolicy,
    trash: Option<&Trash>,
) -> OpResult<()> {
    match action {
        RedoAction::Copy {
            sources,
            destination,
            conflict_policy: cp,
        } => {
            let policy = ConflictPolicy::from_str(&cp).unwrap_or(conflict_policy);
            let locs: Vec<Location> = sources
                .into_iter()
                .map(|p| Location::new(rfa_api::BackendId(1), p.into_os_string()))
                .collect();
            let dest_loc = Location::new(rfa_api::BackendId(1), destination.into_os_string());
            copy(backend, locs, dest_loc, policy, job, journal)?;
        }
        RedoAction::Move {
            sources,
            destination,
            conflict_policy: cp,
        } => {
            let policy = ConflictPolicy::from_str(&cp).unwrap_or(conflict_policy);
            let locs: Vec<Location> = sources
                .into_iter()
                .map(|p| Location::new(rfa_api::BackendId(1), p.into_os_string()))
                .collect();
            let dest_loc = Location::new(rfa_api::BackendId(1), destination.into_os_string());
            move_op(backend, locs, dest_loc, policy, job, journal, trash)?;
        }
        RedoAction::Delete { paths } => {
            let locs: Vec<Location> = paths
                .into_iter()
                .map(|p| Location::new(rfa_api::BackendId(1), p.into_os_string()))
                .collect();
            delete(backend, locs, job, journal)?;
        }
        RedoAction::Trash { paths } => {
            let locs: Vec<Location> = paths
                .into_iter()
                .map(|p| Location::new(rfa_api::BackendId(1), p.into_os_string()))
                .collect();
            let trash =
                trash.ok_or_else(|| OpError::InvalidState("Trash not configured".into()))?;
            trash_op(backend, locs, job, journal, trash)?;
        }
        RedoAction::Rename { path, new_name } => {
            let loc = Location::new(rfa_api::BackendId(1), path.into_os_string());
            rename(backend, loc, &new_name, job, journal)?;
        }
        RedoAction::Mkdir { path } => {
            let parent = path.parent().unwrap_or(Path::new("")).to_path_buf();
            let name = path
                .file_name()
                .ok_or_else(|| OpError::InvalidName("mkdir path has no file name".into()))?
                .to_string_lossy()
                .to_string();
            let parent_loc = Location::new(rfa_api::BackendId(1), parent.into_os_string());
            mkdir(backend, parent_loc, &name, job, journal)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossbeam_channel::bounded;
    use rfa_api::{BackendId, CancelToken, Location};
    use rfa_fs::DirectFs;
    use tempfile::tempdir;

    fn setup_test() -> (DirectFs, JobHandle, Journal, Trash, tempfile::TempDir) {
        let dir = tempdir().unwrap();
        let fs = DirectFs::new(BackendId(1));
        let (progress_tx, _progress_rx) = bounded(100);
        let cancel = CancelToken::new();
        let job = JobHandle::new(cancel, progress_tx);
        let journal = Journal::new(dir.path()).unwrap();
        let trash = Trash::with_root(dir.path().join(".trash"), 100).unwrap();
        (fs, job, journal, trash, dir)
    }

    fn create_test_file(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, b"test content").unwrap();
        path
    }

    fn create_test_dir(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
        let path = dir.join(name);
        std::fs::create_dir(&path).unwrap();
        path
    }

    #[test]
    fn test_copy_file() {
        let (fs, job, journal, _trash, dir) = setup_test();
        create_test_file(dir.path(), "file1.txt");
        let source = Location::new(BackendId(1), dir.path().join("file1.txt"));
        let dest = Location::new(BackendId(1), dir.path().join("copy_file1.txt"));

        let result = copy(
            &fs,
            vec![source],
            dest,
            ConflictPolicy::Replace,
            &job,
            Some(&journal),
        );
        assert!(result.is_ok());
    }

    #[test]
    fn test_copy_dir() {
        let (fs, job, journal, _trash, dir) = setup_test();
        create_test_dir(dir.path(), "subdir");
        create_test_file(&dir.path().join("subdir"), "file.txt");
        let source = Location::new(BackendId(1), dir.path().join("subdir"));
        let dest = Location::new(BackendId(1), dir.path().join("copy_subdir"));

        let result = copy(
            &fs,
            vec![source],
            dest,
            ConflictPolicy::Replace,
            &job,
            Some(&journal),
        );
        assert!(result.is_ok());
    }

    #[test]
    fn test_move_same_volume() {
        let (fs, job, journal, _trash, dir) = setup_test();
        create_test_file(dir.path(), "file1.txt");
        let source = Location::new(BackendId(1), dir.path().join("file1.txt"));
        let dest = Location::new(BackendId(1), dir.path().join("moved_file1.txt"));

        let result = move_op(
            &fs,
            vec![source],
            dest,
            ConflictPolicy::Replace,
            &job,
            Some(&journal),
            None,
        );
        assert!(result.is_ok());
    }

    #[test]
    fn test_move_cross_volume_skip_file_keeps_source() {
        let (fs, job, journal, _trash, dir) = setup_test();
        let src_path = dir.path().join("source.txt");
        let dst_path = dir.path().join("existing.txt");
        std::fs::write(&src_path, b"new content 123").unwrap();
        std::fs::write(&dst_path, b"old content 123").unwrap(); // same size as source

        let source = Location::new(BackendId(1), src_path.clone());
        let dest = Location::new(BackendId(2), dst_path.clone()); // different backend -> cross-volume

        let moved = move_op(
            &fs,
            vec![source],
            dest,
            ConflictPolicy::Skip,
            &job,
            Some(&journal),
            None,
        )
        .unwrap();
        assert_eq!(moved, 0);
        assert_eq!(std::fs::read(&src_path).unwrap(), b"new content 123");
        assert_eq!(std::fs::read(&dst_path).unwrap(), b"old content 123");
    }

    #[test]
    fn test_move_cross_volume_skip_dir_keeps_source() {
        let (fs, job, journal, _trash, dir) = setup_test();
        let src_dir = dir.path().join("src_dir");
        let dst_dir = dir.path().join("dst_dir");
        std::fs::create_dir(&src_dir).unwrap();
        std::fs::create_dir(&dst_dir).unwrap();
        std::fs::write(src_dir.join("a.txt"), b"new").unwrap();
        std::fs::write(dst_dir.join("a.txt"), b"old").unwrap();

        let source = Location::new(BackendId(1), src_dir.clone());
        let dest = Location::new(BackendId(2), dst_dir.clone());

        let moved = move_op(
            &fs,
            vec![source],
            dest,
            ConflictPolicy::Skip,
            &job,
            Some(&journal),
            None,
        )
        .unwrap();
        assert_eq!(moved, 0);
        assert_eq!(std::fs::read(src_dir.join("a.txt")).unwrap(), b"new");
        assert_eq!(std::fs::read(dst_dir.join("a.txt")).unwrap(), b"old");
    }

    #[test]
    fn test_move_cross_volume_keep_both_verifies_actual_copy() {
        let (fs, job, journal, _trash, dir) = setup_test();
        let src_path = dir.path().join("source.txt");
        let dst_path = dir.path().join("existing.txt");
        std::fs::write(&src_path, b"new content").unwrap();
        std::fs::write(&dst_path, b"old").unwrap();

        let source = Location::new(BackendId(1), src_path.clone());
        let dest = Location::new(BackendId(2), dst_path.clone());

        let moved = move_op(
            &fs,
            vec![source],
            dest,
            ConflictPolicy::KeepBoth,
            &job,
            Some(&journal),
            None,
        )
        .unwrap();
        assert_eq!(moved, 11);
        assert!(!src_path.exists());
        assert_eq!(std::fs::read(&dst_path).unwrap(), b"old");
        let kept_both = dir.path().join("existing (2).txt");
        assert_eq!(std::fs::read(kept_both).unwrap(), b"new content");
    }

    #[test]
    fn test_delete() {
        let (fs, job, journal, _trash, dir) = setup_test();
        create_test_file(dir.path(), "file1.txt");
        let source = Location::new(BackendId(1), dir.path().join("file1.txt"));

        let result = delete(&fs, vec![source], &job, Some(&journal));
        assert!(result.is_ok());
    }

    #[test]
    fn test_rename() {
        let (fs, job, journal, _trash, dir) = setup_test();
        create_test_file(dir.path(), "file1.txt");
        let source = Location::new(BackendId(1), dir.path().join("file1.txt"));

        let result = rename(&fs, source, "renamed.txt", &job, Some(&journal));
        assert!(result.is_ok());
    }

    #[test]
    fn test_mkdir() {
        let (fs, job, journal, _trash, dir) = setup_test();
        let parent = Location::new(BackendId(1), dir.path());

        let result = mkdir(&fs, parent, "newdir", &job, Some(&journal));
        assert!(result.is_ok());
    }

    #[test]
    fn test_job_cancel() {
        let (fs, job, journal, _trash, dir) = setup_test();
        create_test_file(dir.path(), "file1.txt");
        job.cancel();

        let source = Location::new(BackendId(1), dir.path().join("file1.txt"));
        let dest = Location::new(BackendId(1), dir.path().join("copy_file1.txt"));

        let result = copy(
            &fs,
            vec![source],
            dest,
            ConflictPolicy::Replace,
            &job,
            Some(&journal),
        );
        assert!(matches!(result, Err(OpError::Cancelled)));
    }

    #[test]
    fn test_job_pause_resume() {
        let (_fs, job, _journal, _trash, _dir) = setup_test();
        let _ = job.pause();
        assert_eq!(job.state(), JobState::Paused);

        let _ = job.resume();
        assert_eq!(job.state(), JobState::Running);
    }
}
