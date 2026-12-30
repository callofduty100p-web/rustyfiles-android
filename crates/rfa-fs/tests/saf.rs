mod common;

use std::ffi::OsStr;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use common::RecordingSink;
use rfa_api::{
    BackendId, CancelToken, FsBackend, FsError, Kind, ListingSink, Meta, Mode, OwnedFd, SafBridge,
};
use rfa_fs::{SafFs, decode_saf_location, encode_saf_location, invalid_name};
use rfa_mock::fakes::{FakeSafBridge, SafCall};

const BACKEND: BackendId = BackendId(3);

fn saf_fs(bridge: &FakeSafBridge) -> SafFs {
    SafFs::new(BACKEND, Arc::new(bridge.clone()))
}

#[test]
fn location_text_roundtrips_special_characters() {
    let tree = "primary:DCIM";
    let doc = "primary:DCIM/My Photos/100% é & x#y.txt";
    let at = encode_saf_location(BACKEND, tree, doc).unwrap();
    let text = at.path.to_str().unwrap();
    assert!(text.starts_with("saf://tree/"));
    assert!(!text.contains(' '), "spaces must be percent-encoded");
    assert_eq!(
        decode_saf_location(&at).unwrap(),
        (tree.to_string(), doc.to_string())
    );

    assert_eq!(encode_saf_location(BACKEND, "", "doc"), Err(invalid_name()));
    assert_eq!(
        encode_saf_location(BACKEND, "tree", ""),
        Err(invalid_name())
    );

    let bad = rfa_api::Location::new(BACKEND, "not-a-saf-uri");
    assert_eq!(
        decode_saf_location(&bad).err(),
        Some(FsError::Other("invalid SAF location".into()))
    );
    let bad_escape = rfa_api::Location::new(BACKEND, "saf://tree/ba%ZZ/doc/x");
    assert_eq!(
        decode_saf_location(&bad_escape).err(),
        Some(FsError::Other("invalid SAF location".into()))
    );
    let non_utf8 = {
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            rfa_api::Location::new(BACKEND, std::ffi::OsString::from_vec(vec![0xff, 0xfe]))
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStringExt;
            rfa_api::Location::new(BACKEND, std::ffi::OsString::from_wide(&[0xD800, 0x0061]))
        }
        #[cfg(not(any(unix, windows)))]
        {
            rfa_api::Location::new(BACKEND, "bad")
        }
    };
    assert!(matches!(
        decode_saf_location(&non_utf8),
        Err(FsError::Other(_)) | Err(FsError::NotFound)
    ));
}

#[test]
fn list_stat_and_uri_contract_go_through_the_bridge() {
    let bridge = FakeSafBridge::with_docs([("root", 12usize), ("dir", 3usize)]).with_batch_size(5);
    let fs = saf_fs(&bridge);
    let at = fs.location("tree-1", "root").unwrap();
    let mut sink = RecordingSink::default();
    fs.list(&at, &mut sink, &CancelToken::new()).unwrap();
    assert_eq!(sink.entries.len(), 12);
    assert_eq!(sink.batches, 3);
    assert!(bridge.calls().contains(&SafCall::ListChildren {
        tree: "tree-1".into(),
        document: "root".into(),
    }));

    let meta = fs.stat(&at).unwrap();
    assert_eq!(meta.kind, Kind::Dir);
    assert!(bridge.calls().contains(&SafCall::Stat {
        tree: "tree-1".into(),
        document: "root".into(),
    }));

    let missing = fs.location("tree-1", "nope").unwrap();
    assert_eq!(fs.stat(&missing), Err(FsError::NotFound));
    let mut sink = RecordingSink::default();
    assert_eq!(
        fs.list(&missing, &mut sink, &CancelToken::new()),
        Err(FsError::NotFound)
    );

    // Special characters in the document survive encode/decode into bridge calls.
    let weird = fs
        .location("tree/with/slash", "primary:DCIM/My Photos/é.txt")
        .unwrap();
    let _ = fs.stat(&weird);
    assert!(bridge.calls().contains(&SafCall::Stat {
        tree: "tree/with/slash".into(),
        document: "primary:DCIM/My Photos/é.txt".into(),
    }));

    // open_fd receives a document URI, never the internal `saf://` text.
    let tree = "content://com.android.externalstorage.documents/tree/primary%3A";
    let file = fs.location(tree, "primary:DCIM/a b.txt").unwrap();
    let _handle = fs.open_read(&file).unwrap();
    assert!(bridge.calls().contains(&SafCall::OpenFd {
        uri: format!("{tree}/document/primary%3ADCIM%2Fa%20b.txt"),
        mode: Mode::Read,
    }));
}

#[test]
fn saf_cancellation_is_prompt() {
    let bridge = FakeSafBridge::with_docs([("big", 100_000usize)]).with_batch_size(64);
    let fs = saf_fs(&bridge);
    let at = fs.location("tree-1", "big").unwrap();

    let pre = CancelToken::new();
    pre.cancel();
    let mut sink = RecordingSink::default();
    assert_eq!(fs.list(&at, &mut sink, &pre), Err(FsError::Cancelled));
    assert_eq!(sink.entries.len(), 0);

    let token = CancelToken::new();
    let mut sink = RecordingSink::with_batch_cancel(token.clone());
    let start = Instant::now();
    assert_eq!(fs.list(&at, &mut sink, &token), Err(FsError::Cancelled));
    let elapsed = start.elapsed();
    assert!(
        elapsed < Duration::from_millis(200),
        "cancel took {elapsed:?}"
    );
    assert_eq!(sink.entries.len(), 64);
    eprintln!("cancel latency (SafFs fake, 100k docs, batch 64): {elapsed:?}");
}

#[test]
fn saf_create_rename_remove_map_document_ids() {
    let bridge = FakeSafBridge::with_docs([("root", 3usize)]);
    let fs = saf_fs(&bridge);
    let root = fs.location("tree-1", "root").unwrap();

    let file_loc = fs.child_location(&root, OsStr::new("new.txt")).unwrap();
    assert_eq!(
        decode_saf_location(&file_loc).unwrap(),
        ("tree-1".to_string(), "root/new.txt".to_string())
    );
    let mut handle = fs.create(&file_loc, Kind::File).unwrap();
    assert!(bridge.calls().contains(&SafCall::Create {
        tree: "tree-1".into(),
        parent: "root".into(),
        name: "new.txt".into(),
        kind: Kind::File,
    }));
    assert!(bridge.calls().contains(&SafCall::OpenFd {
        uri: "content://fake/tree-1/root/new.txt".into(),
        mode: Mode::WriteTruncate,
    }));
    // The synthetic host descriptor cannot be written on non-Unix; on Unix the
    // fake fd 1000 is not a real file so pread/pwrite returns EBADF, typed.
    let write_result = handle.write_at(0, b"x");
    assert!(write_result.is_err());

    let dir_loc = fs.child_location(&root, OsStr::new("sub")).unwrap();
    let handle = fs.create(&dir_loc, Kind::Dir).unwrap();
    assert!(bridge.calls().contains(&SafCall::Create {
        tree: "tree-1".into(),
        parent: "root".into(),
        name: "sub".into(),
        kind: Kind::Dir,
    }));
    handle.finish().unwrap();

    let new_loc = fs.child_location(&root, OsStr::new("renamed.txt")).unwrap();
    fs.rename(&file_loc, &new_loc).unwrap();
    assert!(bridge.calls().contains(&SafCall::Rename {
        tree: "tree-1".into(),
        document: "root/new.txt".into(),
        new_name: "renamed.txt".into(),
    }));

    let other_tree = fs.location("tree-2", "root/renamed.txt").unwrap();
    assert_eq!(fs.rename(&new_loc, &other_tree), Err(FsError::Unsupported));

    fs.remove(&new_loc).unwrap();
    assert!(bridge.calls().contains(&SafCall::Remove {
        tree: "tree-1".into(),
        document: "root/renamed.txt".into(),
    }));

    assert_eq!(
        fs.child_location(&root, OsStr::new("bad/name")),
        Err(invalid_name())
    );
    assert_eq!(fs.create(&root, Kind::File).err(), Some(invalid_name()));
    assert_eq!(
        fs.create(&new_loc, Kind::Symlink).err(),
        Some(FsError::Unsupported)
    );
}

struct RevocableSaf {
    revoked: AtomicBool,
    calls: Mutex<Vec<&'static str>>,
}

impl RevocableSaf {
    fn new() -> Self {
        Self {
            revoked: AtomicBool::new(false),
            calls: Mutex::new(Vec::new()),
        }
    }

    fn record(&self, name: &'static str) {
        self.calls.lock().unwrap().push(name);
    }

    fn check(&self, name: &'static str) -> Result<(), FsError> {
        self.record(name);
        if self.revoked.load(Ordering::Acquire) {
            // Simulates a JNI SecurityException string surfacing from the shim.
            Err(FsError::Other("SecurityException: grant revoked".into()))
        } else {
            Ok(())
        }
    }
}

impl SafBridge for RevocableSaf {
    fn list_children(
        &self,
        _tree: &str,
        _document: &str,
        sink: &mut dyn ListingSink,
        _cancel: &CancelToken,
    ) -> Result<(), FsError> {
        self.check("list")?;
        sink.batch(&[rfa_api::RawEntry::from_str("only.txt", Kind::File)]);
        Ok(())
    }

    fn stat(&self, _tree: &str, _document: &str) -> Result<Meta, FsError> {
        self.check("stat")?;
        Ok(Meta {
            kind: Kind::Dir,
            size: 0,
            modified_ms: 1,
            created_ms: 1,
            attributes: 0,
            mime: None,
        })
    }

    fn open_fd(&self, _uri: &str, _mode: Mode) -> Result<OwnedFd, FsError> {
        self.check("open_fd")?;
        Ok(OwnedFd(1000))
    }

    fn create(
        &self,
        _tree: &str,
        _parent: &str,
        _name: &str,
        _kind: Kind,
    ) -> Result<String, FsError> {
        self.check("create")?;
        Ok("content://fake/new".into())
    }

    fn rename(&self, _tree: &str, _document: &str, _new_name: &str) -> Result<String, FsError> {
        self.check("rename")?;
        Ok("content://fake/renamed".into())
    }

    fn remove(&self, _tree: &str, _document: &str) -> Result<(), FsError> {
        self.check("remove")
    }
}

#[test]
fn revoked_grant_maps_to_permission_denied_not_empty_listing() {
    let bridge = Arc::new(RevocableSaf::new());
    let fs = SafFs::new(BACKEND, bridge.clone());
    let at = fs.location("tree-1", "root").unwrap();

    let mut sink = RecordingSink::default();
    fs.list(&at, &mut sink, &CancelToken::new()).unwrap();
    assert_eq!(sink.entries.len(), 1);
    assert_eq!(fs.stat(&at).unwrap().kind, Kind::Dir);

    bridge.revoked.store(true, Ordering::Release);

    let mut sink = RecordingSink::default();
    assert_eq!(
        fs.list(&at, &mut sink, &CancelToken::new()),
        Err(FsError::PermissionDenied)
    );
    assert_eq!(sink.entries.len(), 0);
    assert_eq!(sink.batches, 0);
    assert_eq!(fs.stat(&at), Err(FsError::PermissionDenied));
    assert_eq!(fs.open_read(&at).err(), Some(FsError::PermissionDenied));
    assert_eq!(fs.remove(&at), Err(FsError::PermissionDenied));
    let child = fs.child_location(&at, OsStr::new("x.txt")).unwrap();
    assert_eq!(
        fs.create(&child, Kind::File).err(),
        Some(FsError::PermissionDenied)
    );

    // Grant restored: operations work again.
    bridge.revoked.store(false, Ordering::Release);
    let mut sink = RecordingSink::default();
    fs.list(&at, &mut sink, &CancelToken::new()).unwrap();
    assert_eq!(sink.entries.len(), 1);
}

#[test]
fn rename_cannot_silently_become_a_move() {
    let bridge = FakeSafBridge::with_docs([("root", 1usize)]);
    let fs = saf_fs(&bridge);
    let from = fs.location("tree-1", "root/a").unwrap();
    let to = fs.location("tree-1", "root/sub/a").unwrap();
    assert_eq!(fs.rename(&from, &to), Err(FsError::Unsupported));
    assert!(bridge.calls().is_empty());
}

#[test]
fn remove_refuses_a_non_empty_directory() {
    let bridge = FakeSafBridge::with_docs([("root", 2usize)]);
    let fs = saf_fs(&bridge);
    let root = fs.location("tree-1", "root").unwrap();
    assert!(fs.remove(&root).is_err());
    assert!(
        !bridge
            .calls()
            .iter()
            .any(|call| matches!(call, SafCall::Remove { .. }))
    );
}
