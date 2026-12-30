//! Regressions for data loss in move and undo. "Cross-volume" is forced by
//! giving the destination a different backend id over the same directory.

use std::fs;
use std::path::Path;

use rfa_api::{
    BackendId, CancelToken, FsBackend, FsError, Kind, ListingSink, Location, Meta, ReadAt, WriteAt,
};
use rfa_fs::DirectFs;
use rfa_ops::{
    ConflictPolicy, JobHandle, Journal, OpError, copy, create_undo_action, execute_undo, move_op,
};

fn at(backend: u16, path: &Path) -> Location {
    Location::new(BackendId(backend), path.as_os_str().to_owned())
}

fn job() -> JobHandle {
    let (tx, _rx) = crossbeam_channel::bounded(100);
    JobHandle::new(CancelToken::new(), tx)
}

/// Delegates to `DirectFs`, failing reads of files named `bad`.
struct FailingRead(DirectFs);

impl FsBackend for FailingRead {
    fn list(
        &self,
        at: &Location,
        sink: &mut dyn ListingSink,
        cancel: &CancelToken,
    ) -> Result<(), FsError> {
        self.0.list(at, sink, cancel)
    }
    fn stat(&self, at: &Location) -> Result<Meta, FsError> {
        self.0.stat(at)
    }
    fn open_read(&self, at: &Location) -> Result<Box<dyn ReadAt>, FsError> {
        if Path::new(&at.path).ends_with("bad") {
            return Err(FsError::PermissionDenied);
        }
        self.0.open_read(at)
    }
    fn create(&self, at: &Location, kind: Kind) -> Result<Box<dyn WriteAt>, FsError> {
        self.0.create(at, kind)
    }
    fn rename(&self, from: &Location, to: &Location) -> Result<(), FsError> {
        self.0.rename(from, to)
    }
    fn remove(&self, at: &Location) -> Result<(), FsError> {
        self.0.remove(at)
    }
}

#[cfg(unix)]
#[test]
fn cross_volume_move_never_deletes_uncopied_symlinks() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("a"), "a").unwrap();
    std::os::unix::fs::symlink("a", src.join("link")).unwrap();

    let result = move_op(
        &DirectFs::new(BackendId(1)),
        vec![at(1, &src)],
        at(2, &dir.path().join("dst")),
        ConflictPolicy::Ask,
        &job(),
        None,
        None,
    );
    assert!(result.is_err());
    assert!(src.join("link").symlink_metadata().is_ok());
    assert!(src.join("a").exists());
}

#[cfg(unix)]
#[test]
fn cross_volume_move_handles_non_utf8_names() {
    use std::os::unix::ffi::OsStrExt;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    let name = std::ffi::OsStr::from_bytes(b"caf\xe9");
    fs::write(src.join(name), "x").unwrap();
    let dst = dir.path().join("dst");

    move_op(
        &DirectFs::new(BackendId(1)),
        vec![at(1, &src)],
        at(2, &dst),
        ConflictPolicy::Ask,
        &job(),
        None,
        None,
    )
    .unwrap();
    assert_eq!(fs::read(dst.join(name)).unwrap(), b"x");
    assert!(!src.exists());
}

#[test]
fn failed_directory_copy_removes_partial_destination() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("good"), "1").unwrap();
    fs::write(src.join("bad"), "2").unwrap();
    let dst = dir.path().join("dst");

    let result = move_op(
        &FailingRead(DirectFs::new(BackendId(1))),
        vec![at(1, &src)],
        at(2, &dst),
        ConflictPolicy::Ask,
        &job(),
        None,
        None,
    );
    assert!(result.is_err());
    assert!(src.join("good").exists() && src.join("bad").exists());
    assert!(!dst.exists());
}

/// Undoes the latest journal entry, if there is one.
fn undo_last(fs: &DirectFs, journal: &Journal) -> Result<(), OpError> {
    match journal.last_undoable().unwrap() {
        Some(entry) => execute_undo(fs, create_undo_action(&entry)?, &job(), Some(journal), None),
        None => Ok(()),
    }
}

#[test]
fn undo_of_keep_both_never_touches_the_existing_file() {
    for (backend, policy) in [
        (1, ConflictPolicy::KeepBoth),
        (2, ConflictPolicy::KeepBoth),
        (1, ConflictPolicy::Skip),
    ] {
        for is_move in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let journal = Journal::new(dir.path()).unwrap();
            let fs_ = DirectFs::new(BackendId(1));
            let src = dir.path().join("new.txt");
            let dst = dir.path().join("kept.txt");
            fs::write(&src, "incoming").unwrap();
            fs::write(&dst, "precious").unwrap();

            let sources = vec![at(1, &src)];
            let target = at(backend, &dst);
            if is_move {
                move_op(&fs_, sources, target, policy, &job(), Some(&journal), None).unwrap();
            } else {
                copy(&fs_, sources, target, policy, &job(), Some(&journal)).unwrap();
            }
            let _ = undo_last(&fs_, &journal);

            let case = format!("backend {backend} {policy:?} move {is_move}");
            assert_eq!(fs::read(&dst).expect(&case), b"precious", "{case}");
            assert_eq!(fs::read(&src).expect(&case), b"incoming", "{case}");
        }
    }
}

#[test]
fn undo_move_does_not_overwrite_a_new_file_at_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let journal = Journal::new(dir.path()).unwrap();
    let fs_ = DirectFs::new(BackendId(1));
    let src = dir.path().join("a");
    let dst = dir.path().join("b");
    fs::write(&src, "old").unwrap();
    move_op(
        &fs_,
        vec![at(1, &src)],
        at(1, &dst),
        ConflictPolicy::Ask,
        &job(),
        Some(&journal),
        None,
    )
    .unwrap();
    fs::write(&src, "new").unwrap();

    assert!(undo_last(&fs_, &journal).is_err());
    assert_eq!(fs::read(&src).unwrap(), b"new");
    assert_eq!(fs::read(&dst).unwrap(), b"old");
}

#[test]
fn moving_several_sources_onto_one_replace_target_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a"), dir.path().join("b"));
    fs::write(&a, "a").unwrap();
    fs::write(&b, "b").unwrap();
    let result = move_op(
        &DirectFs::new(BackendId(1)),
        vec![at(1, &a), at(1, &b)],
        at(1, &dir.path().join("target")),
        ConflictPolicy::Replace,
        &job(),
        None,
        None,
    );
    assert!(result.is_err());
    assert!(a.exists() && b.exists());
}

#[test]
fn undo_mkdir_keeps_files_added_afterwards() {
    let dir = tempfile::tempdir().unwrap();
    let journal = Journal::new(dir.path()).unwrap();
    let fs_ = DirectFs::new(BackendId(1));
    let made = rfa_ops::mkdir(&fs_, at(1, dir.path()), "new", &job(), Some(&journal)).unwrap();
    let file = Path::new(&made.path).join("later");
    fs::write(&file, "keep").unwrap();

    assert!(undo_last(&fs_, &journal).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"keep");
}
