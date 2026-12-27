//! DL-2 regression tests: copy undo/redo must be lossless when Replace
//! overwrites an existing destination, and must stay safe for non-replace
//! copies, KeepBoth and Skip.

use rfa_api::{BackendId, Location};
use rfa_fs::DirectFs;
use rfa_ops::{ConflictPolicy, JobHandle, JobState, Journal, OpStatus, OperationsEngine};
use std::fs::{self, File};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tempfile::tempdir;

fn loc(backend: BackendId, path: &Path) -> Location {
    Location::new(backend, path)
}

fn wait_for_job(job: &JobHandle) -> JobState {
    for _ in 0..400 {
        let state = job.state();
        if matches!(
            state,
            JobState::Completed | JobState::Failed | JobState::Cancelled
        ) {
            return state;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    job.state()
}

fn engine_in(root: &Path) -> (OperationsEngine, Journal) {
    let journal = Journal::new(&root.join("journal")).unwrap();
    let engine =
        OperationsEngine::new(Arc::new(DirectFs::new(BackendId(1)))).with_journal(journal.clone());
    (engine, journal)
}

fn file_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn copy_replace_undo_restores_content_and_metadata() {
    let dir = tempdir().unwrap();
    let files = dir.path().join("files");
    fs::create_dir(&files).unwrap();
    let (engine, journal) = engine_in(dir.path());

    let source = files.join("source.txt");
    let dest = files.join("doc.txt");
    fs::write(&source, b"new copy payload").unwrap();
    fs::write(&dest, b"original payload").unwrap();

    let original_modified = SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
    File::options()
        .write(true)
        .open(&dest)
        .unwrap()
        .set_modified(original_modified)
        .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dest, fs::Permissions::from_mode(0o640)).unwrap();
    }
    let before = fs::metadata(&dest).unwrap();

    let job = engine
        .copy(
            vec![loc(BackendId(1), &source)],
            loc(BackendId(1), &dest),
            ConflictPolicy::Replace,
        )
        .unwrap();
    assert_eq!(wait_for_job(&job), JobState::Completed);
    assert_eq!(fs::read(&dest).unwrap(), b"new copy payload");

    let undo = engine.undo().unwrap();
    assert_eq!(wait_for_job(&undo), JobState::Completed);

    assert_eq!(fs::read(&dest).unwrap(), b"original payload");
    let after = fs::metadata(&dest).unwrap();
    assert_eq!(after.modified().unwrap(), before.modified().unwrap());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(after.permissions().mode() & 0o777, 0o640);
    }
    // The staging backup was consumed by undo, leaving only the real files.
    assert_eq!(file_names(&files), vec!["doc.txt", "source.txt"]);
    assert_eq!(journal.list().unwrap().len(), 1);
}

#[test]
fn copy_replace_redo_undo_cycles_restore_original_each_time() {
    let dir = tempdir().unwrap();
    let files = dir.path().join("files");
    fs::create_dir(&files).unwrap();
    let (engine, journal) = engine_in(dir.path());

    let source = files.join("source.txt");
    let dest = files.join("doc.txt");
    fs::write(&source, b"replacement").unwrap();
    fs::write(&dest, b"original").unwrap();
    let original_modified = SystemTime::UNIX_EPOCH + Duration::from_secs(1_500_000_000);
    File::options()
        .write(true)
        .open(&dest)
        .unwrap()
        .set_modified(original_modified)
        .unwrap();
    let before = fs::metadata(&dest).unwrap();

    let job = engine
        .copy(
            vec![loc(BackendId(1), &source)],
            loc(BackendId(1), &dest),
            ConflictPolicy::Replace,
        )
        .unwrap();
    assert_eq!(wait_for_job(&job), JobState::Completed);
    let undo = engine.undo().unwrap();
    assert_eq!(wait_for_job(&undo), JobState::Completed);
    assert_eq!(fs::read(&dest).unwrap(), b"original");

    for _ in 0..2 {
        let redo = engine.redo(ConflictPolicy::Replace).unwrap();
        assert_eq!(wait_for_job(&redo), JobState::Completed);
        assert_eq!(fs::read(&dest).unwrap(), b"replacement");
        // Redo reuses the original journal entry instead of duplicating it.
        assert_eq!(journal.list().unwrap().len(), 1);

        let undo = engine.undo().unwrap();
        assert_eq!(wait_for_job(&undo), JobState::Completed);
        assert_eq!(fs::read(&dest).unwrap(), b"original");
        let after = fs::metadata(&dest).unwrap();
        assert_eq!(after.modified().unwrap(), before.modified().unwrap());
    }

    assert_eq!(file_names(&files), vec!["doc.txt", "source.txt"]);
    assert_eq!(journal.list().unwrap()[0].status, OpStatus::RolledBack);
}

#[test]
fn non_replace_copy_undo_still_removes_destination() {
    let dir = tempdir().unwrap();
    let files = dir.path().join("files");
    fs::create_dir(&files).unwrap();
    let (engine, journal) = engine_in(dir.path());

    let source = files.join("source.txt");
    let dest = files.join("new.txt");
    fs::write(&source, b"copied data").unwrap();

    let job = engine
        .copy(
            vec![loc(BackendId(1), &source)],
            loc(BackendId(1), &dest),
            ConflictPolicy::Ask,
        )
        .unwrap();
    assert_eq!(wait_for_job(&job), JobState::Completed);
    assert_eq!(fs::read(&dest).unwrap(), b"copied data");

    let undo = engine.undo().unwrap();
    assert_eq!(wait_for_job(&undo), JobState::Completed);
    assert!(!dest.exists());
    assert!(source.exists());
    assert_eq!(journal.list().unwrap().len(), 1);

    let redo = engine.redo(ConflictPolicy::Ask).unwrap();
    assert_eq!(wait_for_job(&redo), JobState::Completed);
    assert_eq!(fs::read(&dest).unwrap(), b"copied data");
    assert_eq!(journal.list().unwrap().len(), 1);

    let undo = engine.undo().unwrap();
    assert_eq!(wait_for_job(&undo), JobState::Completed);
    assert!(!dest.exists());
    assert_eq!(file_names(&files), vec!["source.txt"]);
}

#[test]
fn copy_replace_directory_undo_restores_original_tree() {
    let dir = tempdir().unwrap();
    let files = dir.path().join("files");
    fs::create_dir(&files).unwrap();
    let (engine, _journal) = engine_in(dir.path());

    let source = files.join("newdir");
    let dest = files.join("olddir");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&dest).unwrap();
    fs::create_dir(dest.join("nested")).unwrap();
    fs::write(source.join("fresh.txt"), b"fresh").unwrap();
    fs::write(dest.join("keep.txt"), b"old top").unwrap();
    fs::write(dest.join("nested").join("deep.txt"), b"old deep").unwrap();

    let job = engine
        .copy(
            vec![loc(BackendId(1), &source)],
            loc(BackendId(1), &dest),
            ConflictPolicy::Replace,
        )
        .unwrap();
    assert_eq!(wait_for_job(&job), JobState::Completed);
    assert_eq!(fs::read(dest.join("fresh.txt")).unwrap(), b"fresh");
    assert!(!dest.join("keep.txt").exists());

    let undo = engine.undo().unwrap();
    assert_eq!(wait_for_job(&undo), JobState::Completed);
    assert_eq!(fs::read(dest.join("keep.txt")).unwrap(), b"old top");
    assert_eq!(
        fs::read(dest.join("nested").join("deep.txt")).unwrap(),
        b"old deep"
    );
    assert!(!dest.join("fresh.txt").exists());

    let redo = engine.redo(ConflictPolicy::Replace).unwrap();
    assert_eq!(wait_for_job(&redo), JobState::Completed);
    assert_eq!(fs::read(dest.join("fresh.txt")).unwrap(), b"fresh");
    assert!(!dest.join("keep.txt").exists());

    let undo = engine.undo().unwrap();
    assert_eq!(wait_for_job(&undo), JobState::Completed);
    assert_eq!(fs::read(dest.join("keep.txt")).unwrap(), b"old top");
    assert_eq!(file_names(&files), vec!["newdir", "olddir"]);
}

#[test]
fn keep_both_copy_and_undo_leave_existing_destination_untouched() {
    let dir = tempdir().unwrap();
    let files = dir.path().join("files");
    fs::create_dir(&files).unwrap();
    let (engine, _journal) = engine_in(dir.path());

    let source = files.join("source.txt");
    let dest = files.join("existing.txt");
    let kept = files.join("existing (2).txt");
    fs::write(&source, b"new").unwrap();
    fs::write(&dest, b"old").unwrap();

    let job = engine
        .copy(
            vec![loc(BackendId(1), &source)],
            loc(BackendId(1), &dest),
            ConflictPolicy::KeepBoth,
        )
        .unwrap();
    assert_eq!(wait_for_job(&job), JobState::Completed);
    assert_eq!(fs::read(&dest).unwrap(), b"old");
    assert_eq!(fs::read(&kept).unwrap(), b"new");

    let undo = engine.undo().unwrap();
    assert_eq!(wait_for_job(&undo), JobState::Completed);
    assert_eq!(fs::read(&dest).unwrap(), b"old");
    assert!(!kept.exists());

    let redo = engine.redo(ConflictPolicy::KeepBoth).unwrap();
    assert_eq!(wait_for_job(&redo), JobState::Completed);
    assert_eq!(fs::read(&dest).unwrap(), b"old");
    assert_eq!(fs::read(&kept).unwrap(), b"new");

    let undo = engine.undo().unwrap();
    assert_eq!(wait_for_job(&undo), JobState::Completed);
    assert_eq!(fs::read(&dest).unwrap(), b"old");
    assert!(!kept.exists());
}

#[test]
fn copy_replace_undo_works_after_journal_reload() {
    let dir = tempdir().unwrap();
    let files = dir.path().join("files");
    fs::create_dir(&files).unwrap();
    let journal_dir = dir.path().join("journal");
    let source = files.join("source.txt");
    let dest = files.join("doc.txt");
    fs::write(&source, b"new").unwrap();
    fs::write(&dest, b"old").unwrap();

    {
        let journal = Journal::new(&journal_dir).unwrap();
        let engine =
            OperationsEngine::new(Arc::new(DirectFs::new(BackendId(1)))).with_journal(journal);
        let job = engine
            .copy(
                vec![loc(BackendId(1), &source)],
                loc(BackendId(1), &dest),
                ConflictPolicy::Replace,
            )
            .unwrap();
        assert_eq!(wait_for_job(&job), JobState::Completed);
    }

    // New process: reload the journal and undo the persisted entry.
    let journal = Journal::new(&journal_dir).unwrap();
    assert!(journal.reconcile().unwrap().is_empty());
    let engine = OperationsEngine::new(Arc::new(DirectFs::new(BackendId(1)))).with_journal(journal);
    let undo = engine.undo().unwrap();
    assert_eq!(wait_for_job(&undo), JobState::Completed);
    assert_eq!(fs::read(&dest).unwrap(), b"old");
    assert_eq!(file_names(&files), vec!["doc.txt", "source.txt"]);
}

#[test]
fn skip_copy_leaves_both_files_untouched_and_is_not_undoable() {
    let dir = tempdir().unwrap();
    let files = dir.path().join("files");
    fs::create_dir(&files).unwrap();
    let (engine, journal) = engine_in(dir.path());

    let source = files.join("source.txt");
    let dest = files.join("existing.txt");
    fs::write(&source, b"new").unwrap();
    fs::write(&dest, b"old").unwrap();

    let job = engine
        .copy(
            vec![loc(BackendId(1), &source)],
            loc(BackendId(1), &dest),
            ConflictPolicy::Skip,
        )
        .unwrap();
    assert_eq!(wait_for_job(&job), JobState::Completed);
    assert_eq!(fs::read(&source).unwrap(), b"new");
    assert_eq!(fs::read(&dest).unwrap(), b"old");
    assert!(!engine.can_undo());
    assert!(!engine.can_redo());

    let entries = journal.list().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].status, OpStatus::Committed);
    assert!(entries[0].destination.is_none());
    assert_eq!(file_names(&files), vec!["existing.txt", "source.txt"]);
}
