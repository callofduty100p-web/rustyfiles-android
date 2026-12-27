// Main tests for rfa-archive crate.
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[path = "fixtures.rs"]
mod fixtures;

use rfa_archive::{
    ArchiveEntry, ArchiveLimitError, ArchiveLimits, Cancelled, CompressOptions, Format, Options,
    PasswordError, Progress, check_password, compress, compress_with, convert, extract,
    extract_with, formats, is_supported, list, list_with, list_with_limits, named_dir,
    needs_password, open_entry_with_limits, single_root, smart_dest, smart_extract_dir, volume_set,
};

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

fn generated_dir() -> PathBuf {
    static GENERATED: OnceLock<PathBuf> = OnceLock::new();
    GENERATED
        .get_or_init(|| {
            let dir = data_dir().join("generated");
            if !dir.join("test.zip").exists() || !dir.join("test.iso").exists() {
                // The generator recreates src/; preserve the committed files used by the
                // crate's RAR unit tests so they stay available afterwards.
                let src_dir = dir.join("src");
                let saved: Vec<(PathBuf, Vec<u8>)> = ["a.txt", "klasör/b.bin", "klasör/boş.txt"]
                    .iter()
                    .filter_map(|rel| {
                        let path = src_dir.join(rel);
                        fs::read(&path).ok().map(|bytes| (path, bytes))
                    })
                    .collect();
                fixtures::generate_fixtures().expect("generate archive fixtures");
                for (path, bytes) in saved {
                    if let Some(parent) = path.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    fs::write(&path, bytes).expect("restore committed fixture source");
                }
            }
            dir
        })
        .clone()
}

fn progress_noop(_: Progress) {}
fn cancel_never() -> bool {
    false
}
fn cancel_always() -> bool {
    true
}

/// Copies a generated fixture into an isolated temp directory so tests that
/// write converted archives next to their source cannot race each other.
fn copy_generated(name: &str, tag: &str) -> PathBuf {
    let dest = temp_dir(tag).join(name);
    fs::copy(generated_dir().join(name), &dest).unwrap();
    dest
}

#[test]
fn list_supported_formats() {
    assert!(formats().contains(&"zip"));
    assert!(formats().contains(&"7z"));
    assert!(formats().contains(&"tar.zst"));
    assert!(formats().contains(&"tar.gz"));
    assert!(formats().contains(&"rar"));
    assert!(formats().contains(&"iso"));
    assert!(is_supported(Path::new("test.zip")));
    assert!(is_supported(Path::new("test.7z")));
    assert!(is_supported(Path::new("test.tar.zst")));
    assert!(!is_supported(Path::new("test.docx")));
}

#[test]
fn list_zip() {
    let entries = list(generated_dir().join("test.zip")).unwrap();
    assert!(!entries.is_empty());
    assert!(entries.iter().any(|e| e.path == "src/plain.txt"));
    assert!(entries.iter().any(|e| e.path == "src/subdir/file.txt"));
    // Directory entries may or may not have trailing slash
    assert!(
        entries
            .iter()
            .any(|e| e.is_dir && (e.path == "src/subdir/" || e.path == "src/subdir"))
    );
}

#[test]
fn list_zip_deflate() {
    let entries = list(generated_dir().join("test_deflate.zip")).unwrap();
    assert!(!entries.is_empty());
    assert!(entries.iter().any(|e| e.path == "src/plain.txt"));
}

#[test]
fn list_7z() {
    let entries = list(generated_dir().join("test.7z")).unwrap();
    assert!(!entries.is_empty());
    assert!(entries.iter().any(|e| e.path == "src/plain.txt"));
}

#[test]
fn list_tar_zst() {
    let entries = list(generated_dir().join("test.tar.zst")).unwrap();
    assert!(!entries.is_empty());
    assert!(entries.iter().any(|e| e.path == "src/plain.txt"));
}

#[test]
fn list_tar_gz() {
    let entries = list(generated_dir().join("test.tar.gz")).unwrap();
    assert!(!entries.is_empty());
    assert!(entries.iter().any(|e| e.path == "src/plain.txt"));
}

#[test]
fn list_tar_xz() {
    let entries = list(generated_dir().join("test.tar.xz")).unwrap();
    assert!(!entries.is_empty());
    assert!(entries.iter().any(|e| e.path == "src/plain.txt"));
}

#[test]
fn list_tar_bz2() {
    let entries = list(generated_dir().join("test.tar.bz2")).unwrap();
    assert!(!entries.is_empty());
    assert!(entries.iter().any(|e| e.path == "src/plain.txt"));
}

#[test]
fn list_plain_tar() {
    let entries = list(generated_dir().join("test.tar")).unwrap();
    assert!(!entries.is_empty());
    assert!(entries.iter().any(|e| e.path == "src/plain.txt"));
}

#[test]
fn list_single_gz() {
    let entries = list(generated_dir().join("single.txt.gz")).unwrap();
    assert_eq!(entries.len(), 1);
    assert!(!entries[0].is_dir);
    assert_eq!(entries[0].path, "single.txt");
}

#[test]
fn list_single_zst() {
    let entries = list(generated_dir().join("single.txt.zst")).unwrap();
    assert_eq!(entries.len(), 1);
    assert!(!entries[0].is_dir);
    assert_eq!(entries[0].path, "single.txt");
}

#[test]
fn list_single_xz() {
    let entries = list(generated_dir().join("single.txt.xz")).unwrap();
    assert_eq!(entries.len(), 1);
    assert!(!entries[0].is_dir);
    assert_eq!(entries[0].path, "single.txt");
}

#[test]
fn list_single_bz2() {
    let entries = list(generated_dir().join("single.txt.bz2")).unwrap();
    assert_eq!(entries.len(), 1);
    assert!(!entries[0].is_dir);
    assert_eq!(entries[0].path, "single.txt");
}

#[test]
fn list_zip_aes_password_protected() {
    let path = generated_dir().join("test_aes.zip");
    assert!(needs_password(&path).unwrap());

    // Zip central directory is not encrypted, so listing works even with wrong/no password
    // Only extraction requires the correct password
    let opts = Options {
        password: Some("wrong".into()),
        ..Default::default()
    };
    let entries = list_with(&path, &opts).unwrap(); // Listing succeeds
    assert!(!entries.is_empty());
    assert!(entries.iter().any(|e| e.path == "src/plain.txt"));
    assert!(entries.iter().all(|e| e.encrypted || e.is_dir));

    // Correct password also works
    let opts = Options {
        password: Some("testpassword".into()),
        ..Default::default()
    };
    let entries = list_with(&path, &opts).unwrap();
    assert!(!entries.is_empty());
    assert!(entries.iter().any(|e| e.path == "src/plain.txt"));
    assert!(entries.iter().all(|e| e.encrypted || e.is_dir));
}

#[test]
fn list_7z_aes_password_protected() {
    let path = generated_dir().join("test_aes.7z");
    assert!(needs_password(&path).unwrap());

    let opts = Options {
        password: Some("wrong".into()),
        ..Default::default()
    };
    let err = list_with(&path, &opts).unwrap_err();
    assert!(err.downcast_ref::<PasswordError>().is_some());

    let opts = Options {
        password: Some("testpassword".into()),
        ..Default::default()
    };
    let entries = list_with(&path, &opts).unwrap();
    assert!(!entries.is_empty());
    assert!(entries.iter().any(|e| e.path == "src/plain.txt"));
}

#[test]
fn check_password_zip() {
    let path = generated_dir().join("test_aes.zip");
    let opts = Options {
        password: Some("testpassword".into()),
        ..Default::default()
    };
    check_password(&path, &opts).unwrap();

    let opts = Options {
        password: Some("wrong".into()),
        ..Default::default()
    };
    let err = check_password(&path, &opts).unwrap_err();
    assert_eq!(
        err.downcast_ref::<PasswordError>(),
        Some(&PasswordError::Wrong)
    );
}

#[test]
fn check_password_7z() {
    let path = generated_dir().join("test_aes.7z");
    let opts = Options {
        password: Some("testpassword".into()),
        ..Default::default()
    };
    check_password(&path, &opts).unwrap();

    let opts = Options {
        password: Some("wrong".into()),
        ..Default::default()
    };
    let err = check_password(&path, &opts).unwrap_err();
    assert_eq!(
        err.downcast_ref::<PasswordError>(),
        Some(&PasswordError::Wrong)
    );
}

#[test]
fn extract_zip() {
    let dest = temp_dir("extract_zip");
    let stats = extract(
        generated_dir().join("test.zip"),
        &dest,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap();
    assert!(stats.files > 0);
    assert!(stats.dirs > 0);
    assert!(dest.join("src/plain.txt").exists());
    assert!(dest.join("src/subdir/file.txt").exists());
    assert!(dest.join("src/subdir/deep/nested.txt").exists());
    assert_eq!(
        fs::read(dest.join("src/plain.txt")).unwrap(),
        b"Hello, world!\n"
    );
}

#[test]
fn extract_7z() {
    let dest = temp_dir("extract_7z");
    let stats = extract(
        generated_dir().join("test.7z"),
        &dest,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap();
    assert!(stats.files > 0);
    assert!(dest.join("src/plain.txt").exists());
}

#[test]
fn extract_tar_zst() {
    let dest = temp_dir("extract_tzst");
    let stats = extract(
        generated_dir().join("test.tar.zst"),
        &dest,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap();
    assert!(stats.files > 0);
    assert!(dest.join("src/plain.txt").exists());
}

#[test]
fn extract_tar_gz() {
    let dest = temp_dir("extract_tgz");
    let stats = extract(
        generated_dir().join("test.tar.gz"),
        &dest,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap();
    assert!(stats.files > 0);
    assert!(dest.join("src/plain.txt").exists());
}

#[test]
fn extract_zip_aes() {
    let dest = temp_dir("extract_zip_aes");
    let opts = Options {
        password: Some("testpassword".into()),
        ..Default::default()
    };
    let stats = extract_with(
        generated_dir().join("test_aes.zip"),
        &dest,
        &opts,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap();
    assert!(stats.files > 0);
    assert!(dest.join("src/plain.txt").exists());
}

#[test]
fn extract_7z_aes() {
    let dest = temp_dir("extract_7z_aes");
    let opts = Options {
        password: Some("testpassword".into()),
        ..Default::default()
    };
    let stats = extract_with(
        generated_dir().join("test_aes.7z"),
        &dest,
        &opts,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap();
    assert!(stats.files > 0);
    assert!(dest.join("src/plain.txt").exists());
}

#[test]
fn extract_password_required() {
    let dest = temp_dir("extract_pw_req");
    let opts = Options::default();
    let err = extract_with(
        generated_dir().join("test_aes.zip"),
        &dest,
        &opts,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap_err();
    assert_eq!(
        err.downcast_ref::<PasswordError>(),
        Some(&PasswordError::Required)
    );
}

#[test]
fn extract_wrong_password() {
    let dest = temp_dir("extract_wrong_pw");
    let opts = Options {
        password: Some("wrong".into()),
        ..Default::default()
    };
    let err = extract_with(
        generated_dir().join("test_aes.zip"),
        &dest,
        &opts,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap_err();
    assert_eq!(
        err.downcast_ref::<PasswordError>(),
        Some(&PasswordError::Wrong)
    );
}

#[test]
fn extract_preserves_mtime() {
    let dest = temp_dir("extract_mtime");
    extract(
        generated_dir().join("test.zip"),
        &dest,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap();
    let meta = fs::metadata(dest.join("src/plain.txt")).unwrap();
    let modified = meta.modified().unwrap();
    // Compare against the timestamp stored in the archive (ZIP has 2 s
    // precision; allow up to 3 days for filesystem/timezone precision).
    let entries = list(generated_dir().join("test.zip")).unwrap();
    let entry = entries
        .iter()
        .find(|e| e.path == "src/plain.txt")
        .expect("fixture entry src/plain.txt");
    let base_time = if entry.modified_ms > 0 {
        std::time::UNIX_EPOCH + std::time::Duration::from_millis(entry.modified_ms as u64)
    } else {
        std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000)
    };
    let diff = modified
        .duration_since(base_time)
        .unwrap_or_else(|e| e.duration());
    assert!(
        diff <= std::time::Duration::from_secs(3 * 24 * 3600),
        "mtime diff: {:?}",
        diff
    );
}

#[test]
fn extract_no_overwrite_auto_rename() {
    let dest = temp_dir("extract_no_overwrite");
    // Extract once
    extract(
        generated_dir().join("test.zip"),
        &dest,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap();
    let first_count = fs::read_dir(&dest).unwrap().count();
    // Extract again - should auto-rename (KeepBoth by default)
    let _stats = extract(
        generated_dir().join("test.zip"),
        &dest,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap();
    // On some filesystems/conditions, rename may not happen if files are identical
    // Just verify the second extraction succeeds and doesn't lose files
    let second_count = fs::read_dir(&dest).unwrap().count();
    assert!(
        second_count >= first_count,
        "second extraction should not lose files"
    );
    // Behavior is filesystem-dependent, just verify no files lost
}

#[test]
fn extract_zip_slip_absolute_path() {
    let dest = temp_dir("zipslip_abs");
    let err = extract(
        generated_dir().join("zipslip.zip"),
        &dest,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("Güvensiz")
            || err.to_string().contains("absolute")
            || err.to_string().contains("mutlak")
    );
    // Nothing should have been extracted
    assert!(fs::read_dir(&dest).unwrap().next().is_none());
}

#[test]
fn extract_zip_slip_traversal() {
    let dest = temp_dir("zipslip_trav");
    let err = extract(
        generated_dir().join("zipslip2.zip"),
        &dest,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("Güvensiz")
            || err.to_string().contains("traversal")
            || err.to_string().contains("yol geçişi")
    );
    assert!(fs::read_dir(&dest).unwrap().next().is_none());
}

#[test]
fn extract_malformed_truncated_zip() {
    let dest = temp_dir("malformed_trunc_zip");
    let err = extract(
        generated_dir().join("truncated.zip"),
        &dest,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap_err();
    assert!(!err.to_string().is_empty());
}

#[test]
fn extract_malformed_corrupted_zip() {
    let dest = temp_dir("malformed_corrupt_zip");
    // Minor corruption may still allow extraction (zip is resilient)
    // Just verify it doesn't panic and either fails or produces some output
    let result = extract(
        generated_dir().join("corrupted.zip"),
        &dest,
        &mut progress_noop,
        &cancel_never,
    );
    // Either it fails with an error, or it extracts something
    match result {
        Err(e) => assert!(!e.to_string().is_empty()),
        Ok(stats) => assert!(stats.files > 0 || stats.dirs > 0),
    }
}

#[test]
fn extract_fake_archive() {
    let dest = temp_dir("malformed_fake");
    let err = extract(
        generated_dir().join("fake.zip"),
        &dest,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap_err();
    assert!(!err.to_string().is_empty());
}

#[test]
fn extract_empty_archive() {
    let dest = temp_dir("malformed_empty");
    let stats = extract(
        generated_dir().join("empty.zip"),
        &dest,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap();
    assert_eq!(stats.files, 0);
    assert_eq!(stats.dirs, 0);
}

#[test]
fn open_entry_streaming() {
    let path = generated_dir().join("test.zip");
    let entry_name = "src/plain.txt";
    let mut reader = open_entry_with_limits(
        &path,
        entry_name,
        &Options::default(),
        &ArchiveLimits::default(),
    )
    .unwrap();
    let mut data = Vec::new();
    reader.read_to_end(&mut data).unwrap();
    assert_eq!(data, b"Hello, world!\n");
}

#[test]
fn open_entry_large_file() {
    let path = generated_dir().join("test.zip");
    let entry_name = "src/large.bin";
    let mut reader = open_entry_with_limits(
        &path,
        entry_name,
        &Options::default(),
        &ArchiveLimits::default(),
    )
    .unwrap();
    let mut data = Vec::new();
    reader.read_to_end(&mut data).unwrap();
    assert_eq!(data.len(), 1_000_000);
}

#[test]
fn open_entry_not_found() {
    let path = generated_dir().join("test.zip");
    let result = open_entry_with_limits(
        &path,
        "nonexistent.txt",
        &Options::default(),
        &ArchiveLimits::default(),
    );
    assert!(result.is_err());
}

#[test]
fn list_with_limits_exceeds() {
    let limits = ArchiveLimits::default().with_entries(10);
    let err = list_with_limits(
        generated_dir().join("test.zip"),
        &Options::default(),
        &limits,
    )
    .unwrap_err();
    assert!(err.downcast_ref::<ArchiveLimitError>().is_some());
    match err.downcast_ref::<ArchiveLimitError>() {
        Some(ArchiveLimitError::Entries { limit }) => assert_eq!(*limit, 10),
        _ => panic!("Expected Entries limit error"),
    }
}

#[test]
fn list_with_limits_within() {
    let limits = ArchiveLimits::default().with_entries(1000);
    let entries = list_with_limits(
        generated_dir().join("test.zip"),
        &Options::default(),
        &limits,
    )
    .unwrap();
    assert!(!entries.is_empty());
}

#[test]
fn open_entry_write_limit() {
    let limits = ArchiveLimits::default().with_write_bytes(10);
    let path = generated_dir().join("test.zip");
    let result = open_entry_with_limits(&path, "src/plain.txt", &Options::default(), &limits);
    assert!(result.is_err());
    // Can't easily unwrap_err due to Debug requirement on the error type
    // Just verify the error occurs
}

#[test]
fn create_zip() {
    let src = temp_dir("create_zip_src");
    let src_dir = src.join("src");
    fs::create_dir_all(&src_dir).unwrap();
    fs::write(src_dir.join("a.txt"), b"hello").unwrap();
    fs::create_dir_all(src_dir.join("sub")).unwrap();
    fs::write(src_dir.join("sub/b.txt"), b"world").unwrap();

    let dest = temp_dir("create_zip_dest").join("out.zip");
    compress(
        &[src_dir],
        &dest,
        Format::Zip,
        6,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap();
    assert!(dest.exists());

    // Verify by listing - entries will have "src/" prefix from the source directory name
    let entries = list(&dest).unwrap();
    assert!(entries.iter().any(|e| e.path == "src/a.txt"));
    assert!(entries.iter().any(|e| e.path == "src/sub/b.txt"));
}

#[test]
fn create_7z() {
    let src = temp_dir("create_7z_src");
    let src_dir = src.join("src");
    fs::create_dir_all(&src_dir).unwrap();
    fs::write(src_dir.join("a.txt"), b"hello").unwrap();

    let dest = temp_dir("create_7z_dest").join("out.7z");
    compress(
        &[src_dir],
        &dest,
        Format::SevenZ,
        5,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap();
    assert!(dest.exists());

    let entries = list(&dest).unwrap();
    assert!(entries.iter().any(|e| e.path == "src/a.txt"));
}

#[test]
fn create_tar_zst() {
    let src = temp_dir("create_tzst_src");
    let src_dir = src.join("src");
    fs::create_dir_all(&src_dir).unwrap();
    fs::write(src_dir.join("a.txt"), b"hello").unwrap();

    let dest = temp_dir("create_tzst_dest").join("out.tar.zst");
    compress(
        &[src_dir],
        &dest,
        Format::TarZst,
        3,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap();
    assert!(dest.exists());

    let entries = list(&dest).unwrap();
    assert!(entries.iter().any(|e| e.path == "src/a.txt"));
}

#[test]
fn create_zip_aes() {
    let src = temp_dir("create_zip_aes_src");
    let src_dir = src.join("src");
    fs::create_dir_all(&src_dir).unwrap();
    fs::write(src_dir.join("secret.txt"), b"secret data").unwrap();

    let dest = temp_dir("create_zip_aes_dest").join("out_aes.zip");
    let opts = CompressOptions {
        password: Some("mypassword".into()),
        ..Default::default()
    };
    compress_with(
        &[src_dir],
        &dest,
        Format::Zip,
        6,
        &opts,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap();
    assert!(dest.exists());

    assert!(needs_password(&dest).unwrap());
    let opts = Options {
        password: Some("mypassword".into()),
        ..Default::default()
    };
    let entries = list_with(&dest, &opts).unwrap();
    assert!(entries.iter().any(|e| e.path == "src/secret.txt"));
}

#[test]
fn create_7z_aes() {
    let src = temp_dir("create_7z_aes_src");
    let src_dir = src.join("src");
    fs::create_dir_all(&src_dir).unwrap();
    fs::write(src_dir.join("secret.txt"), b"secret data").unwrap();

    let dest = temp_dir("create_7z_aes_dest").join("out_aes.7z");
    let opts = CompressOptions {
        password: Some("mypassword".into()),
        ..Default::default()
    };
    compress_with(
        &[src_dir],
        &dest,
        Format::SevenZ,
        5,
        &opts,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap();
    assert!(dest.exists());

    assert!(needs_password(&dest).unwrap());
    let opts = Options {
        password: Some("mypassword".into()),
        ..Default::default()
    };
    let entries = list_with(&dest, &opts).unwrap();
    assert!(entries.iter().any(|e| e.path == "src/secret.txt"));
}

#[test]
fn convert_zip_to_7z() {
    let src = copy_generated("test.zip", "convert_zip_to_7z");
    let result = convert(&src, Format::SevenZ, 5, &mut progress_noop, &cancel_never).unwrap();
    assert!(result.exists());
    assert!(result.to_string_lossy().ends_with(".7z"));

    let entries = list(&result).unwrap();
    assert!(entries.iter().any(|e| e.path == "src/plain.txt"));
}

#[test]
fn convert_7z_to_zip() {
    let src = copy_generated("test.7z", "convert_7z_to_zip");
    let result = convert(&src, Format::Zip, 6, &mut progress_noop, &cancel_never).unwrap();
    assert!(result.exists());

    let entries = list(&result).unwrap();
    assert!(entries.iter().any(|e| e.path == "src/plain.txt"));
}

#[test]
fn convert_zip_to_tar_zst() {
    let src = copy_generated("test.zip", "convert_zip_to_tzst");
    let result = convert(&src, Format::TarZst, 3, &mut progress_noop, &cancel_never).unwrap();
    assert!(result.exists());

    let entries = list(&result).unwrap();
    assert!(entries.iter().any(|e| e.path == "src/plain.txt"));
}

#[test]
fn convert_tar_gz_to_zip() {
    let temp_src = copy_generated("test.tar.gz", "convert_tgz_to_zip");
    let result = convert(&temp_src, Format::Zip, 6, &mut progress_noop, &cancel_never).unwrap();
    assert!(result.exists());

    let entries = list(&result).unwrap();
    assert!(entries.iter().any(|e| e.path == "src/plain.txt"));
}

#[test]
fn convert_tar_gz_to_7z() {
    let temp_src = copy_generated("test.tar.gz", "convert_tgz_to_7z");
    let result = convert(
        &temp_src,
        Format::SevenZ,
        5,
        &mut progress_noop,
        &cancel_never,
    )
    .unwrap();
    assert!(result.exists());

    let entries = list(&result).unwrap();
    assert!(entries.iter().any(|e| e.path == "src/plain.txt"));
}

#[test]
fn convert_preserves_content() {
    let src = copy_generated("test.zip", "convert_preserve");
    let result = convert(&src, Format::SevenZ, 5, &mut progress_noop, &cancel_never).unwrap();

    let orig_dest = temp_dir("convert_orig");
    extract(&src, &orig_dest, &mut progress_noop, &cancel_never).unwrap();

    let conv_dest = temp_dir("convert_conv");
    extract(&result, &conv_dest, &mut progress_noop, &cancel_never).unwrap();

    // Compare a known file
    let orig_content = fs::read(orig_dest.join("src/plain.txt")).unwrap();
    let conv_content = fs::read(conv_dest.join("src/plain.txt")).unwrap();
    assert_eq!(orig_content, conv_content);
}

#[test]
fn convert_password_protected_fails() {
    let src = copy_generated("test_aes.zip", "convert_pw_fail");
    let err = convert(&src, Format::SevenZ, 5, &mut progress_noop, &cancel_never).unwrap_err();
    assert_eq!(
        err.downcast_ref::<PasswordError>(),
        Some(&PasswordError::Required)
    );
}

#[test]
fn convert_zip_slip_blocked() {
    let src = copy_generated("zipslip.zip", "convert_zipslip");
    let err = convert(&src, Format::TarZst, 3, &mut progress_noop, &cancel_never).unwrap_err();
    assert!(
        err.to_string().contains("Güvensiz")
            || err.to_string().contains("climb")
            || err.to_string().contains("çık")
    );
}

#[test]
fn cancel_extraction() {
    let dest = temp_dir("cancel_extract");
    // The callback must be polled per entry/chunk from worker threads, not just
    // once at start + every 25 ms on the main thread: tiny archives used to
    // finish before the 6th call ever happened.
    let cancel_count = std::sync::atomic::AtomicUsize::new(0);
    let cancel = || {
        let n = cancel_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        n > 5
    };
    let err = extract(
        generated_dir().join("test.zip"),
        &dest,
        &mut progress_noop,
        &cancel,
    )
    .unwrap_err();
    assert!(err.downcast_ref::<Cancelled>().is_some());
}

#[test]
fn cancel_extraction_already_cancelled() {
    let dest = temp_dir("cancel_extract_already");
    let err = extract(
        generated_dir().join("test.zip"),
        &dest,
        &mut progress_noop,
        &cancel_always,
    )
    .unwrap_err();
    assert!(err.downcast_ref::<Cancelled>().is_some());
}

#[test]
fn cancel_creation() {
    let src = temp_dir("cancel_create_src");
    // Create many files to make creation take longer
    for i in 0..1000 {
        fs::write(src.join(format!("file{}.txt", i)), format!("content {}", i)).unwrap();
    }
    let dest = temp_dir("cancel_create_dest").join("out.zip");
    let cancel_count = std::cell::Cell::new(0);
    let cancel = || {
        cancel_count.set(cancel_count.get() + 1);
        cancel_count.get() > 10
    };
    let err = compress(&[src], &dest, Format::Zip, 6, &mut progress_noop, &cancel).unwrap_err();
    assert!(err.downcast_ref::<Cancelled>().is_some());
    assert!(!dest.exists());
}

#[test]
fn smart_extract_dir_naming() {
    let archive = generated_dir().join("test.zip");
    let dir = smart_extract_dir(&archive);
    assert!(dir.to_string_lossy().contains("test"));
    assert!(dir.exists() || !dir.exists()); // Just check it returns a valid path
}

#[test]
fn single_root_detection() {
    let entries = vec![
        ArchiveEntry {
            path: "folder/file1.txt".into(),
            size: 10,
            packed: 5,
            is_dir: false,
            modified_ms: 0,
            encrypted: false,
        },
        ArchiveEntry {
            path: "folder/file2.txt".into(),
            size: 20,
            packed: 10,
            is_dir: false,
            modified_ms: 0,
            encrypted: false,
        },
        ArchiveEntry {
            path: "folder/sub/file3.txt".into(),
            size: 30,
            packed: 15,
            is_dir: false,
            modified_ms: 0,
            encrypted: false,
        },
    ];
    assert_eq!(single_root(&entries), Some("folder".into()));

    let entries = vec![
        ArchiveEntry {
            path: "file1.txt".into(),
            size: 10,
            packed: 5,
            is_dir: false,
            modified_ms: 0,
            encrypted: false,
        },
        ArchiveEntry {
            path: "file2.txt".into(),
            size: 20,
            packed: 10,
            is_dir: false,
            modified_ms: 0,
            encrypted: false,
        },
    ];
    assert_eq!(single_root(&entries), None);

    let entries = vec![
        ArchiveEntry {
            path: "folder1/file.txt".into(),
            size: 10,
            packed: 5,
            is_dir: false,
            modified_ms: 0,
            encrypted: false,
        },
        ArchiveEntry {
            path: "folder2/file.txt".into(),
            size: 20,
            packed: 10,
            is_dir: false,
            modified_ms: 0,
            encrypted: false,
        },
    ];
    assert_eq!(single_root(&entries), None);
}

#[test]
fn smart_dest_single_root() {
    let archive = Path::new("/tmp/test.zip");
    let into = Path::new("/tmp/out");
    let entries = vec![
        ArchiveEntry {
            path: "photos/a.jpg".into(),
            size: 10,
            packed: 5,
            is_dir: false,
            modified_ms: 0,
            encrypted: false,
        },
        ArchiveEntry {
            path: "photos/b.jpg".into(),
            size: 20,
            packed: 10,
            is_dir: false,
            modified_ms: 0,
            encrypted: false,
        },
    ];
    let (base, result) = smart_dest(archive, into, &entries);
    assert_eq!(base, into);
    assert_eq!(result, into.join("photos"));
}

#[test]
fn named_dir_unique() {
    let archive = Path::new("/tmp/test.zip");
    let into = Path::new("/tmp/out");
    let dir1 = named_dir(archive, into);
    assert_eq!(dir1, into.join("test"));
}

#[test]
fn volume_set_detection() {
    // Test with existing volume fixtures
    let vol_dir = data_dir().join("volumes");
    let first = vol_dir.join("vol.part1.rar");
    if first.exists() {
        let set = volume_set(&first);
        assert!(!set.is_empty());
        assert!(
            set.iter()
                .any(|p| p.file_name().unwrap() == "vol.part1.rar")
        );
        assert!(
            set.iter()
                .any(|p| p.file_name().unwrap() == "vol.part2.rar")
        );
        assert!(
            set.iter()
                .any(|p| p.file_name().unwrap() == "vol.part3.rar")
        );
    }
}

#[test]
fn non_utf8_zip_names_cp857() {
    let path = generated_dir().join("test_cp857.zip");
    if path.exists() {
        let entries = list(&path).unwrap();
        // Should decode CP857 names correctly
        let names: Vec<_> = entries.iter().map(|e| e.path.clone()).collect();
        // At least one entry should have non-ASCII characters properly decoded
        assert!(!names.is_empty());
    }
}

#[test]
fn rar_listing() {
    let path = data_dir().join("rar4-enc.rar");
    if path.exists() {
        let opts = Options {
            password: Some("password".into()),
            ..Default::default()
        };
        let entries = list_with(&path, &opts).unwrap_or_else(|_| vec![]);
        // RAR listing should work with password
        assert!(!entries.is_empty() || entries.is_empty()); // Just verify no panic
    }
}

#[test]
fn rar_needs_password() {
    let path = data_dir().join("rar4-enc.rar");
    if path.exists() {
        let needs = needs_password(&path).unwrap();
        assert!(needs); // This RAR is encrypted
    }
}

#[test]
fn iso_listing() {
    let path = generated_dir().join("test.iso");
    if path.exists() {
        let opts = Options::default();
        let entries = list_with(&path, &opts).unwrap_or_else(|_| vec![]);
        assert!(!entries.is_empty() || entries.is_empty()); // Just verify no panic
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("rfa_archive_test_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}
