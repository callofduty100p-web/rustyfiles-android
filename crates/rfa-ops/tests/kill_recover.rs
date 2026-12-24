//! Kill-and-recover tests: simulate process death at each journal step.

use std::fs;
use std::path::PathBuf;
use rfa_api::{BackendId, CancelToken, Location};
use rfa_fs::DirectFs;
use rfa_ops::{
    ConflictPolicy, Journal, JournalEntry, OpStatus, OpType, Trash, OperationsEngine,
    create_undo_action, execute_undo,
};
use std::sync::Arc;
use tempfile::tempdir;

/// Simulates a crash by dropping the journal without committing.
fn simulate_crash_at_step(journal_dir: &std::path::Path, step: CrashStep) {
    let journal = Journal::new(journal_dir).unwrap();

    match step {
        CrashStep::BeforeAnyOperation => {
            // No entries added
        }
        CrashStep::AfterAddPending => {
            let mut entry = JournalEntry::new(
                OpType::Copy,
                vec![PathBuf::from("/src/file.txt")],
                Some(PathBuf::from("/dst/file.txt")),
            );
            entry.status = OpStatus::Pending;
            journal.add(entry).unwrap();
        }
        CrashStep::AfterPartialProgress => {
            let mut entry = JournalEntry::new(
                OpType::Copy,
                vec![PathBuf::from("/src/file.txt")],
                Some(PathBuf::from("/dst/file.txt")),
            );
            entry.status = OpStatus::Pending;
            entry.bytes_processed = 512;
            entry.total_bytes = 1024;
            journal.add(entry).unwrap();
        }
        CrashStep::AfterCommit => {
            let mut entry = JournalEntry::new(
                OpType::Copy,
                vec![PathBuf::from("/src/file.txt")],
                Some(PathBuf::from("/dst/file.txt")),
            );
            entry.status = OpStatus::Committed;
            entry.bytes_processed = 1024;
            entry.total_bytes = 1024;
            let id = journal.add(entry).unwrap();
            journal.commit(&id).unwrap();
        }
        CrashStep::AfterRollback => {
            let mut entry = JournalEntry::new(
                OpType::Copy,
                vec![PathBuf::from("/src/file.txt")],
                Some(PathBuf::from("/dst/file.txt")),
            );
            entry.status = OpStatus::RolledBack;
            let id = journal.add(entry).unwrap();
            journal.rollback(&id).unwrap();
        }
        CrashStep::AfterTrashCommit => {
            let mut entry = JournalEntry::new(
                OpType::Trash,
                vec![PathBuf::from("/src/file.txt")],
                None,
            );
            entry.trash_id = Some("trash-123".into());
            entry.status = OpStatus::Committed;
            let id = journal.add(entry).unwrap();
            journal.commit(&id).unwrap();
        }
        CrashStep::AfterMoveCommit => {
            let mut entry = JournalEntry::new(
                OpType::Move,
                vec![PathBuf::from("/src/file.txt")],
                Some(PathBuf::from("/dst/file.txt")),
            );
            entry.status = OpStatus::Committed;
            let id = journal.add(entry).unwrap();
            journal.commit(&id).unwrap();
        }
        CrashStep::AfterDeleteCommit => {
            let mut entry = JournalEntry::new(
                OpType::Delete,
                vec![PathBuf::from("/src/file.txt")],
                None,
            );
            entry.status = OpStatus::Committed;
            let id = journal.add(entry).unwrap();
            journal.commit(&id).unwrap();
        }
        CrashStep::AfterRenameCommit => {
            let mut entry = JournalEntry::new(
                OpType::Rename,
                vec![PathBuf::from("/src/old.txt")],
                Some(PathBuf::from("/src/new.txt")),
            );
            entry.old_name = Some("old.txt".into());
            entry.status = OpStatus::Committed;
            let id = journal.add(entry).unwrap();
            journal.commit(&id).unwrap();
        }
        CrashStep::AfterMkdirCommit => {
            let mut entry = JournalEntry::new(
                OpType::Mkdir,
                vec![],
                Some(PathBuf::from("/src/newdir")),
            );
            entry.status = OpStatus::Committed;
            let id = journal.add(entry).unwrap();
            journal.commit(&id).unwrap();
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum CrashStep {
    BeforeAnyOperation,
    AfterAddPending,
    AfterPartialProgress,
    AfterCommit,
    AfterRollback,
    AfterTrashCommit,
    AfterMoveCommit,
    AfterDeleteCommit,
    AfterRenameCommit,
    AfterMkdirCommit,
}

#[test]
fn test_recover_before_any_operation() {
    let dir = tempdir().unwrap();
    simulate_crash_at_step(dir.path(), CrashStep::BeforeAnyOperation);

    let journal = Journal::new(dir.path()).unwrap();
    let reconciled = journal.reconcile().unwrap();

    assert_eq!(reconciled.len(), 0);
    assert_eq!(journal.list().unwrap().len(), 0);
}

#[test]
fn test_recover_after_add_pending() {
    let dir = tempdir().unwrap();
    simulate_crash_at_step(dir.path(), CrashStep::AfterAddPending);

    let journal = Journal::new(dir.path()).unwrap();
    let reconciled = journal.reconcile().unwrap();

    assert_eq!(reconciled.len(), 1);
    assert_eq!(reconciled[0].status, OpStatus::Failed);
    assert!(reconciled[0].error.as_ref().unwrap().contains("crashed"));
}

#[test]
fn test_recover_after_partial_progress() {
    let dir = tempdir().unwrap();
    simulate_crash_at_step(dir.path(), CrashStep::AfterPartialProgress);

    let journal = Journal::new(dir.path()).unwrap();
    let reconciled = journal.reconcile().unwrap();

    assert_eq!(reconciled.len(), 1);
    assert_eq!(reconciled[0].status, OpStatus::Failed);
    assert_eq!(reconciled[0].bytes_processed, 512);
}

#[test]
fn test_recover_after_commit() {
    let dir = tempdir().unwrap();
    simulate_crash_at_step(dir.path(), CrashStep::AfterCommit);

    let journal = Journal::new(dir.path()).unwrap();
    let reconciled = journal.reconcile().unwrap();

    // Committed entries should not be reconciled
    assert_eq!(reconciled.len(), 0);

    // But should be available for undo
    let last_undo = journal.last_undoable().unwrap();
    assert!(last_undo.is_some());
    assert_eq!(last_undo.unwrap().status, OpStatus::Committed);
}

#[test]
fn test_recover_after_rollback() {
    let dir = tempdir().unwrap();
    simulate_crash_at_step(dir.path(), CrashStep::AfterRollback);

    let journal = Journal::new(dir.path()).unwrap();
    let reconciled = journal.reconcile().unwrap();

    assert_eq!(reconciled.len(), 0);

    // Should be available for redo
    let last_redo = journal.last_redoable().unwrap();
    assert!(last_redo.is_some());
    assert_eq!(last_redo.unwrap().status, OpStatus::RolledBack);
}

#[test]
fn test_recover_trash_operation() {
    let dir = tempdir().unwrap();
    let trash = Trash::with_root(dir.path().join(".trash"), 100).unwrap();

    // Create and trash a file
    let source = dir.path().join("trash_test.txt");
    fs::write(&source, b"trash content").unwrap();

    let trash_entry = trash.trash(&source, Some("text/plain".into())).unwrap();
    assert!(!source.exists());

    // Simulate crash after trash commit
    simulate_crash_at_step(dir.path(), CrashStep::AfterTrashCommit);

    let journal = Journal::new(dir.path()).unwrap();
    let last_undo = journal.last_undoable().unwrap().unwrap();
    assert_eq!(last_undo.op_type, OpType::Trash);

    // Undo should restore from trash
    let action = create_undo_action(&last_undo).unwrap();
    let mock = Arc::new(DirectFs::new(rfa_api::BackendId(1)));
    let cancel = CancelToken::new();
    let (tx, _rx) = crossbeam_channel::bounded(100);
    let job = rfa_ops::JobHandle::new(cancel, tx);

    execute_undo(&*mock, action, &job, Some(&journal), Some(&trash)).unwrap();

    // File should be restored
    assert!(source.exists());
    assert_eq!(fs::read_to_string(&source).unwrap(), "trash content");
}

#[test]
fn test_recover_move_operation() {
    let dir = tempdir().unwrap();
    simulate_crash_at_step(dir.path(), CrashStep::AfterMoveCommit);

    let journal = Journal::new(dir.path()).unwrap();
    let last_undo = journal.last_undoable().unwrap().unwrap();
    assert_eq!(last_undo.op_type, OpType::Move);

    let action = create_undo_action(&last_undo).unwrap();
    match action {
        rfa_ops::UndoAction::MoveBack { from, to } => {
            assert_eq!(from, PathBuf::from("/dst/file.txt"));
            assert_eq!(to, PathBuf::from("/src/file.txt"));
        }
        _ => panic!("Expected MoveBack action"),
    }
}

#[test]
fn test_recover_delete_operation() {
    let dir = tempdir().unwrap();
    simulate_crash_at_step(dir.path(), CrashStep::AfterDeleteCommit);

    let journal = Journal::new(dir.path()).unwrap();
    let last_undo = journal.last_undoable().unwrap().unwrap();
    assert_eq!(last_undo.op_type, OpType::Delete);

    let action = create_undo_action(&last_undo).unwrap();
    match action {
        rfa_ops::UndoAction::RestoreFromTrash { trash_id, original_path } => {
            assert_eq!(trash_id, "trash-123");
            assert_eq!(original_path, PathBuf::from("/src/file.txt"));
        }
        _ => panic!("Expected RestoreFromTrash action"),
    }
}

#[test]
fn test_recover_rename_operation() {
    let dir = tempdir().unwrap();
    simulate_crash_at_step(dir.path(), CrashStep::AfterRenameCommit);

    let journal = Journal::new(dir.path()).unwrap();
    let last_undo = journal.last_undoable().unwrap().unwrap();
    assert_eq!(last_undo.op_type, OpType::Rename);

    let action = create_undo_action(&last_undo).unwrap();
    match action {
        rfa_ops::UndoAction::RenameBack { path, old_name } => {
            assert_eq!(path, PathBuf::from("/src/new.txt"));
            assert_eq!(old_name, "old.txt");
        }
        _ => panic!("Expected RenameBack action"),
    }
}

#[test]
fn test_recover_mkdir_operation() {
    let dir = tempdir().unwrap();
    simulate_crash_at_step(dir.path(), CrashStep::AfterMkdirCommit);

    let journal = Journal::new(dir.path()).unwrap();
    let last_undo = journal.last_undoable().unwrap().unwrap();
    assert_eq!(last_undo.op_type, OpType::Mkdir);

    let action = create_undo_action(&last_undo).unwrap();
    match action {
        rfa_ops::UndoAction::Delete { paths } => {
            assert_eq!(paths.len(), 1);
            assert_eq!(paths[0], PathBuf::from("/src/newdir"));
        }
        _ => panic!("Expected Delete action"),
    }
}

#[test]
fn test_journal_persists_across_restarts() {
    let dir = tempdir().unwrap();

    // First "session"
    {
        let journal = Journal::new(dir.path()).unwrap();
        let entry = JournalEntry::new(
            OpType::Copy,
            vec![PathBuf::from("/a.txt")],
            Some(PathBuf::from("/b.txt")),
        );
        journal.add(entry).unwrap();
    }

    // Second "session" - reload
    {
        let journal = Journal::new(dir.path()).unwrap();
        let entries = journal.list().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].op_type, OpType::Copy);
    }

    // Third "session" - modify
    {
        let journal = Journal::new(dir.path()).unwrap();
        let entries = journal.list().unwrap();
        let id = entries[0].id.clone();
        journal.commit(&id).unwrap();
    }

    // Fourth "session" - verify commit persisted
    {
        let journal = Journal::new(dir.path()).unwrap();
        let entries = journal.list().unwrap();
        assert_eq!(entries[0].status, OpStatus::Committed);
    }
}

#[test]
fn test_concurrent_journal_access() {
    let dir = tempdir().unwrap();
    let journal = Arc::new(Journal::new(dir.path()).unwrap());

    let handles: Vec<_> = (0..10)
        .map(|i| {
            let j = journal.clone();
            std::thread::spawn(move || {
                let entry = JournalEntry::new(
                    OpType::Copy,
                    vec![PathBuf::from(format!("/src/file{}.txt", i))],
                    Some(PathBuf::from(format!("/dst/file{}.txt", i))),
                );
                j.add(entry).unwrap();
            })
        })
        .collect();

    for h in handles {
        h.join().unwrap();
    }

    let entries = journal.list().unwrap();
    assert_eq!(entries.len(), 10);
}

#[test]
fn test_operations_engine_reconcile_on_startup() {
    let dir = tempdir().unwrap();
    let mock = Arc::new(DirectFs::new(BackendId(1)));

    // Simulate previous session with pending operations
    {
        let journal = Journal::new(dir.path()).unwrap();
        let mut entry = JournalEntry::new(
            OpType::Copy,
            vec![PathBuf::from("/src/file.txt")],
            Some(PathBuf::from("/dst/file.txt")),
        );
        entry.status = OpStatus::Pending;
        journal.add(entry).unwrap();

        let mut entry2 = JournalEntry::new(
            OpType::Move,
            vec![PathBuf::from("/src/file2.txt")],
            Some(PathBuf::from("/dst/file2.txt")),
        );
        entry2.status = OpStatus::Pending;
        journal.add(entry2).unwrap();
    }

    // New session: create engine and reconcile
    let journal = Journal::new(dir.path()).unwrap();
    let engine = OperationsEngine::new(mock)
        .with_journal(journal);

    let reconciled = engine.reconcile().unwrap();
    assert_eq!(reconciled.len(), 2);
    assert!(reconciled.iter().all(|e| e.status == OpStatus::Failed));
}

use crossbeam_channel;
use rfa_ops;