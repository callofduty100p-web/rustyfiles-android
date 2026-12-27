mod common;

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::time::{Duration, Instant};

use common::{RecordingSink, TempDir, direct_location};
use rfa_api::{BackendId, CancelToken, FsBackend, FsError, Kind, Location};
use rfa_fs::{DirectFs, child_location, invalid_name};

const BACKEND: BackendId = BackendId(2);

fn fs_backend() -> DirectFs {
    DirectFs::new(BACKEND).with_batch_size(8)
}

fn loc(path: &std::path::Path) -> Location {
    direct_location(path, BACKEND)
}

#[test]
fn list_uses_directory_types_and_emits_lazy_metadata() {
    let dir = TempDir::new("list");
    fs::create_dir(dir.join("sub")).unwrap();
    fs::write(dir.join("alpha.txt"), b"hello").unwrap();
    fs::write(dir.join("beta.bin"), vec![0u8; 1234]).unwrap();
    fs::write(dir.join(".hidden"), b"x").unwrap();

    let backend = fs_backend();
    let mut sink = RecordingSink::default();
    backend
        .list(&loc(dir.path()), &mut sink, &CancelToken::new())
        .unwrap();

    assert_eq!(sink.entries.len(), 4);
    let kinds: std::collections::HashMap<OsString, Kind> = sink.entries.iter().cloned().collect();
    assert_eq!(kinds.get(&OsString::from("sub")), Some(&Kind::Dir));
    assert_eq!(kinds.get(&OsString::from("alpha.txt")), Some(&Kind::File));
    assert_eq!(kinds.get(&OsString::from("beta.bin")), Some(&Kind::File));
    assert_eq!(kinds.get(&OsString::from(".hidden")), Some(&Kind::File));

    // Every entry received metadata after the name batches.
    assert_eq!(sink.metadata.len(), 4);
    let mut indices: Vec<u32> = sink.metadata.iter().map(|(i, _)| *i).collect();
    indices.sort();
    assert_eq!(indices, vec![0, 1, 2, 3]);
    let mut seen_names = std::collections::HashSet::new();
    for (name, _) in &sink.entries {
        seen_names.insert(name.clone());
    }
    assert_eq!(seen_names.len(), 4);
    let alpha_index = sink
        .entries
        .iter()
        .position(|(name, _)| name == "alpha.txt")
        .unwrap() as u32;
    let alpha_meta = sink
        .metadata
        .iter()
        .find(|(index, _)| *index == alpha_index)
        .map(|(_, meta)| *meta)
        .unwrap();
    assert_eq!(alpha_meta.kind, Kind::File);
    assert_eq!(alpha_meta.size, 5);
    assert_eq!(alpha_meta.mime.unwrap().as_str(), "text/plain");
    assert!(alpha_meta.modified_ms > 0);

    // Batch size 8 => one batch for 4 entries.
    assert_eq!(sink.batches, 1);
}

#[test]
fn names_only_mode_skips_metadata_but_still_lists_entries() {
    let dir = TempDir::new("names-only");
    for i in 0..40 {
        fs::write(dir.join(format!("file-{i:02}.txt")), b"x").unwrap();
    }
    let backend = DirectFs::new(BACKEND)
        .with_batch_size(7)
        .with_metadata(false);
    let mut sink = RecordingSink::default();
    backend
        .list(&loc(dir.path()), &mut sink, &CancelToken::new())
        .unwrap();
    assert_eq!(sink.entries.len(), 40);
    assert_eq!(
        sink.batches, 6,
        "40 entries at 7 per batch = 5 full + 1 partial"
    );
    assert_eq!(sink.metadata.len(), 0);
}

#[test]
fn stat_reports_kind_size_hidden_readonly_and_does_not_follow_symlink() {
    let dir = TempDir::new("stat");
    let file = dir.join(".secret");
    fs::write(&file, b"1234").unwrap();
    let backend = fs_backend();
    let meta = backend.stat(&loc(&file)).unwrap();
    assert_eq!(meta.kind, Kind::File);
    assert_eq!(meta.size, 4);
    assert_ne!(meta.attributes & rfa_api::attrs::HIDDEN, 0);

    let mut perms = fs::metadata(&file).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&file, perms).unwrap();
    let meta = backend.stat(&loc(&file)).unwrap();
    assert_ne!(meta.attributes & rfa_api::attrs::READ_ONLY, 0);
    // Restore write permission so TempDir cleanup can remove it on Windows.
    #[allow(clippy::permissions_set_readonly_false)]
    {
        let mut perms = fs::metadata(&file).unwrap().permissions();
        perms.set_readonly(false);
        fs::set_permissions(&file, perms).unwrap();
    }

    let target = dir.join("target.txt");
    fs::write(&target, b"abc").unwrap();
    let link = dir.join("link.txt");
    if common::try_symlink_file(&link, &target) {
        let meta = backend.stat(&loc(&link)).unwrap();
        assert_eq!(meta.kind, Kind::Symlink);
        assert_ne!(meta.attributes & rfa_api::attrs::SYMLINK, 0);
        let mut sink = RecordingSink::default();
        backend
            .list(&loc(dir.path()), &mut sink, &CancelToken::new())
            .unwrap();
        let kind = sink
            .entries
            .iter()
            .find(|(name, _)| name == "link.txt")
            .map(|(_, kind)| *kind);
        assert_eq!(kind, Some(Kind::Symlink));
    }
}

#[test]
fn create_write_read_positional_and_finish() {
    let dir = TempDir::new("io");
    let backend = fs_backend();
    let mut dir_handle = backend
        .create(&loc(&dir.join("newdir")), Kind::Dir)
        .unwrap();
    assert!(dir.join("newdir").is_dir());
    assert_eq!(dir_handle.write_at(0, b"x"), Err(FsError::Unsupported));
    dir_handle.flush().unwrap();
    dir_handle.finish().unwrap();

    let target = dir.join("data.bin");
    let mut writer = backend.create(&loc(&target), Kind::File).unwrap();
    assert_eq!(writer.write_at(0, b"hello").unwrap(), 5);
    assert_eq!(writer.write_at(10, b"world").unwrap(), 5);
    writer.flush().unwrap();
    writer.finish().unwrap();

    let bytes = fs::read(&target).unwrap();
    assert_eq!(bytes.len(), 15);
    assert_eq!(&bytes[..5], b"hello");
    assert_eq!(&bytes[5..10], &[0u8; 5]);
    assert_eq!(&bytes[10..], b"world");

    let mut reader = backend.open_read(&loc(&target)).unwrap();
    let mut buf = [0u8; 5];
    assert_eq!(reader.read_at(10, &mut buf).unwrap(), 5);
    assert_eq!(&buf, b"world");
    assert_eq!(reader.read_at(15, &mut buf).unwrap(), 0);
    let mut first = [0u8; 2];
    assert_eq!(reader.read_at(0, &mut first).unwrap(), 2);
    assert_eq!(&first, b"he");

    // Truncating create resets the file.
    let mut writer = backend.create(&loc(&target), Kind::File).unwrap();
    writer.write_at(0, b"new").unwrap();
    writer.finish().unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"new");
}

#[test]
fn default_copy_streams_and_cancels() {
    let dir = TempDir::new("copy");
    let backend = fs_backend();
    let source = dir.join("source.bin");
    let payload: Vec<u8> = (0..70_000u32).map(|i| (i % 251) as u8).collect();
    let mut file = fs::File::create(&source).unwrap();
    file.write_all(&payload).unwrap();
    drop(file);

    let dest = dir.join("dest.bin");
    let copied = backend
        .copy(&loc(&source), &loc(&dest), &CancelToken::new())
        .unwrap();
    assert_eq!(copied, payload.len() as u64);
    assert_eq!(fs::read(&dest).unwrap(), payload);

    let token = CancelToken::new();
    token.cancel();
    assert_eq!(
        backend.copy(&loc(&source), &loc(&dir.join("nope.bin")), &token),
        Err(FsError::Cancelled)
    );
    assert!(!dir.join("nope.bin").exists());
}

#[test]
fn rename_and_remove_handle_files_dirs_and_missing_targets() {
    let dir = TempDir::new("rename");
    let backend = fs_backend();
    let a = dir.join("a.txt");
    let b = dir.join("b.txt");
    fs::write(&a, b"a").unwrap();
    backend.rename(&loc(&a), &loc(&b)).unwrap();
    assert!(!a.exists());
    assert_eq!(fs::read(&b).unwrap(), b"a");
    assert_eq!(backend.rename(&loc(&a), &loc(&b)), Err(FsError::NotFound));

    let sub = dir.join("sub");
    fs::create_dir(&sub).unwrap();
    fs::write(sub.join("inner"), b"x").unwrap();
    assert!(matches!(
        backend.remove(&loc(&sub)),
        Err(FsError::Io(_)) | Err(FsError::Other(_))
    ));
    assert!(sub.exists(), "non-empty dir must not be removed");
    backend.remove(&loc(&sub.join("inner"))).unwrap();
    backend.remove(&loc(&sub)).unwrap();
    assert!(!sub.exists());
    assert_eq!(backend.remove(&loc(&sub)), Err(FsError::NotFound));
}

#[test]
fn typed_errors_for_common_failures_and_invalid_names() {
    let dir = TempDir::new("errors");
    let backend = fs_backend();
    let missing = dir.join("missing");
    let file = dir.join("plain.txt");
    fs::write(&file, b"x").unwrap();

    let mut sink = RecordingSink::default();
    assert_eq!(
        backend.list(&loc(&missing), &mut sink, &CancelToken::new()),
        Err(FsError::NotFound)
    );
    assert_eq!(
        backend.list(&loc(&file), &mut sink, &CancelToken::new()),
        Err(FsError::NotADirectory)
    );
    assert_eq!(backend.stat(&loc(&missing)), Err(FsError::NotFound));
    assert_eq!(backend.stat(&loc(&file)).unwrap().kind, Kind::File);
    assert_eq!(
        backend.open_read(&loc(dir.path())).err(),
        Some(FsError::IsADirectory)
    );
    assert_eq!(
        backend.open_read(&loc(&missing)).err(),
        Some(FsError::NotFound)
    );
    assert_eq!(
        backend.create(&loc(dir.path()), Kind::Dir).err(),
        Some(FsError::AlreadyExists)
    );
    assert_eq!(
        backend
            .create(&loc(&missing.join("child")), Kind::File)
            .err(),
        Some(FsError::NotFound)
    );
    assert_eq!(
        backend.create(&loc(&file), Kind::Symlink).err(),
        Some(FsError::Unsupported)
    );

    assert_eq!(
        child_location(&loc(dir.path()), std::ffi::OsStr::new("")),
        Err(invalid_name())
    );
    assert_eq!(
        child_location(&loc(dir.path()), std::ffi::OsStr::new(".")),
        Err(invalid_name())
    );
    assert_eq!(
        child_location(&loc(dir.path()), std::ffi::OsStr::new("..")),
        Err(invalid_name())
    );
    assert_eq!(
        child_location(&loc(dir.path()), std::ffi::OsStr::new("a/b")),
        Err(invalid_name())
    );
    assert_eq!(
        child_location(&loc(dir.path()), std::ffi::OsStr::new("a\u{0}b")),
        Err(invalid_name())
    );
    if cfg!(windows) {
        assert_eq!(
            child_location(&loc(dir.path()), std::ffi::OsStr::new("a\\b")),
            Err(invalid_name())
        );
    }
    // Invalid target name never reaches the OS.
    let bad = Location::new(BACKEND, OsString::from(""));
    assert_eq!(backend.create(&bad, Kind::File).err(), Some(invalid_name()));
}

#[test]
fn cancelled_large_metadata_pass_does_not_deadlock() {
    // > METADATA_CHUNK (256) * channel capacity (4) entries: without dropping
    // the receiver before joining the worker, a worker blocked on `tx.send`
    // would deadlock `thread::scope` (BUG-2).
    let dir = TempDir::new("cancel-large");
    for i in 0..1600 {
        fs::write(dir.join(format!("f{i:04}.txt")), b"x").unwrap();
    }
    let backend = DirectFs::new(BACKEND).with_batch_size(64);
    let token = CancelToken::new();
    let mut sink = RecordingSink::with_metadata_cancel(token.clone());
    let path = dir.path().to_path_buf();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = backend.list(&loc(&path), &mut sink, &token);
        let _ = done_tx.send(result);
    });
    let result = done_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("cancelled metadata pass deadlocked (BUG-2 regression)");
    assert_eq!(result, Err(FsError::Cancelled));
}

#[test]
fn pre_cancelled_and_mid_listing_cancellation_return_promptly() {
    let dir = TempDir::new("cancel");
    for i in 0..300 {
        fs::write(dir.join(format!("f{i:04}.txt")), b"x").unwrap();
    }
    let backend = DirectFs::new(BACKEND).with_batch_size(4);

    let pre = CancelToken::new();
    pre.cancel();
    let mut sink = RecordingSink::default();
    let start = Instant::now();
    assert_eq!(
        backend.list(&loc(dir.path()), &mut sink, &pre),
        Err(FsError::Cancelled)
    );
    let pre_elapsed = start.elapsed();
    assert!(pre_elapsed < Duration::from_millis(50));
    assert_eq!(sink.entries.len(), 0);

    let token = CancelToken::new();
    let mut sink = RecordingSink::with_batch_cancel(token.clone());
    let start = Instant::now();
    assert_eq!(
        backend.list(&loc(dir.path()), &mut sink, &token),
        Err(FsError::Cancelled)
    );
    let elapsed = start.elapsed();
    assert!(
        elapsed < Duration::from_millis(200),
        "cancel took {elapsed:?}"
    );
    assert_eq!(sink.entries.len(), 4, "only the first batch is emitted");
    assert!(sink.metadata.is_empty());

    // Cancel during the lazy metadata pass.
    let token = CancelToken::new();
    let mut sink = RecordingSink::with_metadata_cancel(token.clone());
    let start = Instant::now();
    assert_eq!(
        backend.list(&loc(dir.path()), &mut sink, &token),
        Err(FsError::Cancelled)
    );
    let meta_elapsed = start.elapsed();
    assert!(
        meta_elapsed < Duration::from_millis(500),
        "metadata cancel took {meta_elapsed:?}"
    );
    assert_eq!(sink.entries.len(), 300);
    assert!(!sink.metadata.is_empty());
    assert!(sink.metadata.len() < 300, "cancelled mid metadata pass");
    eprintln!(
        "cancel latency (DirectFs, 300 entries, batch 4): pre={pre_elapsed:?} mid-list={elapsed:?} mid-metadata={meta_elapsed:?}"
    );
}
