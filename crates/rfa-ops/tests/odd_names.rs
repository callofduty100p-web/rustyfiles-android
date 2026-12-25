//! Tests for operations with odd/edge-case filenames.

use rfa_api::{BackendId, CancelToken, Location};
use rfa_fs::DirectFs;
use rfa_ops::{
    ConflictPolicy, JobHandle, Journal, Trash, copy, delete, mkdir, move_op, rename, trash_op,
};
use std::fs;
use std::sync::Arc;
use tempfile::tempdir;

fn loc(backend: BackendId, path: &std::path::Path) -> Location {
    Location::new(backend, path)
}

fn setup_odd_names_test() -> (tempfile::TempDir, Arc<DirectFs>, Journal, Trash) {
    let dir = tempdir().unwrap();
    let mock = Arc::new(DirectFs::new(BackendId(1)));
    let journal = Journal::new(dir.path()).unwrap();
    let trash = Trash::with_root(dir.path().join(".trash"), 100).unwrap();
    (dir, mock, journal, trash)
}

fn make_job() -> JobHandle {
    let cancel = CancelToken::new();
    let (tx, _rx) = crossbeam_channel::bounded(100);
    JobHandle::new(cancel, tx)
}

fn create_test_file(dir: &std::path::Path, name: &str, content: &[u8]) {
    let path = dir.join(name);
    fs::write(&path, content).unwrap();
}

/// Names that are valid on Linux but rejected by Windows/NTFS (invalid
/// characters, control characters, trailing dots/spaces, reserved devices).
fn windows_invalid_name(name: &str) -> bool {
    let invalid_char = name.chars().any(|c| {
        matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (c as u32) < 0x20
    });
    if invalid_char || name.ends_with(' ') || name.ends_with('.') {
        return true;
    }
    let base = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    matches!(
        base.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

#[test]
fn test_copy_unicode_names() {
    let (dir, mock, journal, _trash) = setup_odd_names_test();
    let job = make_job();

    let names = vec![
        "файл.txt",     // Cyrillic
        "文件.txt",     // Chinese
        "파일.txt",     // Korean
        "ファイル.txt", // Japanese
        "ملف.txt",      // Arabic
        "קובץ.txt",     // Hebrew
        "🎉🎊🎈.txt",   // Emoji
        "café.txt",     // Latin with accents
        "naïve.txt",    // Diaeresis
        "résumé.txt",   // Multiple accents
    ];

    for name in names {
        create_test_file(dir.path(), name, b"content");
        let source = loc(BackendId(1), &dir.path().join(name));
        let dest = loc(BackendId(1), &dir.path().join(format!("copy_{}", name)));

        let result = copy(
            &*mock,
            vec![source],
            dest,
            ConflictPolicy::Replace,
            &job,
            Some(&journal),
        );
        assert!(result.is_ok(), "Failed to copy '{}': {:?}", name, result);
    }
}

#[test]
fn test_copy_long_names() {
    let (dir, mock, journal, _trash) = setup_odd_names_test();
    let job = make_job();

    // 250 chars total so the `copy_` prefix still stays under the 255-byte
    // filename limit on ext4/Android.
    let long_name = "a".repeat(246) + ".txt";
    create_test_file(dir.path(), &long_name, b"content");
    let source = loc(BackendId(1), &dir.path().join(&long_name));
    let dest = loc(
        BackendId(1),
        &dir.path().join(format!("copy_{}", long_name)),
    );

    let result = copy(
        &*mock,
        vec![source],
        dest,
        ConflictPolicy::Replace,
        &job,
        Some(&journal),
    );
    assert!(result.is_ok());
}

#[test]
fn test_copy_names_with_spaces() {
    let (dir, mock, journal, _trash) = setup_odd_names_test();
    let job = make_job();

    let names = vec![
        "file with spaces.txt",
        "  leading spaces.txt",
        "trailing spaces.txt  ",
        "multiple   spaces.txt",
        "\ttab\tcharacter.txt",
        "new\nline.txt", // Might be rejected by validate_name
    ];

    for name in names {
        if cfg!(windows) && windows_invalid_name(name) {
            continue;
        }
        create_test_file(dir.path(), name, b"content");
        let source = loc(BackendId(1), &dir.path().join(name));
        let dest = loc(BackendId(1), &dir.path().join(format!("copy_{}", name)));

        let result = copy(
            &*mock,
            vec![source],
            dest,
            ConflictPolicy::Replace,
            &job,
            Some(&journal),
        );
        #[cfg(not(windows))]
        assert!(result.is_ok(), "Failed to copy {:?}: {:?}", name, result);
        #[cfg(windows)]
        if let Err(err) = result {
            println!("Expected failure for name: {:?} ({:?})", name, err);
        }
    }
}

#[test]
fn test_copy_special_characters() {
    let (dir, mock, journal, _trash) = setup_odd_names_test();
    let job = make_job();

    let names = vec![
        "file(with)parens.txt",
        "file[brackets].txt",
        "file{braces}.txt",
        "file'quotes'.txt",
        "file\"quotes\".txt",
        "file<angle>.txt",
        "file>angle>.txt",
        "file:colon.txt",
        "file|pipe.txt",
        "file?question.txt",
        "file*star.txt",
        "file\\backslash.txt",
        "trailing.dot.",
        "CON.txt",
        "file;semicolon.txt",
        "file&amp;.txt",
        "file=equals.txt",
        "file+plus.txt",
        "file,comma.txt",
        "file.dots.txt",
        "file@at.txt",
        "file#hash.txt",
        "file$dollar.txt",
        "file%percent.txt",
        "file^caret.txt",
        "file~tilde.txt",
        "file`backtick.txt",
        "file!bang.txt",
    ];

    for name in names {
        if cfg!(windows) && windows_invalid_name(name) {
            continue;
        }
        create_test_file(dir.path(), name, b"content");
        let source = loc(BackendId(1), &dir.path().join(name));
        let dest = loc(BackendId(1), &dir.path().join(format!("copy_{}", name)));

        let result = copy(
            &*mock,
            vec![source],
            dest,
            ConflictPolicy::Replace,
            &job,
            Some(&journal),
        );
        #[cfg(not(windows))]
        assert!(result.is_ok(), "Failed to copy {:?}: {:?}", name, result);
        #[cfg(windows)]
        if let Err(err) = result {
            println!("Expected failure for name: {:?} ({:?})", name, err);
        }
    }
}

#[test]
fn test_move_unicode_names() {
    let (dir, mock, journal, _trash) = setup_odd_names_test();
    let job = make_job();

    let name = "тестовый_файл.txt";
    create_test_file(dir.path(), name, b"content");
    let source = loc(BackendId(1), &dir.path().join(name));
    let dest = loc(BackendId(1), &dir.path().join(format!("moved_{}", name)));

    let result = move_op(
        &*mock,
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
fn test_delete_unicode_names() {
    let (dir, mock, journal, _trash) = setup_odd_names_test();
    let job = make_job();

    let name = "削除するファイル.txt";
    create_test_file(dir.path(), name, b"content");
    let source = loc(BackendId(1), &dir.path().join(name));

    let result = delete(&*mock, vec![source], &job, Some(&journal));
    assert!(result.is_ok());
}

#[test]
fn test_rename_unicode_names() {
    let (dir, mock, journal, _trash) = setup_odd_names_test();
    let job = make_job();

    create_test_file(dir.path(), "old_name.txt", b"content");
    let source = loc(BackendId(1), &dir.path().join("old_name.txt"));
    let new_name = "新しい名前.txt";

    let result = rename(&*mock, source, new_name, &job, Some(&journal));
    assert!(result.is_ok());
}

#[test]
fn test_mkdir_unicode_names() {
    let (dir, mock, journal, _trash) = setup_odd_names_test();
    let job = make_job();

    let parent = loc(BackendId(1), dir.path());
    let name = "新しいフォルダ";

    let result = mkdir(&*mock, parent, name, &job, Some(&journal));
    assert!(result.is_ok());
}

#[test]
fn test_trash_unicode_names() {
    let (dir, mock, journal, trash) = setup_odd_names_test();
    let job = make_job();

    // Create real files with unicode names
    let test_dir = dir.path().join("unicode_trash");
    fs::create_dir_all(&test_dir).unwrap();

    let names = vec!["файл.txt", "文件.txt", "파일.txt", "🎉.txt"];
    for name in &names {
        fs::write(test_dir.join(name), b"content").unwrap();
    }

    let sources: Vec<Location> = names
        .iter()
        .map(|name| loc(BackendId(1), &test_dir.join(name)))
        .collect();

    let result = trash_op(&*mock, sources, &job, Some(&journal), &trash);
    assert!(result.is_ok());

    // Verify trash entries exist
    let entries = trash.list_entries().unwrap();
    assert_eq!(entries.len(), names.len());
}

#[test]
fn test_conflict_resolution_unicode() {
    let (dir, mock, journal, _trash) = setup_odd_names_test();
    let job = make_job();

    create_test_file(dir.path(), "源文件.txt", b"content");
    create_test_file(dir.path(), "冲突文件.txt", b"old");
    let source = loc(BackendId(1), &dir.path().join("源文件.txt"));
    let dest = loc(BackendId(1), &dir.path().join("冲突文件.txt"));

    // First copy with Replace overwrites the existing destination.
    let result1 = copy(
        &*mock,
        vec![source.clone()],
        dest.clone(),
        ConflictPolicy::Replace,
        &job,
        Some(&journal),
    );
    assert!(result1.is_ok());
    assert_eq!(
        fs::read_to_string(dir.path().join("冲突文件.txt")).unwrap(),
        "content"
    );

    // Second copy with KeepBoth should create "冲突文件 (2).txt".
    let result2 = copy(
        &*mock,
        vec![source],
        dest,
        ConflictPolicy::KeepBoth,
        &job,
        Some(&journal),
    );
    assert!(result2.is_ok());
    assert!(result2.unwrap() > 0);
    assert!(dir.path().join("冲突文件 (2).txt").exists());
}

#[test]
fn test_nfc_nfd_normalization() {
    let (dir, mock, journal, _trash) = setup_odd_names_test();
    let job = make_job();

    // é as single code point (NFC)
    let nfc = "café.txt"; // U+00E9
    // é as e + combining acute (NFD)
    let nfd = "cafe\u{301}.txt"; // U+0065 U+0301

    create_test_file(dir.path(), nfc, b"content");
    create_test_file(dir.path(), nfd, b"content");
    let source_nfc = loc(BackendId(1), &dir.path().join(nfc));
    let dest_nfc = loc(BackendId(1), &dir.path().join(format!("copy_{}", nfc)));

    let source_nfd = loc(BackendId(1), &dir.path().join(nfd));
    let dest_nfd = loc(BackendId(1), &dir.path().join(format!("copy_{}", nfd)));

    let result1 = copy(
        &*mock,
        vec![source_nfc],
        dest_nfc,
        ConflictPolicy::Replace,
        &job,
        Some(&journal),
    );
    let result2 = copy(
        &*mock,
        vec![source_nfd],
        dest_nfd,
        ConflictPolicy::Replace,
        &job,
        Some(&journal),
    );

    assert!(result1.is_ok());
    assert!(result2.is_ok());
}

#[test]
fn test_very_deep_paths() {
    let (dir, mock, journal, _trash) = setup_odd_names_test();
    let job = make_job();

    // Create a deep path (but not exceeding system limits)
    let deep_path = (0..50)
        .map(|i| format!("dir{}", i))
        .collect::<Vec<_>>()
        .join("/")
        + "/file.txt";
    let full_path = dir.path().join(&deep_path);
    if let Some(parent) = full_path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&full_path, b"content").unwrap();

    let source = loc(BackendId(1), &full_path);
    let dest_path = dir.path().join(format!("copy_{}", deep_path));
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let dest = loc(BackendId(1), &dest_path);

    let result = copy(
        &*mock,
        vec![source],
        dest,
        ConflictPolicy::Replace,
        &job,
        Some(&journal),
    );
    #[cfg(not(windows))]
    assert!(result.is_ok(), "Deep path copy failed: {:?}", result);
    #[cfg(windows)]
    if let Err(err) = result {
        println!("Deep path failed as expected: {} ({:?})", deep_path, err);
    }
}
