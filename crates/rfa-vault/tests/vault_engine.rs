//! Integration tests for the encrypted vault engine using synthetic data in temp dirs.

use rfa_vault::crypto::sha256_hex;
use rfa_vault::{
    KDF_ALGORITHM, KdfParams, Keystore, MemoryKeystore, Vault, VaultConfig, VaultEntryInfo,
    VaultError,
};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const PW: &str = "correct horse battery staple";
const RPW: &str = "recovery password 2026";
const FILE_PW: &str = "recovery-file-password";

fn test_config() -> VaultConfig {
    VaultConfig {
        chunk_size: 256,
        kdf_iterations: 10_000,
    }
}

fn new_keystore() -> Arc<MemoryKeystore> {
    Arc::new(MemoryKeystore::new())
}

fn create_vault(root: &Path) -> (Vault, Arc<MemoryKeystore>) {
    let keystore = new_keystore();
    let vault = Vault::create(root, PW, test_config(), keystore.clone()).expect("create vault");
    (vault, keystore)
}

fn open_expect_err(root: &Path, keystore: Arc<dyn Keystore>) -> VaultError {
    match Vault::open(root, keystore) {
        Ok(_) => panic!("expected Vault::open to fail"),
        Err(err) => err,
    }
}

fn create_expect_err(root: &Path, keystore: Arc<dyn Keystore>) -> VaultError {
    match Vault::create(root, PW, test_config(), keystore) {
        Ok(_) => panic!("expected Vault::create to fail"),
        Err(err) => err,
    }
}

fn sample_data(len: usize) -> Vec<u8> {
    (0..len)
        .map(|index| ((index * 31 + 7) % 251) as u8)
        .collect()
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

fn blob_files(root: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(root.join("blobs"))
        .expect("read blobs dir")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("rfav"))
        .collect();
    files.sort();
    files
}

fn temp_files_in(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .expect("read dir")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| name.ends_with(".tmp"))
        .collect()
}

fn all_paths_under(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("read dir") {
            let entry = entry.expect("entry");
            let path = entry.path();
            if path.is_dir() {
                stack.push(path.clone());
            }
            out.push(path);
        }
    }
    out
}

fn entry<'a>(list: &'a [VaultEntryInfo], name: &str) -> &'a VaultEntryInfo {
    list.iter()
        .find(|info| info.name == name)
        .unwrap_or_else(|| panic!("entry {name} missing"))
}

#[test]
fn vault_round_trip_chunked_and_persisted() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("vault");
    let out_dir = tmp.path().join("out");
    fs::create_dir_all(&out_dir).expect("out dir");
    let (mut vault, _keystore) = create_vault(&root);
    assert!(!vault.is_locked());

    let cases: Vec<(&str, usize)> = vec![
        ("empty.bin", 0),
        ("one.bin", 1),
        ("chunk-1.bin", 255),
        ("chunk.bin", 256),
        ("chunk+1.bin", 257),
        ("multi.bin", 256 * 4 + 33),
    ];
    let mut expected: Vec<(String, Vec<u8>, VaultEntryInfo)> = Vec::new();
    for (name, len) in &cases {
        let data = sample_data(*len);
        let info = vault
            .add_reader(Cursor::new(data.clone()), name, data.len() as u64)
            .expect("add_reader");
        assert_eq!(info.name, *name);
        assert_eq!(info.size, data.len() as u64);
        assert_eq!(info.sha256, sha256_hex(&data));
        assert_eq!(info.chunk_size, 256);
        let expected_chunks = if data.is_empty() {
            1
        } else {
            data.len().div_ceil(256) as u32
        };
        assert_eq!(info.chunks, expected_chunks);
        vault.verify_file(name).expect("verify_file");
        expected.push(((*name).to_string(), data, info));
    }

    // Add one file from a real source path (the source must stay untouched).
    let source_path = tmp.path().join("source-note.txt");
    let source_bytes = b"from disk source content".to_vec();
    fs::write(&source_path, &source_bytes).expect("write source");
    let disk_info = vault
        .add_file(&source_path, "from-disk.txt")
        .expect("add_file");
    assert_eq!(fs::read(&source_path).expect("read source"), source_bytes);
    assert_eq!(disk_info.sha256, sha256_hex(&source_bytes));

    // Listing is sorted by name and includes every entry.
    let list = vault.list().expect("list");
    let names: Vec<&str> = list.iter().map(|info| info.name.as_str()).collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted);
    assert_eq!(list.len(), cases.len() + 1);
    assert_eq!(entry(&list, "multi.bin").size, (256 * 4 + 33) as u64);

    // Duplicate names and unsafe names are rejected (no silent overwrite).
    let dup = vault.add_reader(Cursor::new(vec![1u8, 2, 3]), "one.bin", 3);
    assert!(matches!(dup, Err(VaultError::EntryExists(_))));
    for bad_name in ["", "a/b", "..", "x\0y", "dir\\file"] {
        let res = vault.add_reader(Cursor::new(vec![1u8]), bad_name, 1);
        assert!(
            matches!(res, Err(VaultError::InvalidName(_))),
            "name {bad_name:?} should be rejected"
        );
    }

    // Verify every entry.
    let report = vault.verify_all().expect("verify_all");
    assert!(report.is_ok());
    assert_eq!(report.verified.len(), cases.len() + 1);
    assert!(report.failures.is_empty());

    // Extract every entry and compare bytes.
    for (name, data, _) in &expected {
        let out_path = out_dir.join(name);
        vault.extract_file(name, &out_path).expect("extract");
        assert_eq!(&fs::read(&out_path).expect("read extracted"), data);
    }
    let disk_out = out_dir.join("from-disk.txt");
    vault
        .extract_file("from-disk.txt", &disk_out)
        .expect("extract disk file");
    assert_eq!(fs::read(&disk_out).expect("read extracted"), source_bytes);

    // Locking blocks every data operation.
    vault.lock();
    assert!(vault.is_locked());
    assert!(matches!(vault.list(), Err(VaultError::Locked)));
    assert!(matches!(
        vault.add_reader(Cursor::new(vec![0u8; 4]), "locked.bin", 4),
        Err(VaultError::Locked)
    ));
    assert!(matches!(
        vault.extract_file("one.bin", &out_dir.join("never.bin")),
        Err(VaultError::Locked)
    ));
    assert!(matches!(
        vault.verify_file("one.bin"),
        Err(VaultError::Locked)
    ));
    assert!(matches!(vault.verify_all(), Err(VaultError::Locked)));
    assert!(matches!(
        vault.delete_file("one.bin"),
        Err(VaultError::Locked)
    ));
    assert!(matches!(
        vault.export_recovery_file(FILE_PW),
        Err(VaultError::Locked)
    ));

    // Reopen from disk with a fresh (empty) keystore: password unlock must work.
    drop(vault);
    let mut reopened = Vault::open(&root, new_keystore()).expect("reopen");
    assert!(reopened.is_locked());
    assert_eq!(
        reopened.delete_file("one.bin").unwrap_err().to_string(),
        "vault is locked"
    );
    reopened.unlock_with_password(PW).expect("unlock reopened");
    let reopened_list = reopened.list().expect("list reopened");
    assert_eq!(reopened_list.len(), cases.len() + 1);
    assert_eq!(
        entry(&reopened_list, "multi.bin").sha256,
        sha256_hex(&sample_data(256 * 4 + 33))
    );

    // Delete removes the entry and its encrypted blob, and survives a reopen.
    reopened.delete_file("multi.bin").expect("delete");
    assert!(matches!(
        reopened.verify_file("multi.bin"),
        Err(VaultError::EntryNotFound(_))
    ));
    assert!(matches!(
        reopened.delete_file("multi.bin"),
        Err(VaultError::EntryNotFound(_))
    ));
    drop(reopened);
    let mut third = Vault::open(&root, new_keystore()).expect("reopen third");
    third.unlock_with_password(PW).expect("unlock third");
    let third_list = third.list().expect("list third");
    assert_eq!(third_list.len(), cases.len());
    assert!(third_list.iter().all(|info| info.name != "multi.bin"));
    assert_eq!(blob_files(&root).len(), cases.len());
}

#[test]
fn wrong_password_keystore_recovery_and_password_changes() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("vault");
    let (mut vault, _keystore) = create_vault(&root);
    let data = sample_data(300);
    vault
        .add_reader(Cursor::new(data.clone()), "note.txt", data.len() as u64)
        .expect("add");
    let vault_id = vault.vault_id().to_string();
    assert!(vault.has_keystore_wrap());

    // Wrong password is a typed credential error and leaves the vault locked.
    vault.lock();
    let err = vault
        .unlock_with_password("wrong password entirely")
        .unwrap_err();
    assert!(matches!(err, VaultError::InvalidCredentials));
    assert!(vault.is_locked());
    // A failed unlock attempt does not corrupt the vault.
    vault
        .unlock_with_password(PW)
        .expect("unlock after wrong attempt");
    assert_eq!(vault.list().expect("list").len(), 1);

    // Keystore unlock works while the same keystore is present.
    vault.lock();
    vault.unlock_with_keystore().expect("keystore unlock");
    assert_eq!(vault.list().expect("list").len(), 1);

    // A fresh/empty keystore (simulating app reinstall or key invalidation) fails cleanly,
    // but the password still unlocks the same vault.
    drop(vault);
    let mut reopened = Vault::open(&root, new_keystore()).expect("reopen");
    let ks_err = reopened.unlock_with_keystore().unwrap_err();
    assert!(matches!(&ks_err, VaultError::Keystore(_)), "got {ks_err:?}");
    assert!(reopened.is_locked());
    reopened.unlock_with_password(PW).expect("password unlock");

    // Separate recovery password.
    assert!(!reopened.has_recovery_password());
    assert!(matches!(
        reopened.unlock_with_recovery_password(RPW),
        Err(VaultError::RecoveryNotConfigured)
    ));
    reopened
        .set_recovery_password(PW, RPW)
        .expect("set recovery");
    assert!(reopened.has_recovery_password());
    reopened.lock();
    assert!(matches!(
        reopened.unlock_with_recovery_password("wrong recovery password"),
        Err(VaultError::InvalidCredentials)
    ));
    reopened
        .unlock_with_recovery_password(RPW)
        .expect("recovery unlock");
    assert_eq!(reopened.list().expect("list").len(), 1);

    // A wrong primary password cannot set or clear recovery data.
    assert!(matches!(
        reopened.set_recovery_password("not the vault password", "another recovery pw"),
        Err(VaultError::InvalidCredentials)
    ));

    // Recovery file export/import.
    let recovery_json = reopened
        .export_recovery_file(FILE_PW)
        .expect("export recovery file");
    assert!(recovery_json.contains(vault_id.as_str()));
    drop(reopened);
    let mut from_file = Vault::open(&root, new_keystore()).expect("open for file recovery");
    assert!(matches!(
        from_file.unlock_with_recovery_file("wrong file password", &recovery_json),
        Err(VaultError::InvalidCredentials)
    ));
    from_file
        .unlock_with_recovery_file(FILE_PW, &recovery_json)
        .expect("recovery file unlock");
    assert_eq!(from_file.list().expect("list").len(), 1);

    // A recovery file from a different vault is rejected before any decryption attempt.
    let other_root = tmp.path().join("other-vault");
    let other_keystore = new_keystore();
    let other_vault =
        Vault::create(&other_root, PW, test_config(), other_keystore.clone()).expect("other vault");
    let other_recovery = other_vault
        .export_recovery_file(FILE_PW)
        .expect("other recovery");
    assert!(matches!(
        from_file.unlock_with_recovery_file(FILE_PW, &other_recovery),
        Err(VaultError::RecoveryMismatch)
    ));
    // A tampered recovery file with a different vault_id field is also rejected.
    let mut tampered: serde_json::Value =
        serde_json::from_str(&recovery_json).expect("recovery json");
    tampered["vault_id"] = serde_json::Value::String("00000000000000000000000000000000".into());
    let tampered_text = serde_json::to_string(&tampered).expect("json");
    assert!(matches!(
        from_file.unlock_with_recovery_file(FILE_PW, &tampered_text),
        Err(VaultError::RecoveryMismatch)
    ));

    // Change password: wrong current password rejected, old password stops working.
    assert!(matches!(
        from_file.change_password("wrong current password", "new password value"),
        Err(VaultError::InvalidCredentials)
    ));
    from_file
        .change_password(PW, "new vault password")
        .expect("change password");
    from_file.lock();
    assert!(matches!(
        from_file.unlock_with_password(PW),
        Err(VaultError::InvalidCredentials)
    ));
    from_file
        .unlock_with_password("new vault password")
        .expect("unlock with new password");
    // Files were not re-encrypted by the password change.
    let out = tmp.path().join("note-out.txt");
    from_file
        .extract_file("note.txt", &out)
        .expect("extract after rewrap");
    assert_eq!(fs::read(&out).expect("read"), data);

    // Clear recovery password.
    from_file
        .clear_recovery_password("new vault password")
        .expect("clear recovery");
    assert!(!from_file.has_recovery_password());
    from_file.lock();
    assert!(matches!(
        from_file.unlock_with_recovery_password(RPW),
        Err(VaultError::RecoveryNotConfigured)
    ));
    // Setting a recovery password works while locked (verifies the primary password).
    assert!(matches!(
        from_file.set_recovery_password("wrong password value", "another recovery pw"),
        Err(VaultError::InvalidCredentials)
    ));
    from_file
        .set_recovery_password("new vault password", "another recovery pw")
        .expect("set recovery while locked");
    assert!(from_file.has_recovery_password());
    from_file
        .unlock_with_recovery_password("another recovery pw")
        .expect("unlock with second recovery password");

    // Creating over an existing vault is refused.
    let err = create_expect_err(&root, new_keystore());
    assert!(matches!(err, VaultError::AlreadyExists(_)));

    // Short passwords are refused at creation.
    let short_root = tmp.path().join("short-pw-vault");
    let short = Vault::create(&short_root, "short", test_config(), new_keystore());
    assert!(matches!(short, Err(VaultError::InvalidConfig(_))));
    assert!(!short_root.join("vault.json").exists());
}

#[test]
fn file_names_and_contents_are_hidden_on_disk() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("vault");
    let (mut vault, _keystore) = create_vault(&root);
    let secret_name = "secret-tax-return-2026.pdf";
    let secret_content =
        b"TOP SECRET PLAINTEXT CONTENT 0123456789 repeated repeated repeated".to_vec();
    vault
        .add_reader(
            Cursor::new(secret_content.clone()),
            secret_name,
            secret_content.len() as u64,
        )
        .expect("add secret file");
    // Also add a second file to make sure metadata with multiple names stays hidden.
    vault
        .add_reader(
            Cursor::new(b"another secret body".to_vec()),
            "passport-scan.png",
            19,
        )
        .expect("add second");
    vault.lock();

    let mut saw_vault_json = false;
    let mut saw_meta = false;
    let mut saw_blob = false;
    for path in all_paths_under(&root) {
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("")
            .to_string();
        assert!(
            !file_name.contains("secret"),
            "file name leaked: {file_name}"
        );
        assert!(
            !file_name.contains("passport"),
            "file name leaked: {file_name}"
        );
        assert!(
            !file_name.contains("tax-return"),
            "file name leaked: {file_name}"
        );
        assert!(
            !file_name.ends_with(".pdf"),
            "file name leaked: {file_name}"
        );
        assert!(
            !file_name.ends_with(".tmp"),
            "temp file left behind: {file_name}"
        );
        if file_name == "vault.json" {
            saw_vault_json = true;
        }
        if file_name == "meta.dat" {
            saw_meta = true;
        }
        if file_name.ends_with(".rfav") {
            saw_blob = true;
        }
        if path.is_file() {
            let bytes = fs::read(&path).expect("read vault file");
            assert!(
                !contains_subslice(&bytes, secret_name.as_bytes()),
                "entry name leaked in {}",
                path.display()
            );
            assert!(
                !contains_subslice(&bytes, b"passport-scan.png"),
                "entry name leaked in {}",
                path.display()
            );
            assert!(
                !contains_subslice(&bytes, &secret_content[..32]),
                "plaintext leaked in {}",
                path.display()
            );
            assert!(
                !contains_subslice(&bytes, b"another secret body"),
                "plaintext leaked in {}",
                path.display()
            );
        }
    }
    assert!(
        saw_vault_json && saw_meta && saw_blob,
        "unexpected vault layout"
    );
    assert_eq!(blob_files(&root).len(), 2);
    // Blob file names are random ids, not derived from entry names.
    for blob in blob_files(&root) {
        let stem = blob.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        assert_eq!(stem.len(), 24, "blob id should be 24 hex chars: {stem}");
        assert!(stem.chars().all(|ch| ch.is_ascii_hexdigit()));
    }

    // Locked vault does not reveal names.
    assert!(matches!(vault.list(), Err(VaultError::Locked)));
    vault.unlock_with_password(PW).expect("unlock");
    let list = vault.list().expect("list");
    assert_eq!(list.len(), 2);
    assert_eq!(entry(&list, secret_name).size, secret_content.len() as u64);
    assert_eq!(entry(&list, "passport-scan.png").size, 19);
}

fn chunk_offsets(blob: &[u8], chunks: usize) -> Vec<(usize, usize)> {
    // Returns (offset of framing length prefix, plaintext length) for each chunk.
    let mut offsets = Vec::new();
    let mut offset = rfa_vault::BLOB_HEADER_LEN;
    for _ in 0..chunks {
        let len = u32::from_le_bytes([
            blob[offset],
            blob[offset + 1],
            blob[offset + 2],
            blob[offset + 3],
        ]) as usize;
        offsets.push((offset, len));
        offset += 4 + len + 16;
    }
    assert_eq!(offset, blob.len(), "chunk framing must cover the blob");
    offsets
}

#[test]
fn tampered_vault_data_is_rejected_with_typed_errors() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("vault");
    let (mut vault, _keystore) = create_vault(&root);
    let data = sample_data(256 * 3 + 11); // 4 chunks with chunk_size 256
    vault
        .add_reader(Cursor::new(data.clone()), "data.bin", data.len() as u64)
        .expect("add");
    let blobs = blob_files(&root);
    assert_eq!(blobs.len(), 1);
    let blob_path = blobs[0].clone();
    let original_blob = fs::read(&blob_path).expect("read blob");
    let offsets = chunk_offsets(&original_blob, 4);
    let extract_dir = tmp.path().join("extract");
    fs::create_dir_all(&extract_dir).expect("extract dir");

    // 1. Tamper each chunk individually.
    for (chunk_index, (offset, len)) in offsets.iter().enumerate() {
        let mut tampered = original_blob.clone();
        tampered[offset + 4 + len / 2] ^= 0x01;
        fs::write(&blob_path, &tampered).expect("write tampered");
        match vault.verify_file("data.bin") {
            Err(VaultError::ChunkAuthenticationFailed { chunk, .. }) => {
                assert_eq!(chunk, chunk_index as u32)
            }
            other => panic!("unexpected verify result for chunk {chunk_index}: {other:?}"),
        }
        let dest = extract_dir.join(format!("tampered-{chunk_index}.bin"));
        let err = vault
            .extract_file("data.bin", &dest)
            .expect_err("extract must fail");
        assert!(matches!(err, VaultError::ChunkAuthenticationFailed { .. }));
        assert!(
            !dest.exists(),
            "tampered extract must not create destination"
        );
        assert!(
            temp_files_in(&extract_dir).is_empty(),
            "extract temp file leaked"
        );
    }
    // verify_all reports the failure without aborting.
    let mut tampered = original_blob.clone();
    tampered[offsets[1].0 + 4 + 10] ^= 0x01;
    fs::write(&blob_path, &tampered).expect("write tampered");
    let report = vault.verify_all().expect("verify_all runs");
    assert!(!report.is_ok());
    assert_eq!(report.failures.len(), 1);
    assert_eq!(report.failures[0].name, "data.bin");
    assert!(report.verified.is_empty());

    // 2. Reorder chunks 0 and 1 (both 256 bytes, so framing still parses).
    let mut reordered = original_blob.clone();
    let (off0, len0) = offsets[0];
    let (off1, len1) = offsets[1];
    assert_eq!(len0, len1);
    let chunk0 = original_blob[off0..off0 + 4 + len0 + 16].to_vec();
    let chunk1 = original_blob[off1..off1 + 4 + len1 + 16].to_vec();
    reordered[off0..off0 + chunk1.len()].copy_from_slice(&chunk1);
    reordered[off1..off1 + chunk0.len()].copy_from_slice(&chunk0);
    fs::write(&blob_path, &reordered).expect("write reordered");
    assert!(matches!(
        vault.verify_file("data.bin"),
        Err(VaultError::ChunkAuthenticationFailed { chunk: 0, .. })
    ));

    // 3. Truncate, append and replace with garbage / empty file.
    let truncated = original_blob[..original_blob.len() - 7].to_vec();
    fs::write(&blob_path, &truncated).expect("write truncated");
    assert!(matches!(
        vault.verify_file("data.bin"),
        Err(VaultError::Truncated { .. })
    ));

    let mut appended = original_blob.clone();
    appended.push(0xAA);
    fs::write(&blob_path, &appended).expect("write appended");
    assert!(matches!(
        vault.verify_file("data.bin"),
        Err(VaultError::TrailingData { .. })
    ));

    fs::write(&blob_path, b"not a valid blob").expect("write garbage");
    assert!(matches!(
        vault.verify_file("data.bin"),
        Err(VaultError::Truncated { .. }) | Err(VaultError::CorruptBlobHeader { .. })
    ));
    fs::write(&blob_path, b"").expect("write empty");
    assert!(matches!(
        vault.verify_file("data.bin"),
        Err(VaultError::CorruptBlobHeader { .. })
    ));

    // Remove the blob entirely: typed not-found error rather than silent success.
    fs::remove_file(&blob_path).expect("remove blob");
    assert!(matches!(
        vault.verify_file("data.bin"),
        Err(VaultError::BlobNotFound(_))
    ));
    fs::write(&blob_path, &original_blob).expect("restore blob");
    vault
        .verify_file("data.bin")
        .expect("restored blob verifies");

    // 4. Tampered metadata fails authentication on unlock.
    let meta_path = root.join("meta.dat");
    let original_meta = fs::read(&meta_path).expect("read meta");
    let mut tampered_meta = original_meta.clone();
    let last = tampered_meta.len() - 1;
    tampered_meta[last] ^= 0x01;
    fs::write(&meta_path, &tampered_meta).expect("write meta tamper");
    drop(vault);
    let mut reopened = Vault::open(&root, new_keystore()).expect("open");
    assert!(matches!(
        reopened.unlock_with_password(PW),
        Err(VaultError::MetadataAuthenticationFailed)
    ));
    assert!(reopened.is_locked());
    // Wrong password is still reported as invalid credentials, not metadata failure.
    assert!(matches!(
        reopened.unlock_with_password("wrong password entirely"),
        Err(VaultError::InvalidCredentials)
    ));
    fs::write(&meta_path, &original_meta).expect("restore meta");
    reopened
        .unlock_with_password(PW)
        .expect("unlock after meta restore");

    // 5. Tampered header fields.
    let header_path = root.join("vault.json");
    let original_header = fs::read_to_string(&header_path).expect("read header");
    let mut header_value: serde_json::Value =
        serde_json::from_str(&original_header).expect("header json");

    let mut bad_format = header_value.clone();
    bad_format["format"] = serde_json::json!(99);
    fs::write(&header_path, serde_json::to_vec(&bad_format).expect("json")).expect("write header");
    assert!(matches!(
        open_expect_err(&root, new_keystore()),
        VaultError::UnsupportedFormat(99)
    ));

    let mut bad_kdf = header_value.clone();
    bad_kdf["kdf"] = serde_json::Value::String("argon2id".into());
    fs::write(&header_path, serde_json::to_vec(&bad_kdf).expect("json")).expect("write header");
    assert!(matches!(
        open_expect_err(&root, new_keystore()),
        VaultError::CorruptHeader(_)
    ));

    let mut bad_iterations = header_value.clone();
    bad_iterations["password_wrap"]["iterations"] = serde_json::json!(1);
    fs::write(
        &header_path,
        serde_json::to_vec(&bad_iterations).expect("json"),
    )
    .expect("write header");
    assert!(matches!(
        open_expect_err(&root, new_keystore()),
        VaultError::CorruptHeader(_)
    ));

    let mut bad_chunk = header_value.clone();
    bad_chunk["chunk_size"] = serde_json::json!(1);
    fs::write(&header_path, serde_json::to_vec(&bad_chunk).expect("json")).expect("write header");
    assert!(matches!(
        open_expect_err(&root, new_keystore()),
        VaultError::CorruptHeader(_)
    ));
    fs::write(&header_path, &original_header).expect("restore header");

    // Tampered password wrap ciphertext opens structurally but fails as bad credentials.
    let mut bad_wrap = header_value.clone();
    let ciphertext = bad_wrap["password_wrap"]["ciphertext"]
        .as_str()
        .expect("ciphertext")
        .to_string();
    let flipped_first = if ciphertext.starts_with('0') {
        '1'
    } else {
        '0'
    };
    let mutated = format!("{flipped_first}{}", &ciphertext[1..]);
    bad_wrap["password_wrap"]["ciphertext"] = serde_json::Value::String(mutated);
    fs::write(&header_path, serde_json::to_vec(&bad_wrap).expect("json")).expect("write header");
    let mut bad_open = Vault::open(&root, new_keystore()).expect("structurally valid header");
    assert!(matches!(
        bad_open.unlock_with_password(PW),
        Err(VaultError::InvalidCredentials)
    ));
    fs::write(&header_path, &original_header).expect("restore header");
    let mut good_open = Vault::open(&root, new_keystore()).expect("open restored");
    good_open
        .unlock_with_password(PW)
        .expect("unlock restored vault");
    let list = good_open.list().expect("list");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].sha256, sha256_hex(&data));
}

struct FailingReader {
    remaining: usize,
}

impl Read for FailingReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.remaining == 0 {
            return Err(std::io::Error::other("synthetic read failure"));
        }
        let n = buf.len().min(self.remaining).min(64);
        for byte in &mut buf[..n] {
            *byte = 0xAB;
        }
        self.remaining -= n;
        Ok(n)
    }
}

#[test]
fn failed_add_and_extract_leave_no_partial_state() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("vault");
    let (mut vault, _keystore) = create_vault(&root);
    let original = sample_data(400);
    vault
        .add_reader(
            Cursor::new(original.clone()),
            "original.bin",
            original.len() as u64,
        )
        .expect("add original");
    let blobs_after_original = blob_files(&root);
    assert_eq!(blobs_after_original.len(), 1);
    let blob_count = |root: &Path| {
        fs::read_dir(root.join("blobs"))
            .expect("read blobs")
            .filter_map(|entry| entry.ok())
            .count()
    };
    assert_eq!(blob_count(&root), 1);

    // Source shorter than declared length -> SourceChanged, nothing committed.
    let short = vault.add_reader(Cursor::new(vec![0u8; 10]), "short.bin", 1000);
    assert!(matches!(
        short,
        Err(VaultError::SourceChanged { expected: 1000 })
    ));
    assert_eq!(vault.list().expect("list").len(), 1);
    assert_eq!(blob_count(&root), 1, "no blob or temp may be left behind");

    // Source longer than declared length -> SourceChanged.
    let long = vault.add_reader(Cursor::new(vec![0u8; 1001]), "long.bin", 1000);
    assert!(matches!(
        long,
        Err(VaultError::SourceChanged { expected: 1000 })
    ));
    assert_eq!(vault.list().expect("list").len(), 1);
    assert_eq!(blob_count(&root), 1);

    // Mid-stream I/O failure after a full chunk was already written to the temp blob.
    let failing = vault.add_reader(FailingReader { remaining: 300 }, "failing.bin", 600);
    assert!(matches!(failing, Err(VaultError::Io(_))));
    assert_eq!(vault.list().expect("list").len(), 1);
    assert_eq!(
        blob_count(&root),
        1,
        "temp blob must be removed after read failure"
    );

    // Metadata commit failure: simulate by making meta.dat impossible to replace with a file.
    let meta_path = root.join("meta.dat");
    let saved_meta = fs::read(&meta_path).expect("read meta");
    fs::remove_file(&meta_path).expect("remove meta");
    fs::create_dir(&meta_path).expect("meta dir placeholder");
    let meta_fail = vault.add_reader(Cursor::new(vec![0x11u8; 300]), "meta-fail.bin", 300);
    assert!(matches!(meta_fail, Err(VaultError::Io(_))));
    // In-memory metadata is unchanged and the unreferenced new blob was cleaned up.
    assert_eq!(vault.list().expect("list").len(), 1);
    assert_eq!(
        blob_count(&root),
        1,
        "unreferenced blob must be removed after meta failure"
    );
    fs::remove_dir(&meta_path).expect("remove meta dir");
    fs::write(&meta_path, &saved_meta).expect("restore meta");
    // The vault is still usable after the failed commit.
    vault
        .add_reader(Cursor::new(vec![0x22u8; 300]), "after.bin", 300)
        .expect("add after failures");
    assert_eq!(vault.list().expect("list").len(), 2);

    // Extract must not overwrite an existing destination.
    let out_dir = tmp.path().join("out");
    fs::create_dir_all(&out_dir).expect("out dir");
    let existing = out_dir.join("existing.bin");
    fs::write(&existing, b"keep me intact").expect("write existing");
    let err = vault
        .extract_file("original.bin", &existing)
        .expect_err("no overwrite");
    assert!(matches!(err, VaultError::DestinationExists(_)));
    assert_eq!(
        fs::read(&existing).expect("read existing"),
        b"keep me intact"
    );
    assert!(temp_files_in(&out_dir).is_empty());

    // Successful extract leaves no temp files and matches bytes.
    let fresh = out_dir.join("fresh.bin");
    vault
        .extract_file("original.bin", &fresh)
        .expect("extract fresh");
    assert_eq!(fs::read(&fresh).expect("read fresh"), original);
    assert!(temp_files_in(&out_dir).is_empty());

    // Failed extract due to a tampered blob leaves no destination or temp file.
    let blobs = blob_files(&root);
    // Find the blob for "original.bin" by tampering each candidate and extracting by name.
    let mut tampered_some = false;
    for blob_path in blobs {
        let bytes = fs::read(&blob_path).expect("read blob");
        if bytes.len() < rfa_vault::BLOB_HEADER_LEN + 8 {
            continue;
        }
        let mut bad = bytes.clone();
        let last = bad.len() - 1;
        bad[last] ^= 0x01;
        fs::write(&blob_path, &bad).expect("write tamper");
        let dest = out_dir.join(format!(
            "tampered-{}.bin",
            blob_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("x")
        ));
        match vault.extract_file("original.bin", &dest) {
            Ok(()) => {
                // This blob belonged to another entry (after.bin); restore and continue.
                fs::write(&blob_path, &bytes).expect("restore");
                fs::remove_file(&dest).expect("remove extracted other file");
            }
            Err(err) => {
                assert!(
                    matches!(
                        &err,
                        VaultError::ChunkAuthenticationFailed { .. } | VaultError::Truncated { .. }
                    ),
                    "unexpected tamper error: {err:?}"
                );
                assert!(
                    !dest.exists(),
                    "tampered extract must not create destination"
                );
                assert!(
                    temp_files_in(&out_dir).is_empty(),
                    "extract temp file leaked"
                );
                fs::write(&blob_path, &bytes).expect("restore blob");
                tampered_some = true;
                break;
            }
        }
    }
    assert!(tampered_some, "expected to tamper the original.bin blob");
    let final_list = vault.list().expect("final list");
    assert_eq!(final_list.len(), 2);
    let final_report = vault.verify_all().expect("verify_all");
    assert!(
        final_report.is_ok(),
        "all entries must verify after restore: {final_report:?}"
    );
}

fn argon2_test_params() -> KdfParams {
    KdfParams::Argon2id {
        memory_kib: 8 * 1024,
        iterations: 1,
        parallelism: 1,
    }
}

#[test]
fn argon2id_creation_migration_and_legacy_header_compatibility() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("argon-vault");
    let keystore = new_keystore();
    let mut vault = Vault::create_with_kdf(
        &root,
        PW,
        test_config(),
        argon2_test_params(),
        keystore.clone(),
    )
    .expect("create argon2id vault");
    let data = sample_data(700);
    vault
        .add_reader(Cursor::new(data.clone()), "secret.bin", data.len() as u64)
        .expect("add");
    let header_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("vault.json")).expect("header"))
            .expect("json");
    assert_eq!(header_json["kdf"], "argon2id");
    assert_eq!(header_json["password_wrap"]["kdf"], "argon2id");
    assert_eq!(header_json["password_wrap"]["memory_kib"], 8 * 1024);
    assert_eq!(header_json["password_wrap"]["parallelism"], 1);
    assert_eq!(header_json["password_wrap"]["iterations"], 1);

    // Wrong password rejected; correct password opens and reads.
    drop(vault);
    let mut reopened = Vault::open(&root, new_keystore()).expect("open argon vault");
    assert!(matches!(
        reopened.unlock_with_password("wrong password value"),
        Err(VaultError::InvalidCredentials)
    ));
    reopened
        .unlock_with_password(PW)
        .expect("unlock argon vault");
    let out = tmp.path().join("argon-out.bin");
    reopened
        .extract_file("secret.bin", &out)
        .expect("extract argon");
    assert_eq!(fs::read(&out).expect("read out"), data);

    // Recovery password and recovery file use the Argon2id parameters too.
    reopened
        .set_recovery_password(PW, RPW)
        .expect("set recovery argon");
    reopened.lock();
    reopened
        .unlock_with_recovery_password(RPW)
        .expect("recovery argon unlock");
    let recovery_json = reopened
        .export_recovery_file(FILE_PW)
        .expect("export recovery argon");
    drop(reopened);
    let mut from_file = Vault::open(&root, new_keystore()).expect("open for recovery file");
    from_file
        .unlock_with_recovery_file(FILE_PW, &recovery_json)
        .expect("recovery file argon unlock");
    assert_eq!(from_file.list().expect("list").len(), 1);

    // Invalid Argon2id parameters are rejected before creating anything.
    let bad_root = tmp.path().join("bad-argon");
    let bad = Vault::create_with_kdf(
        &bad_root,
        PW,
        test_config(),
        KdfParams::Argon2id {
            memory_kib: 1024,
            iterations: 1,
            parallelism: 1,
        },
        new_keystore(),
    );
    assert!(matches!(bad, Err(VaultError::InvalidConfig(_))));
    assert!(!bad_root.exists());

    // Legacy PBKDF2 vaults migrate explicitly to Argon2id without re-encrypting blobs.
    let legacy_root = tmp.path().join("legacy-vault");
    let (mut legacy, _ks) = create_vault(&legacy_root);
    legacy
        .add_reader(Cursor::new(data.clone()), "secret.bin", data.len() as u64)
        .expect("add legacy");
    let legacy_header: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(legacy_root.join("vault.json")).expect("header"))
            .expect("json");
    assert_eq!(legacy_header["kdf"], KDF_ALGORITHM);
    // Simulate a vault written before KDF versioning: password_wrap has no `kdf` field.
    let mut legacy_json = legacy_header.clone();
    legacy_json["password_wrap"]
        .as_object_mut()
        .expect("obj")
        .remove("kdf");
    fs::write(
        legacy_root.join("vault.json"),
        serde_json::to_vec(&legacy_json).expect("json"),
    )
    .expect("write legacy header");
    drop(legacy);
    let mut legacy = Vault::open(&legacy_root, new_keystore()).expect("open legacy");
    legacy.unlock_with_password(PW).expect("unlock legacy");
    let blob_before = fs::read(blob_files(&legacy_root)[0].clone()).expect("blob before");
    legacy
        .migrate_kdf(PW, argon2_test_params())
        .expect("migrate kdf");
    let migrated_header: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(legacy_root.join("vault.json")).expect("header"))
            .expect("json");
    assert_eq!(migrated_header["kdf"], "argon2id");
    assert_eq!(migrated_header["password_wrap"]["kdf"], "argon2id");
    assert_eq!(
        fs::read(blob_files(&legacy_root)[0].clone()).expect("blob after"),
        blob_before,
        "migration must not re-encrypt blobs"
    );
    legacy.lock();
    legacy
        .unlock_with_password(PW)
        .expect("unlock migrated vault");
    // change_password preserves the Argon2id parameters.
    legacy
        .change_password(PW, "new argon vault password")
        .expect("change password");
    legacy.lock();
    assert!(matches!(
        legacy.unlock_with_password(PW),
        Err(VaultError::InvalidCredentials)
    ));
    legacy
        .unlock_with_password("new argon vault password")
        .expect("unlock new pw");
    let after_change: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(legacy_root.join("vault.json")).expect("header"))
            .expect("json");
    assert_eq!(after_change["kdf"], "argon2id");
    assert_eq!(after_change["password_wrap"]["kdf"], "argon2id");
    let migrated_out = tmp.path().join("migrated-out.bin");
    legacy
        .extract_file("secret.bin", &migrated_out)
        .expect("extract migrated");
    assert_eq!(fs::read(&migrated_out).expect("read"), data);

    // Tampering the top-level kdf of an Argon2id vault to PBKDF2 is rejected.
    let mut tampered = after_change.clone();
    tampered["kdf"] = serde_json::Value::String(KDF_ALGORITHM.to_string());
    fs::write(
        legacy_root.join("vault.json"),
        serde_json::to_vec(&tampered).expect("json"),
    )
    .expect("write tampered");
    drop(legacy);
    assert!(matches!(
        open_expect_err(&legacy_root, new_keystore()),
        VaultError::CorruptHeader(_)
    ));
}

#[test]
fn concurrent_vault_access_is_serialized_and_consistent() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("concurrent-vault");
    let (vault, _ks) = create_vault(&root);
    let vault = Arc::new(std::sync::Mutex::new(vault));
    let mut handles = Vec::new();
    for index in 0..4usize {
        let vault = Arc::clone(&vault);
        handles.push(std::thread::spawn(move || {
            let data = sample_data(1024 + index * 17);
            let name = format!("thread-{index}.bin");
            let mut guard = vault.lock().expect("vault mutex");
            guard
                .add_reader(Cursor::new(data.clone()), &name, data.len() as u64)
                .expect("concurrent add");
            guard.verify_file(&name).expect("verify concurrent");
            (name, sha256_hex(&data))
        }));
    }
    let mut expected = Vec::new();
    for handle in handles {
        expected.push(handle.join().expect("join"));
    }
    let mut guard = vault.lock().expect("vault mutex");
    assert_eq!(guard.list().expect("list").len(), 4);
    for (name, sha) in expected {
        let list = guard.list().expect("list");
        let info = list
            .iter()
            .find(|info| info.name == name)
            .expect("entry present");
        assert_eq!(info.sha256, sha);
    }
    assert!(guard.verify_all().expect("verify all").is_ok());
}
