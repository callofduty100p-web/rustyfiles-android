//! Regression tests for BUG-4/BUG-5 contract fixes.

use rfa_api::{BackendId, CancelToken, FsBackend};
use rfa_fs::DirectFs;
use rfa_ops::{
    JobHandle, JobState, Journal, JournalEntry, OpType, OperationsEngine, Trash, create_undo_action,
};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tempfile::tempdir;

fn loc(backend: BackendId, path: &std::path::Path) -> rfa_api::Location {
    rfa_api::Location::new(backend, path)
}

#[test]
fn job_cancelled_state_is_sticky_and_error_is_exposed() {
    let (tx, _rx) = crossbeam_channel::bounded(4);
    let token = CancelToken::new();
    let job = JobHandle::new(token.clone(), tx);

    job.cancel();
    assert_eq!(job.state(), JobState::Cancelled);
    // A worker finishing after cancellation must not overwrite Cancelled.
    job.set_state(JobState::Completed);
    assert_eq!(job.state(), JobState::Cancelled);
    job.set_state(JobState::Failed);
    assert_eq!(job.state(), JobState::Cancelled);

    // A failing job records its error before switching to Failed.
    let (tx2, _rx2) = crossbeam_channel::bounded(4);
    let job2 = JobHandle::new(CancelToken::new(), tx2);
    job2.set_error("disk full");
    job2.set_state(JobState::Failed);
    assert_eq!(job2.state(), JobState::Failed);
    assert_eq!(job2.error().as_deref(), Some("disk full"));

    // Cancelling a finished job must not erase its terminal state.
    let job3 = JobHandle::new(CancelToken::new(), crossbeam_channel::bounded(1).0);
    job3.set_state(JobState::Completed);
    job3.cancel();
    assert_eq!(job3.state(), JobState::Completed);
}

#[test]
fn engine_job_failure_surfaces_error() {
    let dir = tempdir().unwrap();
    let backend: Arc<dyn FsBackend> = Arc::new(DirectFs::new(BackendId(1)));
    let engine = OperationsEngine::new(backend);
    // An invalid name makes the mkdir body fail inside the job thread.
    let job = engine
        .mkdir(loc(BackendId(1), dir.path()), "bad/name")
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if job.state() == JobState::Failed {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "job did not reach Failed (state {:?})",
            job.state()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        job.error().is_some(),
        "failed job must expose its error message"
    );
}

#[test]
fn hard_delete_journal_entry_is_not_advertised_as_undoable() {
    let dir = tempdir().unwrap();
    let journal = Journal::new(dir.path()).unwrap();
    let mut entry = JournalEntry::new(OpType::Delete, vec![dir.path().join("gone")], None);
    entry.trash_id = None;
    let id = journal.add(entry.clone()).unwrap();
    journal.commit(&id).unwrap();

    // Hard delete has no trash entry to restore, so it must not be offered as undoable.
    assert!(
        journal.last_undoable().unwrap().is_none(),
        "non-undoable delete must not be returned by last_undoable"
    );
    let err = create_undo_action(&entry).unwrap_err().to_string();
    assert!(
        err.contains("not undoable"),
        "unexpected error message: {err}"
    );
}

#[test]
fn trash_restore_conflict_picks_unique_name_and_never_overwrites() {
    let dir = tempdir().unwrap();
    let trash = Trash::with_root(dir.path().join("trash"), 100).unwrap();
    let files = dir.path().join("files");
    std::fs::create_dir_all(&files).unwrap();
    let original = files.join("notes.txt");
    std::fs::write(&original, b"trashed-copy").unwrap();
    let entry = trash.trash(&original, None).unwrap();
    // Recreate a file at the original path after trashing.
    std::fs::write(&original, b"new-copy").unwrap();

    let restored = trash.restore(&entry.id).unwrap();
    assert_ne!(restored, original);
    assert_eq!(std::fs::read(&original).unwrap(), b"new-copy");
    assert_eq!(std::fs::read(&restored).unwrap(), b"trashed-copy");
}
