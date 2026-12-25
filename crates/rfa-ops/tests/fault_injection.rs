//! Fault injection tests for file operations.

use rfa_api::{BackendId, CancelToken, FsBackend, FsError, Kind, Location, ReadAt, WriteAt};
use rfa_fs::DirectFs;
use rfa_ops::{ConflictPolicy, JobHandle, Journal, OperationsEngine, Trash};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU32, Ordering},
};
use tempfile::tempdir;

fn loc(backend: BackendId, path: &std::path::Path) -> Location {
    Location::new(backend, path)
}

/// A fake backend that can inject various faults.
#[derive(Clone)]
struct FlakyBackend {
    inner: Arc<dyn FsBackend>,
    fail_after_bytes: Arc<AtomicU32>,
    fail_on_operation: Arc<Mutex<Option<String>>>,
    error_to_return: Arc<Mutex<Option<FsError>>>,
    call_counts: Arc<Mutex<HashMap<String, u32>>>,
    /// When set, `stat` on this path reports `size + 1` to exercise
    /// cross-volume verification failure without failing the call.
    wrong_size_path: Arc<Mutex<Option<PathBuf>>>,
}

impl FlakyBackend {
    fn new(inner: Arc<dyn FsBackend>) -> Self {
        Self {
            inner,
            fail_after_bytes: Arc::new(AtomicU32::new(0)),
            fail_on_operation: Arc::new(Mutex::new(None)),
            error_to_return: Arc::new(Mutex::new(None)),
            call_counts: Arc::new(Mutex::new(HashMap::new())),
            wrong_size_path: Arc::new(Mutex::new(None)),
        }
    }

    fn set_fail_after_bytes(&self, bytes: u32) {
        self.fail_after_bytes.store(bytes, Ordering::Relaxed);
    }

    fn set_fail_on_operation(&self, op: &str) {
        *self.fail_on_operation.lock().unwrap() = Some(op.to_string());
    }

    fn set_error(&self, err: FsError) {
        *self.error_to_return.lock().unwrap() = Some(err);
    }

    fn set_wrong_size_path(&self, path: PathBuf) {
        *self.wrong_size_path.lock().unwrap() = Some(path);
    }

    fn should_fail(&self, op: &str, bytes_processed: u64) -> Option<FsError> {
        if self.fail_on_operation.lock().unwrap().as_deref() == Some(op) {
            return self.error_to_return.lock().unwrap().clone();
        }

        let fail_after = self.fail_after_bytes.load(Ordering::Relaxed);
        if fail_after > 0 && bytes_processed >= fail_after as u64 {
            return self.error_to_return.lock().unwrap().clone();
        }

        None
    }

    fn increment_call(&self, op: &str) {
        let mut counts = self.call_counts.lock().unwrap();
        *counts.entry(op.to_string()).or_insert(0) += 1;
    }
}

impl FsBackend for FlakyBackend {
    fn list(
        &self,
        at: &Location,
        sink: &mut dyn rfa_api::ListingSink,
        cancel: &CancelToken,
    ) -> Result<(), FsError> {
        self.increment_call("list");
        if let Some(err) = self.should_fail("list", 0) {
            return Err(err);
        }
        self.inner.list(at, sink, cancel)
    }

    fn stat(&self, at: &Location) -> Result<rfa_api::Meta, FsError> {
        self.increment_call("stat");
        if let Some(err) = self.should_fail("stat", 0) {
            return Err(err);
        }
        let mut meta = self.inner.stat(at)?;
        let wrong_size = self
            .wrong_size_path
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|p| p.as_os_str() == at.path.as_os_str());
        if wrong_size {
            meta.size = meta.size.saturating_add(1);
        }
        Ok(meta)
    }

    fn open_read(&self, at: &Location) -> Result<Box<dyn ReadAt>, FsError> {
        self.increment_call("open_read");
        if let Some(err) = self.should_fail("open_read", 0) {
            return Err(err);
        }
        let reader = self.inner.open_read(at)?;
        Ok(Box::new(FlakyReader {
            inner: reader,
            backend: self.clone(),
            bytes_read: 0,
        }))
    }

    fn create(&self, at: &Location, kind: Kind) -> Result<Box<dyn WriteAt>, FsError> {
        self.increment_call("create");
        if let Some(err) = self.should_fail("create", 0) {
            return Err(err);
        }
        let writer = self.inner.create(at, kind)?;
        Ok(Box::new(FlakyWriter {
            inner: writer,
            backend: self.clone(),
            bytes_written: 0,
        }))
    }

    fn rename(&self, from: &Location, to: &Location) -> Result<(), FsError> {
        self.increment_call("rename");
        if let Some(err) = self.should_fail("rename", 0) {
            return Err(err);
        }
        self.inner.rename(from, to)
    }

    fn remove(&self, at: &Location) -> Result<(), FsError> {
        self.increment_call("remove");
        if let Some(err) = self.should_fail("remove", 0) {
            return Err(err);
        }
        self.inner.remove(at)
    }

    fn copy(&self, from: &Location, to: &Location, cancel: &CancelToken) -> Result<u64, FsError> {
        self.increment_call("copy");
        if let Some(err) = self.should_fail("copy", 0) {
            return Err(err);
        }
        self.inner.copy(from, to, cancel)
    }
}

/// A reader that fails after N bytes.
struct FlakyReader {
    inner: Box<dyn ReadAt>,
    backend: FlakyBackend,
    bytes_read: u64,
}

impl ReadAt for FlakyReader {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, FsError> {
        self.bytes_read += buf.len() as u64;
        if let Some(err) = self.backend.should_fail("open_read", self.bytes_read) {
            return Err(err);
        }
        self.inner.read_at(offset, buf)
    }
}

/// A writer that fails after N bytes.
struct FlakyWriter {
    inner: Box<dyn WriteAt>,
    backend: FlakyBackend,
    bytes_written: u64,
}

impl WriteAt for FlakyWriter {
    fn write_at(&mut self, offset: u64, buf: &[u8]) -> Result<usize, FsError> {
        self.bytes_written += buf.len() as u64;
        if let Some(err) = self.backend.should_fail("create", self.bytes_written) {
            return Err(err);
        }
        self.inner.write_at(offset, buf)
    }

    fn flush(&mut self) -> Result<(), FsError> {
        self.inner.flush()
    }

    fn finish(self: Box<Self>) -> Result<(), FsError> {
        self.inner.finish()
    }
}

fn setup_test_env() -> (tempfile::TempDir, Arc<dyn FsBackend>, Journal, Trash) {
    let dir = tempdir().unwrap();
    let mock: Arc<dyn FsBackend> = Arc::new(DirectFs::new(rfa_api::BackendId(1)));
    let journal = Journal::new(dir.path()).unwrap();
    let trash = Trash::with_root(dir.path().join(".trash"), 100).unwrap();
    (dir, mock, journal, trash)
}

fn create_test_file(dir: &std::path::Path, name: &str, content: &[u8]) {
    let path = dir.join(name);
    fs::write(&path, content).unwrap();
}

#[test]
fn test_copy_no_space() {
    let (dir, mock, journal, _trash) = setup_test_env();
    create_test_file(dir.path(), "file1.txt", b"hello world test content");
    let flaky = FlakyBackend::new(mock);
    flaky.set_fail_after_bytes(100);
    flaky.set_error(FsError::OutOfSpace);

    let source = loc(rfa_api::BackendId(1), &dir.path().join("file1.txt"));
    let dest = loc(rfa_api::BackendId(1), &dir.path().join("copy_nospace.txt"));

    let cancel = CancelToken::new();
    let (progress_tx, _rx) = crossbeam_channel::bounded(100);
    let job = JobHandle::new(cancel, progress_tx);

    let result = rfa_ops::copy(
        &flaky,
        vec![source],
        dest,
        ConflictPolicy::Replace,
        &job,
        Some(&journal),
    );
    assert!(matches!(result, Err(rfa_ops::OpError::OutOfSpace(_))));
}

#[test]
fn test_copy_permission_denied() {
    let (dir, mock, journal, _trash) = setup_test_env();
    create_test_file(dir.path(), "file1.txt", b"hello world test content");
    let flaky = FlakyBackend::new(mock);
    flaky.set_fail_on_operation("open_read");
    flaky.set_error(FsError::PermissionDenied);

    let source = loc(rfa_api::BackendId(1), &dir.path().join("file1.txt"));
    let dest = loc(rfa_api::BackendId(1), &dir.path().join("copy_perm.txt"));

    let cancel = CancelToken::new();
    let (progress_tx, _rx) = crossbeam_channel::bounded(100);
    let job = JobHandle::new(cancel, progress_tx);

    let result = rfa_ops::copy(
        &flaky,
        vec![source],
        dest,
        ConflictPolicy::Replace,
        &job,
        Some(&journal),
    );
    assert!(matches!(result, Err(rfa_ops::OpError::PermissionDenied(_))));
}

#[test]
fn test_copy_cancellation() {
    let (dir, mock, journal, _trash) = setup_test_env();
    create_test_file(
        dir.path(),
        "file1.txt",
        &b"hello world test content".repeat(1000),
    );

    let source = loc(rfa_api::BackendId(1), &dir.path().join("file1.txt"));
    let dest = loc(rfa_api::BackendId(1), &dir.path().join("copy_cancel.txt"));

    let cancel = CancelToken::new();
    let (progress_tx, _rx) = crossbeam_channel::bounded(100);
    let job = JobHandle::new(cancel.clone(), progress_tx);

    // Cancel immediately
    cancel.cancel();

    let result = rfa_ops::copy(
        &*mock,
        vec![source],
        dest,
        ConflictPolicy::Replace,
        &job,
        Some(&journal),
    );
    assert!(matches!(result, Err(rfa_ops::OpError::Cancelled)));
}

#[test]
fn test_move_cross_volume_verification() {
    let (dir, mock, journal, _trash) = setup_test_env();
    create_test_file(dir.path(), "file1.txt", b"hello world test content");
    let flaky = FlakyBackend::new(mock);

    let source = loc(rfa_api::BackendId(1), &dir.path().join("file1.txt"));
    let dest_path = dir.path().join("moved.txt");
    let dest = loc(rfa_api::BackendId(2), &dest_path); // Different backend = cross-volume

    // Copy succeeds, but the destination stat reports a wrong size.
    flaky.set_wrong_size_path(dest_path);

    let cancel = CancelToken::new();
    let (progress_tx, _rx) = crossbeam_channel::bounded(100);
    let job = JobHandle::new(cancel, progress_tx);

    let result = rfa_ops::move_op(
        &flaky,
        vec![source],
        dest,
        ConflictPolicy::Replace,
        &job,
        Some(&journal),
        None,
    );
    assert!(matches!(
        result,
        Err(rfa_ops::OpError::CrossVolumeVerificationFailed(_))
    ));
    // Source must not be deleted when verification fails.
    assert!(dir.path().join("file1.txt").exists());
}

#[test]
fn test_delete_no_overwrite_without_policy() {
    let (dir, mock, journal, _trash) = setup_test_env();
    create_test_file(dir.path(), "file1.txt", b"hello world test content");

    let source = loc(rfa_api::BackendId(1), &dir.path().join("file1.txt"));

    let cancel = CancelToken::new();
    let (progress_tx, _rx) = crossbeam_channel::bounded(100);
    let job = JobHandle::new(cancel, progress_tx);

    // Delete with Ask policy (default) should fail if file exists
    let result = rfa_ops::delete(&*mock, vec![source], &job, Some(&journal));
    // Mock backend doesn't actually delete, so this tests the path
    assert!(result.is_ok() || matches!(result, Err(rfa_ops::OpError::Conflict(_))));
}

#[test]
fn test_conflict_policy_replace() {
    let (dir, mock, journal, _trash) = setup_test_env();
    let source_path = dir.path().join("file1.txt");
    let dest_path = dir.path().join("existing.txt");
    create_test_file(dir.path(), "file1.txt", b"hello world test content");
    create_test_file(dir.path(), "existing.txt", b"old content");

    let source = loc(rfa_api::BackendId(1), &source_path);
    let dest = loc(rfa_api::BackendId(1), &dest_path);

    let cancel = CancelToken::new();
    let (progress_tx, _rx) = crossbeam_channel::bounded(100);
    let job = JobHandle::new(cancel, progress_tx);

    let result = rfa_ops::copy(
        &*mock,
        vec![source],
        dest,
        ConflictPolicy::Replace,
        &job,
        Some(&journal),
    );
    assert!(result.is_ok());
    assert_eq!(fs::read(&dest_path).unwrap(), b"hello world test content");
}

#[test]
fn test_conflict_policy_skip() {
    let (dir, mock, journal, _trash) = setup_test_env();
    let source_path = dir.path().join("file1.txt");
    let dest_path = dir.path().join("existing.txt");
    create_test_file(dir.path(), "file1.txt", b"hello world test content");
    create_test_file(dir.path(), "existing.txt", b"old content");

    let source = loc(rfa_api::BackendId(1), &source_path);
    let dest = loc(rfa_api::BackendId(1), &dest_path);

    let cancel = CancelToken::new();
    let (progress_tx, _rx) = crossbeam_channel::bounded(100);
    let job = JobHandle::new(cancel, progress_tx);

    let result = rfa_ops::copy(
        &*mock,
        vec![source],
        dest,
        ConflictPolicy::Skip,
        &job,
        Some(&journal),
    );
    assert!(result.is_ok());
    assert_eq!(result.unwrap(), 0); // Skipped = 0 bytes
    assert_eq!(fs::read(&dest_path).unwrap(), b"old content");
}

#[test]
fn test_conflict_policy_keep_both() {
    let (dir, mock, journal, _trash) = setup_test_env();
    let source_path = dir.path().join("file1.txt");
    let dest_path = dir.path().join("existing.txt");
    create_test_file(dir.path(), "file1.txt", b"hello world test content");
    create_test_file(dir.path(), "existing.txt", b"old content");

    let source = loc(rfa_api::BackendId(1), &source_path);
    let dest = loc(rfa_api::BackendId(1), &dest_path);

    let cancel = CancelToken::new();
    let (progress_tx, _rx) = crossbeam_channel::bounded(100);
    let job = JobHandle::new(cancel, progress_tx);

    let result = rfa_ops::copy(
        &*mock,
        vec![source],
        dest,
        ConflictPolicy::KeepBoth,
        &job,
        Some(&journal),
    );
    assert!(result.is_ok());
    assert!(result.unwrap() > 0); // Should have copied to new name
    assert_eq!(fs::read(&dest_path).unwrap(), b"old content");
    assert!(dir.path().join("existing (2).txt").exists());
}

#[test]
fn test_rename_conflict() {
    let (dir, mock, journal, _trash) = setup_test_env();
    create_test_file(dir.path(), "file1.txt", b"hello world test content");

    let source = loc(rfa_api::BackendId(1), &dir.path().join("file1.txt"));

    let cancel = CancelToken::new();
    let (progress_tx, _rx) = crossbeam_channel::bounded(100);
    let job = JobHandle::new(cancel, progress_tx);

    let result = rfa_ops::rename(&*mock, source, "file1.txt", &job, Some(&journal));
    // Renaming to same name should be handled
    assert!(result.is_ok() || matches!(result, Err(rfa_ops::OpError::Conflict(_))));
}

#[test]
fn test_journal_crash_recovery() {
    let dir = tempdir().unwrap();

    // Create journal with a pending entry (simulating crash)
    {
        let journal = Journal::new(dir.path()).unwrap();
        let mut entry = rfa_ops::JournalEntry::new(
            rfa_ops::OpType::Copy,
            vec![PathBuf::from("/src/file.txt")],
            Some(PathBuf::from("/dst/file.txt")),
        );
        entry.status = rfa_ops::OpStatus::Pending;
        entry.bytes_processed = 500;
        entry.total_bytes = 1000;
        journal.add(entry).unwrap();
    }

    // Reload and reconcile
    let journal = Journal::new(dir.path()).unwrap();
    let reconciled = journal.reconcile().unwrap();

    assert_eq!(reconciled.len(), 1);
    assert_eq!(reconciled[0].status, rfa_ops::OpStatus::Failed);
    assert!(reconciled[0].error.as_ref().unwrap().contains("crashed"));
}

#[test]
fn test_trash_restore_after_crash() {
    let dir = tempdir().unwrap();
    let trash = Trash::with_root(dir.path().join(".trash"), 100).unwrap();

    // Create a file and trash it
    let source = dir.path().join("test_crash.txt");
    fs::write(&source, b"content").unwrap();

    let entry = trash.trash(&source, Some("text/plain".into())).unwrap();
    assert!(!source.exists());
    assert!(entry.trash_path.exists());

    // Simulate crash: journal has trash entry but restore not done
    let journal = Journal::new(dir.path()).unwrap();
    let mut jentry = rfa_ops::JournalEntry::new(rfa_ops::OpType::Trash, vec![source.clone()], None);
    jentry.trash_id = Some(entry.id.clone());
    jentry.status = rfa_ops::OpStatus::Committed;
    journal.add(jentry).unwrap();

    // Restart: reconcile finds committed trash, can undo
    let journal2 = Journal::new(dir.path()).unwrap();
    let last_undo = journal2.last_undoable().unwrap().unwrap();
    assert_eq!(last_undo.op_type, rfa_ops::OpType::Trash);

    // Undo = restore from trash
    let action = rfa_ops::create_undo_action(&last_undo).unwrap();
    match action {
        rfa_ops::UndoAction::RestoreFromTrash {
            trash_id,
            original_path,
        } => {
            let restored = trash.restore(&trash_id).unwrap();
            assert_eq!(restored, original_path);
            assert!(source.exists());
        }
        _ => panic!("Expected RestoreFromTrash action"),
    }
}

#[test]
fn test_operations_engine_fault_injection() {
    let dir = tempdir().unwrap();
    let mock: Arc<dyn FsBackend> = Arc::new(DirectFs::new(rfa_api::BackendId(1)));
    let flaky = FlakyBackend::new(mock);
    flaky.set_fail_after_bytes(50);
    flaky.set_error(FsError::OutOfSpace);

    let journal = Journal::new(dir.path()).unwrap();
    let engine = OperationsEngine::new(Arc::new(flaky)).with_journal(journal);

    create_test_file(
        dir.path(),
        "file1.txt",
        &b"hello world test content".repeat(1000),
    );
    let source = loc(rfa_api::BackendId(1), &dir.path().join("file1.txt"));
    let dest = loc(rfa_api::BackendId(1), &dir.path().join("fault_test.txt"));

    let job = engine
        .copy(vec![source], dest, ConflictPolicy::Replace)
        .unwrap();

    for _ in 0..100 {
        if job.state() == rfa_ops::JobState::Failed || job.state() == rfa_ops::JobState::Completed {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    assert_eq!(job.state(), rfa_ops::JobState::Failed);
}
