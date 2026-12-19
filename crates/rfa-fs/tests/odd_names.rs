mod common;

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::PathBuf;

use common::{RecordingSink, TempDir, direct_location, try_symlink_file};
use rfa_api::{BackendId, CancelToken, FsBackend, FsError, Kind, Location};
use rfa_fs::{DirectFs, invalid_name};

const BACKEND: BackendId = BackendId(2);

fn backend() -> DirectFs {
    DirectFs::new(BACKEND).with_batch_size(16)
}

fn loc(path: &std::path::Path) -> Location {
    direct_location(path, BACKEND)
}

/// All errors must be one of the typed variants (this is exhaustive by type;
/// the helper makes the "typed errors only" assertion explicit).
fn assert_typed(result: Result<(), FsError>, context: &str) -> Option<FsError> {
    match result {
        Ok(()) => None,
        Err(error) => {
            match error {
                FsError::NotFound
                | FsError::PermissionDenied
                | FsError::AlreadyExists
                | FsError::NotADirectory
                | FsError::IsADirectory
                | FsError::OutOfSpace
                | FsError::ReadOnly
                | FsError::Unsupported
                | FsError::Cancelled
                | FsError::Io(_)
                | FsError::Other(_) => {}
            }
            eprintln!("{context}: typed error {error:?}");
            Some(error)
        }
    }
}

fn list_names(dir: &std::path::Path) -> Vec<OsString> {
    let fs_backend = backend();
    let mut sink = RecordingSink::default();
    fs_backend
        .list(&loc(dir), &mut sink, &CancelToken::new())
        .unwrap();
    sink.entries.into_iter().map(|(name, _)| name).collect()
}

#[test]
fn odd_valid_names_roundtrip_through_create_list_stat_remove() {
    let dir = TempDir::new("odd-valid");
    let fs_backend = backend();
    let names: Vec<OsString> = vec![
        " leading and trailing ".into(),
        "two  spaces".into(),
        ".dotfile".into(),
        "..double-dot".into(),
        "e\u{0301}.txt".into(),
        "\u{00e9}.txt".into(),
        "日本語ファイル.txt".into(),
        "emoji-😀-🚀.bin".into(),
        "tab\tname".into(),
        "a".repeat(200).into(),
        "b".repeat(300).into(),
    ];
    let mut created = Vec::new();
    for name in &names {
        let target = fs_backend
            .child_location(&loc(dir.path()), name)
            .expect("odd name is structurally valid");
        let create = fs_backend.create(&target, Kind::File).map(|mut handle| {
            let _ = handle.write_at(0, b"x");
            let _ = handle.finish();
        });
        if let Some(error) = assert_typed(create, &format!("create {name:?}")) {
            // The host OS may reject control chars or over-long names; that
            // must be a typed error, never a panic.
            assert!(
                matches!(
                    error,
                    FsError::Io(_)
                        | FsError::Other(_)
                        | FsError::NotFound
                        | FsError::PermissionDenied
                        | FsError::AlreadyExists
                        | FsError::Unsupported
                ),
                "unexpected create error for {name:?}: {error:?}"
            );
            continue;
        }
        let meta = fs_backend.stat(&target).unwrap();
        assert_eq!(meta.kind, Kind::File);
        created.push(name.clone());
    }
    let listed = list_names(dir.path());
    for name in &created {
        let found = listed.iter().find(|entry| {
            if *entry == name {
                return true;
            }
            // Win32 strips trailing spaces/dots from non-verbatim paths; accept
            // that host quirk while still requiring exact names on Unix.
            cfg!(windows) && {
                let entry_text = entry.to_string_lossy().into_owned();
                let name_text = name.to_string_lossy().into_owned();
                entry_text == name_text.trim_end_matches([' ', '.'])
            }
        });
        let entry = found.unwrap_or_else(|| panic!("listed names missing {name:?}: {listed:?}"));
        let target = fs_backend.child_location(&loc(dir.path()), entry).unwrap();
        fs_backend.remove(&target).unwrap();
    }
    assert!(list_names(dir.path()).is_empty());
}

#[test]
fn invalid_names_are_rejected_before_touching_the_os() {
    let dir = TempDir::new("odd-invalid");
    let fs_backend = backend();
    let parent = loc(dir.path());
    let mut invalid: Vec<OsString> = vec![
        "".into(),
        ".".into(),
        "..".into(),
        "a/b".into(),
        "a\u{0}b".into(),
        "\u{0}".into(),
    ];
    #[cfg(windows)]
    {
        invalid.push("a\\b".into());
        invalid.push("c:d".into());
    }
    for name in invalid {
        assert_eq!(
            fs_backend.child_location(&parent, &name),
            Err(invalid_name()),
            "name {name:?} must be rejected"
        );
    }
    // Verify direct create with an empty path is rejected too.
    assert_eq!(
        fs_backend
            .create(&Location::new(BACKEND, OsString::from("")), Kind::File)
            .err(),
        Some(invalid_name())
    );
    assert!(list_names(dir.path()).is_empty());
}

#[test]
fn non_utf8_names_are_preserved_on_unix_and_typed_on_windows() {
    let dir = TempDir::new("odd-nonutf8");
    let fs_backend = backend();
    #[cfg(unix)]
    let name = {
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec(vec![b'f', 0xFF, 0xFE, b'.', b'b', b'i', b'n'])
    };
    #[cfg(windows)]
    let name = {
        use std::os::windows::ffi::OsStringExt;
        OsString::from_wide(&[0xD800, 0x0061, 0x002E, 0x0074, 0x0078, 0x0074])
    };
    #[cfg(not(any(unix, windows)))]
    let name = OsString::from("odd.txt");

    let target = fs_backend.child_location(&loc(dir.path()), &name).unwrap();
    let created = fs_backend.create(&target, Kind::File).map(|handle| {
        assert_typed(handle.finish(), "finish non-utf8");
    });
    match assert_typed(created, "create non-utf8") {
        None => {
            let listed = list_names(dir.path());
            assert!(
                listed.iter().any(|entry| entry == &name),
                "exact name preserved"
            );
            let meta = fs_backend.stat(&target).unwrap();
            assert_eq!(meta.kind, Kind::File);
            fs_backend.remove(&target).unwrap();
        }
        Some(error) => {
            // Windows may reject unpaired surrogates in CreateFileW; Unix must
            // preserve arbitrary byte names exactly.
            #[cfg(unix)]
            panic!("unix must preserve non-UTF-8 names, got {error:?}");
            #[cfg(not(unix))]
            let _ = error;
        }
    }
}

#[test]
fn symlink_loops_return_typed_errors_and_remove_unlinks_only_the_link() {
    let dir = TempDir::new("odd-links");
    let fs_backend = backend();
    let a = dir.join("loop-a");
    let b = dir.join("loop-b");
    if !try_symlink_file(&a, &b) || !try_symlink_file(&b, &a) {
        eprintln!("host cannot create symlinks (no privilege); skipping loop assertions");
        return;
    }
    // stat is lstat: reports the link itself.
    let meta = fs_backend.stat(&loc(&a)).unwrap();
    assert_eq!(meta.kind, Kind::Symlink);
    assert_ne!(meta.attributes & rfa_api::attrs::SYMLINK, 0);
    // Listing the link as a directory and opening it follow the loop -> typed error.
    let mut sink = RecordingSink::default();
    let list = fs_backend
        .list(&loc(&a), &mut sink, &CancelToken::new())
        .unwrap_err();
    assert!(
        matches!(list, FsError::Other(ref message) if message.contains("symlink loop"))
            || matches!(list, FsError::Io(_)),
        "unexpected loop list error: {list:?}"
    );
    let open = fs_backend.open_read(&loc(&a)).err().unwrap();
    assert!(
        matches!(open, FsError::Other(ref message) if message.contains("symlink loop"))
            || matches!(open, FsError::Io(_)),
        "unexpected loop open error: {open:?}"
    );
    // Removing the link removes only the link.
    fs_backend.remove(&loc(&a)).unwrap();
    assert!(fs::symlink_metadata(&a).is_err());
    assert!(fs::symlink_metadata(&b).is_ok());
    let self_link = dir.join("self");
    if try_symlink_file(&self_link, &self_link) {
        let meta = fs_backend.stat(&loc(&self_link)).unwrap();
        assert_eq!(meta.kind, Kind::Symlink);
        assert!(fs_backend.open_read(&loc(&self_link)).is_err());
        fs_backend.remove(&loc(&self_link)).unwrap();
    }
}

#[test]
fn fuzz_style_generated_odd_names_never_panic() {
    let dir = TempDir::new("odd-fuzz");
    let fs_backend = backend();
    let parent = loc(dir.path());
    let alphabet: Vec<char> = " ab./\\:\t\n\u{0}é\u{0301}😀日_-".chars().collect();
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as usize
    };
    for round in 0..150 {
        let len = next() % 24;
        let mut name = String::new();
        for _ in 0..len {
            name.push(alphabet[next() % alphabet.len()]);
        }
        let name = OsString::from(name);
        let child = match fs_backend.child_location(&parent, &name) {
            Ok(location) => location,
            Err(error) => {
                assert!(
                    matches!(error, FsError::Other(_)),
                    "round {round}: {error:?}"
                );
                continue;
            }
        };
        let result = fs_backend.create(&child, Kind::File).map(|mut handle| {
            let _ = handle.write_at(0, b"z");
            let _ = handle.finish();
        });
        if assert_typed(result, &format!("round {round}")).is_none() {
            let _ = fs_backend.stat(&child);
            let _ = fs_backend.remove(&child);
        }
    }
    // Nonsense locations must return typed errors, not panic.
    for path in [
        PathBuf::from(""),
        PathBuf::from("."),
        PathBuf::from(".."),
        PathBuf::from("no-such-dir").join("a").join("b"),
        PathBuf::from("x".repeat(1000)),
    ] {
        let at = Location::new(BACKEND, path.as_os_str().to_os_string());
        let _ = fs_backend.stat(&at);
        let _ = fs_backend.open_read(&at);
        let mut sink = RecordingSink::default();
        let _ = fs_backend.list(&at, &mut sink, &CancelToken::new());
        let _ = fs_backend.remove(&at);
    }
    // Unicode normalization variants either coexist exactly or collide typed.
    let nfc = OsStr::new("\u{00e9}.txt");
    let nfd = OsStr::new("e\u{0301}.txt");
    let nfc_loc = fs_backend.child_location(&parent, nfc).unwrap();
    let nfd_loc = fs_backend.child_location(&parent, nfd).unwrap();
    let first = fs_backend.create(&nfc_loc, Kind::File).map(|_| ());
    let second = fs_backend.create(&nfd_loc, Kind::File).map(|_| ());
    assert_typed(first, "nfc create");
    if second.is_err() {
        assert!(matches!(second.err(), Some(FsError::AlreadyExists)));
    } else {
        let listed = list_names(dir.path());
        assert!(listed.iter().any(|entry| entry == nfc));
        assert!(listed.iter().any(|entry| entry == nfd));
    }
}
