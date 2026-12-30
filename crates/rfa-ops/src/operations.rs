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
        }
    }

    pub fn pause(&self) -> OpResult<()> {
        let mut state = self.state.lock().unwrap();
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
        let mut state = self.state.lock().unwrap();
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
        *self.state.lock().unwrap() = JobState::Cancelled;
    }

    pub fn state(&self) -> JobState {
        *self.state.lock().unwrap()
    }

    pub fn set_state(&self, new_state: JobState) {
        *self.state.lock().unwrap() = new_state;
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel_token.is_cancelled()
    }

    pub fn set_total_bytes(&self, total: u64) {
        self.total_bytes.store(total, Ordering::Relaxed);
    }

    pub fn add_bytes_processed(&self, bytes: u64) {
        let new_val = self.bytes_processed.fetch_add(bytes, Ordering::Relaxed) + bytes;
        let mut last_progress = self.last_progress.lock().unwrap();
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
            let state = *self.state.lock().unwrap();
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

/// Like `finish_journal`, but undo must act on the path really written. If
/// everything was skipped there is nothing to undo, so the entry is dropped.
fn record_destination<T>(
    journal: Option<&Journal>,
    entry_id: Option<String>,
    result: OpResult<T>,
    written_to: Option<PathBuf>,
) -> OpResult<T> {
    if result.is_ok()
        && let (Some(j), Some(id)) = (journal, &entry_id)
    {
        match written_to {
            Some(path) => j.set_destination(id, path)?,
            None => {
                j.discard(id)?;
                return result;
            }
        }
    }
    finish_journal(journal, entry_id, result)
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
        entries: Vec<(std::ffi::OsString, Kind)>,
    }
    impl rfa_api::ListingSink for CollectSink {
        fn batch(&mut self, raw: &[rfa_api::RawEntry<'_>]) {
            for entry in raw {
                self.entries.push((entry.name.to_os_string(), entry.kind));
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
        let child = child_location(location, &name)?;
        if kind == Kind::Dir {
            remove_tree(backend, &child)?;
        } else {
            backend.remove(&child)?;
        }
    }
    backend.remove(location)?;
    Ok(())
}

/// Every entry under `source` (itself included) in pre-order, each paired with
/// its counterpart under `dest`.
fn walk_tree(
    backend: &dyn FsBackend,
    source: &Location,
    dest: &Location,
    out: &mut Vec<(Location, Location, Kind)>,
) -> OpResult<()> {
    struct Names(Vec<std::ffi::OsString>);
    impl rfa_api::ListingSink for Names {
        fn batch(&mut self, raw: &[rfa_api::RawEntry<'_>]) {
            self.0
                .extend(raw.iter().map(|entry| entry.name.to_os_string()));
        }
        fn metadata(&mut self, _index: u32, _meta: &rfa_api::Meta) {}
    }

    let kind = backend.stat(source)?.kind;
    out.push((source.clone(), dest.clone(), kind));
    if kind == Kind::Dir {
        let mut names = Names(Vec::new());
        backend.list(source, &mut names, &CancelToken::new())?;
        for name in names.0 {
            walk_tree(
                backend,
                &child_location(source, &name)?,
                &child_location(dest, &name)?,
                out,
            )?;
        }
    }
    Ok(())
}

/// Refuses trees holding entries a copy would silently leave out.
fn require_copyable(backend: &dyn FsBackend, source: &Location) -> OpResult<()> {
    let mut entries = Vec::new();
    walk_tree(backend, source, source, &mut entries)?;
    if entries
        .iter()
        .any(|(_, _, kind)| !matches!(kind, Kind::File | Kind::Dir))
    {
        return Err(FsError::Unsupported.into());
    }
    Ok(())
}

/// Deletes `source` only after every one of its entries is found in `copy`.
/// Directories are removed non-recursively, so late arrivals survive.
fn remove_verified_source(
    backend: &dyn FsBackend,
    source: &Location,
    copy: &Location,
) -> OpResult<()> {
    let mut entries = Vec::new();
    walk_tree(backend, source, copy, &mut entries)?;
    for (from, to, kind) in &entries {
        let found = backend.stat(to)?;
        let size_matches = *kind != Kind::File || found.size == backend.stat(from)?.size;
        if !matches!(kind, Kind::File | Kind::Dir) || found.kind != *kind || !size_matches {
            return Err(OpError::CrossVolumeVerificationFailed(format!(
                "destination does not match {}",
                Path::new(&from.path).display()
            )));
        }
    }
    for (from, _, _) in entries.iter().rev() {
        backend.remove(from)?;
    }
    Ok(())
}

/// Result of a copy step. `dest` is `None` when conflict policy `Skip`
/// skipped the entry and no bytes were copied.
struct CopyOutcome {
    dest: Option<Location>,
    bytes: u64,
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
    if let Err(err) = &dest_meta
        && *err != FsError::NotFound
    {
        return Err(err.clone().into());
    }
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
        }); // Skipped
    };
    let replacing = dest_exists && conflict_policy == ConflictPolicy::Replace;

    let source_meta = backend.stat(source)?;
    if source_meta.kind != Kind::File {
        // Reading through a symlink would copy the target, not the entry.
        return Err(FsError::Unsupported.into());
    }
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

    let mut writer = backend.create(&write_dest, Kind::File)?;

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

    if staging_path.is_some() {
        // Replace the existing destination with the completed copy. For a file
        // over a file on Unix this is a single atomic rename; when the target
        // is a directory (or on Windows where rename cannot replace) move the
        // old target aside first and restore it if the swap fails.
        if dest_is_dir || cfg!(windows) {
            let backup_path = crate::conflict::generate_unique_name(&dest_path);
            let backup_loc = Location::new(dest.backend, backup_path.into_os_string());
            if let Err(err) = backend.rename(&final_dest, &backup_loc) {
                let _ = backend.remove(&write_dest);
                return Err(err.into());
            }
            if let Err(err) = backend.rename(&write_dest, &final_dest) {
                let _ = backend.rename(&backup_loc, &final_dest);
                let _ = backend.remove(&write_dest);
                return Err(err.into());
            }
            if dest_is_dir {
                let _ = remove_tree(backend, &backup_loc);
            } else {
                let _ = backend.remove(&backup_loc);
            }
        } else if let Err(err) = backend.rename(&write_dest, &final_dest) {
            let _ = backend.remove(&write_dest);
            return Err(err.into());
        }
    }

    Ok(CopyOutcome {
        dest: Some(final_dest),
        bytes: total_copied,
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

    // List source directory
    struct CollectSink {
        entries: Vec<(std::ffi::OsString, Kind)>,
    }
    impl rfa_api::ListingSink for CollectSink {
        fn batch(&mut self, raw: &[rfa_api::RawEntry<'_>]) {
            for entry in raw {
                self.entries.push((entry.name.to_os_string(), entry.kind));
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

        let child_source = child_location(source, &name)?;
        let child_dest = child_location(final_dest, &name)?;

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

/// Creates `final_dest` and fills it, removing it again if anything fails.
fn copy_new_dir(
    backend: &dyn FsBackend,
    source: &Location,
    final_dest: &Location,
    job: &JobHandle,
    conflict_policy: ConflictPolicy,
    conflict_resolver: &mut ConflictResolver,
) -> OpResult<u64> {
    backend.create(final_dest, Kind::Dir)?;
    copy_dir_contents(
        backend,
        source,
        final_dest,
        job,
        conflict_policy,
        conflict_resolver,
    )
    .inspect_err(|_| {
        let _ = remove_tree(backend, final_dest);
    })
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
    if let Err(err) = &dest_meta
        && *err != FsError::NotFound
    {
        return Err(err.clone().into());
    }
    let dest_exists = dest_meta.is_ok();
    let dest_is_dir = dest_meta.as_ref().is_ok_and(|meta| meta.kind == Kind::Dir);

    // Copying a directory onto itself with Replace must not delete the source.
    if dest_exists
        && source.backend == dest.backend
        && source.path == dest.path
        && conflict_policy == ConflictPolicy::Replace
    {
        return Ok(CopyOutcome {
            dest: Some(dest.clone()),
            bytes: 0,
        });
    }

    // Copying a directory into its own descendant would recurse forever.
    if dest_path != source_path && dest_path.starts_with(&source_path) {
        return Err(OpError::InvalidState(
            "cannot copy a directory into itself".into(),
        ));
    }

    if !dest_exists {
        let bytes = copy_new_dir(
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

        let copied = copy_new_dir(
            backend,
            source,
            &staging_loc,
            job,
            conflict_policy,
            conflict_resolver,
        )?;

        let backup_path = crate::conflict::generate_unique_name(&dest_path);
        let backup_loc = Location::new(dest.backend, backup_path.into_os_string());
        if let Err(err) = backend.rename(dest, &backup_loc) {
            let _ = remove_tree(backend, &staging_loc);
            return Err(err.into());
        }
        if let Err(err) = backend.rename(&staging_loc, dest) {
            let _ = backend.rename(&backup_loc, dest);
            let _ = remove_tree(backend, &staging_loc);
            return Err(err.into());
        }
        if dest_is_dir {
            let _ = remove_tree(backend, &backup_loc);
        } else {
            let _ = backend.remove(&backup_loc);
        }
        return Ok(CopyOutcome {
            dest: Some(dest.clone()),
            bytes: copied,
        });
    }

    let resolved = conflict_resolver.resolve(&dest_path, true)?;
    match resolved {
        Some(path) => {
            let final_dest = Location::new(dest.backend, path.into_os_string());
            let bytes = copy_new_dir(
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
            })
        }
        None => Ok(CopyOutcome {
            dest: None,
            bytes: 0,
        }), // Skipped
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
    let mut conflict_resolver = ConflictResolver::new(conflict_policy);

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

    let mut written_to: Option<PathBuf> = None;
    let result = (|| -> OpResult<u64> {
        let mut total_copied = 0u64;
        for source in sources {
            job.wait_while_paused();
            if job.is_cancelled() {
                return Err(OpError::Cancelled);
            }

            let meta = backend.stat(&source)?;
            match meta.kind {
                Kind::File => {
                    let outcome = copy_file(backend, &source, &destination, job, conflict_policy)?;
                    total_copied += outcome.bytes;
                    if let Some(dest) = outcome.dest {
                        written_to = Some(PathBuf::from(dest.path));
                    }
                }
                Kind::Dir => {
                    let outcome = copy_dir(
                        backend,
                        &source,
                        &destination,
                        job,
                        conflict_policy,
                        &mut conflict_resolver,
                    )?;
                    total_copied += outcome.bytes;
                    if let Some(dest) = outcome.dest {
                        written_to = Some(PathBuf::from(dest.path));
                    }
                }
                _ => {}
            }
        }
        Ok(total_copied)
    })();

    record_destination(journal, entry_id, result, written_to)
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

    // Each Replace would overwrite the source moved there just before it.
    if sources.len() > 1 && conflict_policy == ConflictPolicy::Replace {
        return Err(OpError::InvalidState(
            "cannot replace one target with several sources".into(),
        ));
    }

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

            let mut written_to: Option<PathBuf> = None;
            let result = (|| -> OpResult<u64> {
                // Checked first, so Replace never discards a destination for a
                // source that cannot be moved in full.
                require_copyable(backend, &source)?;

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
                if copy_dest.backend == source.backend && copy_dest.path == source.path {
                    return Ok(0);
                }
                written_to = Some(PathBuf::from(&copy_dest.path));

                // Verify the actual copied destination (not the pre-existing
                // target, which may differ for KeepBoth or be untouched on Skip).
                let dest_meta = backend.stat(&copy_dest)?;
                if meta.kind == Kind::Dir && dest_meta.kind != Kind::Dir {
                    return Err(OpError::CrossVolumeVerificationFailed(
                        "Destination is not a directory".into(),
                    ));
                }
                if meta.kind != Kind::Dir
                    && (dest_meta.size != meta.size || outcome.bytes != meta.size)
                {
                    return Err(OpError::CrossVolumeVerificationFailed(
                        "Destination size does not match source".into(),
                    ));
                }

                // Delete source only after the destination copy is verified.
                remove_verified_source(backend, &source, &copy_dest)?;

                Ok(outcome.bytes)
            })();

            let moved = record_destination(journal, entry_id, result, written_to)?;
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
    match entry.op_type {
        OpType::Copy => {
            // Undo copy = delete the destination
            Ok(UndoAction::Delete {
                paths: vec![
                    entry
                        .destination
                        .as_ref()
                        .ok_or_else(|| {
                            OpError::Journal(crate::error::JournalError::InvalidState(
                                "copy has no destination".into(),
                            ))
                        })?
                        .clone(),
                ],
            })
        }
        OpType::Move => {
            // Undo move = move back from destination to source
            Ok(UndoAction::MoveBack {
                from: entry
                    .destination
                    .as_ref()
                    .ok_or_else(|| {
                        OpError::Journal(crate::error::JournalError::InvalidState(
                            "move has no destination".into(),
                        ))
                    })?
                    .clone(),
                to: entry
                    .sources
                    .first()
                    .ok_or_else(|| {
                        OpError::Journal(crate::error::JournalError::InvalidState(
                            "move has no source".into(),
                        ))
                    })?
                    .clone(),
            })
        }
        OpType::Delete => {
            // Undo delete = restore from trash (need trash ID)
            Ok(UndoAction::RestoreFromTrash {
                trash_id: entry.trash_id.clone().ok_or_else(|| {
                    OpError::Journal(crate::error::JournalError::InvalidState(
                        "delete has no trash ID".into(),
                    ))
                })?,
                original_path: entry
                    .sources
                    .first()
                    .ok_or_else(|| {
                        OpError::Journal(crate::error::JournalError::InvalidState(
                            "delete has no source".into(),
                        ))
                    })?
                    .clone(),
            })
        }
        OpType::Trash => {
            // Undo trash = restore from trash
            Ok(UndoAction::RestoreFromTrash {
                trash_id: entry.trash_id.clone().ok_or_else(|| {
                    OpError::Journal(crate::error::JournalError::InvalidState(
                        "trash has no trash ID".into(),
                    ))
                })?,
                original_path: entry
                    .sources
                    .first()
                    .ok_or_else(|| {
                        OpError::Journal(crate::error::JournalError::InvalidState(
                            "trash has no source".into(),
                        ))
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
                        OpError::Journal(crate::error::JournalError::InvalidState(
                            "rename has no destination".into(),
                        ))
                    })?
                    .clone(),
                old_name: entry.old_name.clone().ok_or_else(|| {
                    OpError::Journal(crate::error::JournalError::InvalidState(
                        "rename has no old name".into(),
                    ))
                })?,
            })
        }
        OpType::Mkdir => {
            // Undo mkdir = remove the directory, only while it is still empty
            Ok(UndoAction::RemoveEmptyDir {
                path: entry
                    .destination
                    .as_ref()
                    .ok_or_else(|| {
                        OpError::Journal(crate::error::JournalError::InvalidState(
                            "mkdir has no destination".into(),
                        ))
                    })?
                    .clone(),
            })
        }
    }
}

/// Creates a redo action from a journal entry (re-applies the original operation).
#[allow(dead_code)]
pub fn create_redo_action(entry: &JournalEntry) -> OpResult<RedoAction> {
    match entry.op_type {
        OpType::Copy => Ok(RedoAction::Copy {
            sources: entry.sources.clone(),
            destination: entry.destination.clone().ok_or_else(|| {
                OpError::Journal(crate::error::JournalError::InvalidState(
                    "copy has no destination".into(),
                ))
            })?,
            conflict_policy: entry.conflict_policy.clone().unwrap_or_default(),
        }),
        OpType::Move => Ok(RedoAction::Move {
            sources: entry.sources.clone(),
            destination: entry.destination.clone().ok_or_else(|| {
                OpError::Journal(crate::error::JournalError::InvalidState(
                    "move has no destination".into(),
                ))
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
                    OpError::Journal(crate::error::JournalError::InvalidState(
                        "rename has no source".into(),
                    ))
                })?
                .clone(),
            new_name: entry
                .destination
                .as_ref()
                .ok_or_else(|| {
                    OpError::Journal(crate::error::JournalError::InvalidState(
                        "rename has no destination".into(),
                    ))
                })?
                .file_name()
                .ok_or_else(|| {
                    OpError::Journal(crate::error::JournalError::InvalidState(
                        "rename destination has no filename".into(),
                    ))
                })?
                .to_string_lossy()
                .into_owned(),
        }),
        OpType::Mkdir => Ok(RedoAction::Mkdir {
            path: entry.destination.clone().ok_or_else(|| {
                OpError::Journal(crate::error::JournalError::InvalidState(
                    "mkdir has no destination".into(),
                ))
            })?,
        }),
    }
}

/// Renames unless that would destroy a different entry at `to`.
fn rename_no_replace(backend: &dyn FsBackend, from: &Location, to: &Location) -> OpResult<()> {
    if backend.stat(to).is_ok() && !same_entry(Path::new(&from.path), Path::new(&to.path)) {
        return Err(OpError::Conflict(crate::error::ConflictError::FileExists {
            path: PathBuf::from(&to.path),
        }));
    }
    backend.rename(from, to)?;
    Ok(())
}

/// True for two spellings of one file, as on case-insensitive shared storage.
fn same_entry(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        matches!(
            (fs::symlink_metadata(a), fs::symlink_metadata(b)),
            (Ok(x), Ok(y)) if x.dev() == y.dev() && x.ino() == y.ino()
        )
    }
    #[cfg(not(unix))]
    {
        a == b
    }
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
        UndoAction::RemoveEmptyDir { path } => {
            let loc = Location::new(rfa_api::BackendId(1), path.into_os_string());
            backend.remove(&loc)?;
        }
        UndoAction::MoveBack { from, to } => {
            job.wait_while_paused();
            if job.is_cancelled() {
                return Err(OpError::Cancelled);
            }
            let from_loc = Location::new(rfa_api::BackendId(1), from.into_os_string());
            let to_loc = Location::new(rfa_api::BackendId(1), to.into_os_string());
            rename_no_replace(backend, &from_loc, &to_loc)?;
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
            rename_no_replace(backend, &from_loc, &to_loc)?;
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
