//! Integration tests for backup/sync planning, apply and restore on synthetic temp trees.

use rfa_vault::crypto::sha256_hex;
use rfa_vault::{
    BACKUP_STATE_DIR, BackupEngine, BackupError, BackupKind, BackupProfile, ConflictKind,
    ConflictPolicy, ConflictResolution, NoopRestoreControl, PlanAction, RestoreControl,
    RestoreOptions, SecretKey32, Side, SyncMode, SyncPlan, Transform, TrashReason, TrashSink,
    load_manifest, load_manifest_authenticated, manifest_mac_path, manifest_path,
};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn sample(len: usize) -> Vec<u8> {
    (0..len)
        .map(|index| ((index * 29 + 3) % 253) as u8)
        .collect()
}

fn write_file(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent");
    }
    fs::write(path, bytes).expect("write test file");
}

fn read_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    if !root.exists() {
        return out;
    }
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, rel_dir)) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("read_dir") {
            let entry = entry.expect("entry");
            let name = entry.file_name().to_string_lossy().to_string();
            if rel_dir.is_empty() && name == BACKUP_STATE_DIR {
                continue;
            }
            let rel = if rel_dir.is_empty() {
                name
            } else {
                format!("{rel_dir}/{name}")
            };
            let path = entry.path();
            if path.is_dir() {
                stack.push((path, rel));
            } else {
                out.insert(rel, fs::read(&path).expect("read file"));
            }
        }
    }
    out
}

fn profile(id: &str, src: &Path, dst: &Path, mode: SyncMode) -> BackupProfile {
    BackupProfile {
        id: id.to_string(),
        name: format!("{id} test profile"),
        source_root: src.to_path_buf(),
        destination_root: dst.to_path_buf(),
        include: Vec::new(),
        exclude: Vec::new(),
        mode,
        kind: BackupKind::Incremental,
    }
}

fn temp_files_in(dir: &Path) -> Vec<String> {
    if !dir.exists() {
        return Vec::new();
    }
    fs::read_dir(dir)
        .expect("read dir")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| name.ends_with(".tmp"))
        .collect()
}

fn copy_actions(plan: &SyncPlan) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = plan
        .actions
        .iter()
        .filter_map(|action| match action {
            PlanAction::Copy {
                path, overwrite, ..
            } => Some((path.clone(), *overwrite)),
            _ => None,
        })
        .collect();
    out.sort();
    out
}

struct TestTrash {
    dir: PathBuf,
    moved: Mutex<Vec<(PathBuf, PathBuf)>>,
}

impl TestTrash {
    fn new(dir: PathBuf) -> Self {
        fs::create_dir_all(&dir).expect("trash dir");
        Self {
            dir,
            moved: Mutex::new(Vec::new()),
        }
    }

    fn moved(&self) -> Vec<(PathBuf, PathBuf)> {
        self.moved.lock().expect("trash lock").clone()
    }
}

impl TrashSink for TestTrash {
    fn move_to_trash(&self, path: &Path) -> Result<(), String> {
        let mut moved = self
            .moved
            .lock()
            .map_err(|_| "trash log poisoned".to_string())?;
        let base = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("item");
        let destination = self.dir.join(format!("{}-{base}", moved.len()));
        fs::rename(path, &destination).map_err(|err| format!("rename to trash failed: {err}"))?;
        moved.push((path.to_path_buf(), destination));
        Ok(())
    }
}

/// Synthetic streaming transform for tests: 5-byte header `XFER1` then XOR 0x5A.
struct XorTransform;

impl Transform for XorTransform {
    fn id(&self) -> &str {
        "test-xor-v1"
    }

    fn encode(&self, input: &mut dyn Read, output: &mut dyn Write) -> Result<(), BackupError> {
        output.write_all(b"XFER1").map_err(BackupError::Io)?;
        let mut buf = [0u8; 4096];
        loop {
            let n = input.read(&mut buf).map_err(BackupError::Io)?;
            if n == 0 {
                break;
            }
            for byte in &mut buf[..n] {
                *byte ^= 0x5A;
            }
            output.write_all(&buf[..n]).map_err(BackupError::Io)?;
        }
        Ok(())
    }

    fn decode(&self, input: &mut dyn Read, output: &mut dyn Write) -> Result<(), BackupError> {
        let mut magic = [0u8; 5];
        input
            .read_exact(&mut magic)
            .map_err(|_| BackupError::Transform("truncated transform header".into()))?;
        if &magic != b"XFER1" {
            return Err(BackupError::Transform("bad transform header".into()));
        }
        let mut buf = [0u8; 4096];
        loop {
            let n = input.read(&mut buf).map_err(BackupError::Io)?;
            if n == 0 {
                break;
            }
            for byte in &mut buf[..n] {
                *byte ^= 0x5A;
            }
            output.write_all(&buf[..n]).map_err(BackupError::Io)?;
        }
        Ok(())
    }
}

/// Transform with a different id; its codec methods are never reached in the tests.
struct OtherIdTransform;

impl Transform for OtherIdTransform {
    fn id(&self) -> &str {
        "other-transform-v1"
    }

    fn encode(&self, _input: &mut dyn Read, _output: &mut dyn Write) -> Result<(), BackupError> {
        Err(BackupError::Transform("not used".into()))
    }

    fn decode(&self, _input: &mut dyn Read, _output: &mut dyn Write) -> Result<(), BackupError> {
        Err(BackupError::Transform("not used".into()))
    }
}

fn transform_bytes(transform: &dyn Transform, plain: &[u8]) -> Vec<u8> {
    let mut input: &[u8] = plain;
    let mut out = Vec::new();
    transform
        .encode(&mut input, &mut out)
        .expect("transform encode");
    out
}

#[test]
fn one_way_backup_incremental_manifest_and_verified_restore() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let src = tmp.path().join("source");
    let dst = tmp.path().join("backup");
    let restore_dir = tmp.path().join("restore");
    fs::create_dir_all(&src).expect("src");
    let big = sample(300_000);
    write_file(&src, "a.txt", b"alpha v1");
    write_file(&src, "dir/b.bin", &big);
    write_file(&src, "empty.dat", b"");
    write_file(&src, "skip.tmp", b"temporary");
    write_file(&src, "excluded/secret.txt", b"excluded dir");

    let mut p = profile("docs", &src, &dst, SyncMode::OneWay);
    p.exclude = vec!["*.tmp".into(), "excluded".into()];

    // Overlapping roots are rejected.
    let mut bad_profile = p.clone();
    bad_profile.destination_root = src.join("inside");
    let engine = BackupEngine::new();
    assert!(matches!(
        engine.plan(&bad_profile),
        Err(BackupError::InvalidProfile(_))
    ));
    let mut missing_profile = p.clone();
    missing_profile.source_root = tmp.path().join("does-not-exist");
    assert!(matches!(
        engine.plan(&missing_profile),
        Err(BackupError::SourceMissing(_))
    ));

    // Planning is a dry run: destination must not be created or modified.
    let plan = engine.plan(&p).expect("plan");
    assert!(!dst.exists(), "planning must not touch the destination");
    let summary = plan.summary();
    assert_eq!(summary.copy, 3);
    assert_eq!(summary.overwrite, 0);
    assert_eq!(summary.trash, 0);
    assert_eq!(summary.conflicts, 0);
    assert_eq!(summary.bytes_to_copy, 8 + 300_000);
    assert!(!plan.has_unresolved_conflicts());
    assert_eq!(
        copy_actions(&plan),
        vec![
            ("a.txt".to_string(), false),
            ("dir/b.bin".to_string(), false),
            ("empty.dat".to_string(), false)
        ]
    );
    assert_eq!(plan.manifest.entries.len(), 3);
    assert_eq!(
        plan.manifest.entries["a.txt"].sha256,
        sha256_hex(b"alpha v1")
    );
    assert_eq!(plan.manifest.entries["dir/b.bin"].sha256, sha256_hex(&big));
    assert_eq!(plan.manifest.entries["empty.dat"].sha256, sha256_hex(b""));
    assert!(!plan.manifest.entries.contains_key("skip.tmp"));
    assert!(!plan.manifest.entries.contains_key("excluded/secret.txt"));

    // Apply copies only included files.
    let report = engine.apply(&p, &plan).expect("apply");
    assert_eq!(report.copied.len(), 3);
    assert!(report.trashed.is_empty());
    assert!(report.manifest_path.exists());
    let tree = read_tree(&dst);
    assert_eq!(tree.len(), 3);
    assert_eq!(tree["a.txt"], b"alpha v1");
    assert_eq!(tree["dir/b.bin"], big);
    assert_eq!(tree["empty.dat"], b"");
    assert!(!dst.join("skip.tmp").exists());
    assert!(!dst.join("excluded").exists());
    let stored = load_manifest(&dst)
        .expect("load manifest")
        .expect("manifest");
    assert_eq!(stored.entries.len(), 3);
    assert!(stored.entries["a.txt"].source_mtime_ns > 0);
    assert!(stored.entries["a.txt"].dest_mtime_ns > 0);

    // Incremental run: modify one file, add one, delete one from the source.
    write_file(&src, "a.txt", b"alpha v2 with more bytes");
    write_file(&src, "new.txt", b"new file");
    fs::remove_file(src.join("dir/b.bin")).expect("remove b.bin");
    let plan2 = engine.plan(&p).expect("plan2");
    let summary2 = plan2.summary();
    assert_eq!(summary2.copy, 2);
    assert_eq!(summary2.overwrite, 1);
    assert_eq!(summary2.unchanged, 1, "empty.dat is unchanged");
    assert_eq!(
        summary2.forget, 1,
        "deleted source file drops from manifest"
    );
    assert_eq!(
        copy_actions(&plan2),
        vec![("a.txt".to_string(), true), ("new.txt".to_string(), false)]
    );
    assert!(
        plan2
            .actions
            .iter()
            .any(|action| matches!(action, PlanAction::Unchanged { path } if path == "empty.dat"))
    );
    assert!(
        plan2
            .actions
            .iter()
            .any(|action| matches!(action, PlanAction::Forget { path } if path == "dir/b.bin"))
    );
    let report2 = engine.apply(&p, &plan2).expect("apply2");
    assert_eq!(report2.copied.len(), 2);
    assert_eq!(report2.forgotten, 1);
    assert_eq!(report2.unchanged, 1);
    let tree2 = read_tree(&dst);
    assert_eq!(tree2["a.txt"], b"alpha v2 with more bytes");
    assert_eq!(tree2["new.txt"], b"new file");
    assert_eq!(
        tree2["dir/b.bin"], big,
        "one-way backup must keep the old destination copy when the source file is deleted"
    );
    let stored2 = load_manifest(&dst).expect("load2").expect("manifest2");
    assert!(!stored2.entries.contains_key("dir/b.bin"));
    assert_eq!(stored2.entries.len(), 3);

    // Third run: nothing to copy; the old destination-only file is left alone and skipped.
    let plan3 = engine.plan(&p).expect("plan3");
    assert_eq!(plan3.summary().copy, 0);
    assert_eq!(plan3.summary().trash, 0);
    assert_eq!(plan3.summary().unchanged, 3);
    assert_eq!(plan3.summary().skip, 1);
    let report3 = engine.apply(&p, &plan3).expect("apply3");
    assert!(report3.copied.is_empty());
    assert!(report3.trashed.is_empty());
    assert_eq!(report3.skipped, 1);

    // Restore everything into a fresh directory: byte-for-byte match with the live files.
    let restored = engine
        .restore(&p, &restore_dir, &RestoreOptions::default())
        .expect("restore");
    let restored_tree = read_tree(&restore_dir);
    assert_eq!(restored.restored.len(), 3);
    assert_eq!(restored_tree.len(), 3);
    assert_eq!(restored_tree["a.txt"], b"alpha v2 with more bytes");
    assert_eq!(restored_tree["empty.dat"], b"");
    assert_eq!(restored_tree["new.txt"], b"new file");
    let expected_bytes: u64 = restored_tree.values().map(|bytes| bytes.len() as u64).sum();
    assert_eq!(restored.total_bytes, expected_bytes);

    // Restore never overwrites existing files unless explicitly requested.
    let again = engine.restore(&p, &restore_dir, &RestoreOptions::default());
    assert!(matches!(again, Err(BackupError::DestinationExists(_))));
    assert_eq!(read_tree(&restore_dir), restored_tree);

    write_file(&restore_dir, "a.txt", b"local stale content");
    let overwritten = engine
        .restore(&p, &restore_dir, &RestoreOptions { overwrite: true })
        .expect("restore with overwrite");
    assert_eq!(overwritten.restored.len(), 3);
    assert_eq!(
        read_tree(&restore_dir)["a.txt"],
        b"alpha v2 with more bytes"
    );
    assert_eq!(read_tree(&restore_dir), restored_tree);

    // Selected-path restore into a fresh directory.
    let partial_dir = tmp.path().join("partial");
    let partial = engine
        .restore_paths(
            &p,
            &["new.txt".to_string()],
            &partial_dir,
            &RestoreOptions::default(),
        )
        .expect("partial restore");
    assert_eq!(partial.restored.len(), 1);
    assert_eq!(partial.restored[0].path, "new.txt");
    assert_eq!(partial.restored[0].sha256, sha256_hex(b"new file"));
    assert_eq!(read_tree(&partial_dir).len(), 1);
    assert_eq!(read_tree(&partial_dir)["new.txt"], b"new file");
    assert!(matches!(
        engine.restore_paths(
            &p,
            &["nope.txt".to_string()],
            &partial_dir,
            &RestoreOptions::default()
        ),
        Err(BackupError::ManifestEntryMissing(_))
    ));

    // Tampered backup payload: same-length byte flip is caught by the manifest hash and no
    // destination file or temp file is left behind.
    let backup_a = dst.join("a.txt");
    let original_a = fs::read(&backup_a).expect("read backup a");
    let mut tampered_a = original_a.clone();
    tampered_a[0] ^= 0x01;
    fs::write(&backup_a, &tampered_a).expect("write tampered backup");
    let fresh_dir = tmp.path().join("fresh-restore");
    let tamper_result = engine.restore(&p, &fresh_dir, &RestoreOptions::default());
    assert!(
        matches!(&tamper_result, Err(BackupError::ChecksumMismatch { .. })),
        "unexpected tamper restore result: {tamper_result:?}"
    );
    assert!(
        !fresh_dir.join("a.txt").exists(),
        "failed restore must not create a.txt"
    );
    let leftover = if fresh_dir.exists() {
        fs::read_dir(&fresh_dir).expect("read fresh dir").count()
    } else {
        0
    };
    assert_eq!(
        leftover, 0,
        "failed restore must leave no temp or partial files"
    );
    fs::write(&backup_a, &original_a).expect("restore backup a");
    engine
        .restore(&p, &fresh_dir, &RestoreOptions::default())
        .expect("restore after fixing backup");
    assert_eq!(read_tree(&fresh_dir)["a.txt"], b"alpha v2 with more bytes");
}

#[test]
fn profile_include_exclude_patterns_are_applied() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let src = tmp.path().join("source");
    let dst = tmp.path().join("backup");
    fs::create_dir_all(&src).expect("src");
    write_file(&src, "photo.jpg", b"root photo");
    write_file(&src, "notes.txt", b"not included");
    write_file(&src, "docs/a.pdf", b"pdf a");
    write_file(&src, "docs/sub/b.pdf", b"pdf b");
    write_file(&src, "docs/skip.tmp", b"tmp");
    write_file(&src, "cache/x.bin", b"cache");
    write_file(&src, "nested/photo.jpg", b"nested photo");
    write_file(&src, "cache/photo.jpg", b"excluded by dir");

    let mut p = profile("photos", &src, &dst, SyncMode::OneWay);
    p.include = vec!["*.jpg".into(), "docs/**/*.pdf".into()];
    p.exclude = vec!["*.tmp".into(), "cache".into()];
    let engine = BackupEngine::new();
    let plan = engine.plan(&p).expect("plan");
    assert_eq!(
        copy_actions(&plan),
        vec![
            ("docs/a.pdf".to_string(), false),
            ("docs/sub/b.pdf".to_string(), false),
            ("nested/photo.jpg".to_string(), false),
            ("photo.jpg".to_string(), false),
        ]
    );
    engine.apply(&p, &plan).expect("apply");
    let keys: Vec<String> = read_tree(&dst).keys().cloned().collect();
    assert_eq!(
        keys,
        vec![
            "docs/a.pdf".to_string(),
            "docs/sub/b.pdf".to_string(),
            "nested/photo.jpg".to_string(),
            "photo.jpg".to_string(),
        ]
    );
    assert_eq!(read_tree(&dst)["photo.jpg"], b"root photo");
    assert_eq!(read_tree(&dst)["nested/photo.jpg"], b"nested photo");

    // Changing the include list so files become excluded preserves their manifest entries
    // and does not delete destination files.
    let mut p_excluded = p.clone();
    p_excluded.include = vec!["*.jpg".into()];
    let plan2 = engine
        .plan(&p_excluded)
        .expect("plan with changed includes");
    assert!(plan2.summary().copy == 0);
    engine
        .apply(&p_excluded, &plan2)
        .expect("apply changed includes");
    assert!(
        dst.join("docs/a.pdf").exists(),
        "excluded files are not deleted"
    );
    let stored = load_manifest(&dst).expect("load").expect("manifest");
    assert!(
        stored.entries.contains_key("docs/a.pdf"),
        "excluded manifest entries are preserved"
    );
    assert!(stored.entries.contains_key("docs/sub/b.pdf"));
}

#[test]
fn mirror_deletions_are_routed_to_trash_and_never_direct_delete() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let src = tmp.path().join("source");
    let dst = tmp.path().join("mirror");
    let trash_dir = tmp.path().join("trash");
    fs::create_dir_all(&src).expect("src");
    write_file(&src, "keep.txt", b"new keep");
    write_file(&src, "sub/also.txt", b"also");
    write_file(&dst, "keep.txt", b"old keep");
    write_file(&dst, "extra/stale.txt", b"stale data");
    write_file(&dst, "sub/also.txt", b"also");

    let p = profile("mirror", &src, &dst, SyncMode::Mirror);
    let no_trash = BackupEngine::new();
    let plan = no_trash.plan(&p).expect("plan");
    let summary = plan.summary();
    assert_eq!(summary.copy, 1);
    assert_eq!(summary.overwrite, 1);
    assert_eq!(summary.trash, 1);
    assert_eq!(summary.unchanged, 1);
    assert!(plan.actions.iter().any(|action| matches!(
        action,
        PlanAction::Copy { path, overwrite: true, .. } if path.as_str() == "keep.txt"
    )));
    assert!(plan.actions.iter().any(|action| matches!(
        action,
        PlanAction::Trash {
            path,
            side: Side::Destination,
            reason: TrashReason::ExtraInDestination,
            ..
        } if path.as_str() == "extra/stale.txt"
    )));

    // Without a trash sink, applying fails before changing or deleting anything.
    let refused = no_trash.apply(&p, &plan);
    assert!(matches!(refused, Err(BackupError::NoTrashSink)));
    assert_eq!(
        fs::read(dst.join("extra/stale.txt")).expect("read stale"),
        b"stale data"
    );
    assert_eq!(
        fs::read(dst.join("keep.txt")).expect("read keep"),
        b"old keep"
    );
    assert!(
        !manifest_path(&dst).exists(),
        "refused apply must not write a manifest"
    );

    // With a trash sink, the plan applies and deletions land in trash.
    let trash = Arc::new(TestTrash::new(trash_dir.clone()));
    let engine = BackupEngine::new().with_trash(trash.clone());
    let report = engine.apply(&p, &plan).expect("apply mirror");
    assert_eq!(report.copied.len(), 1);
    assert_eq!(report.trashed, vec!["extra/stale.txt".to_string()]);
    assert_eq!(read_tree(&dst), read_tree(&src));
    assert!(!dst.join("extra/stale.txt").exists());
    let moved = trash.moved();
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].0, dst.join("extra/stale.txt"));
    assert_eq!(fs::read(&moved[0].1).expect("read trashed"), b"stale data");
    assert!(
        !moved[0].0.exists(),
        "original path must be moved, not copied"
    );

    // Deleting a source file in mirror mode trashes the destination copy.
    fs::remove_file(src.join("sub/also.txt")).expect("remove source file");
    let plan2 = engine.plan(&p).expect("plan2");
    assert!(plan2.actions.iter().any(|action| matches!(
        action,
        PlanAction::Trash {
            path,
            side: Side::Destination,
            reason: TrashReason::RemovedFromSource,
            ..
        } if path.as_str() == "sub/also.txt"
    )));
    let report2 = engine.apply(&p, &plan2).expect("apply2");
    assert_eq!(report2.trashed, vec!["sub/also.txt".to_string()]);
    assert_eq!(read_tree(&dst), read_tree(&src));
    let moved2 = trash.moved();
    assert_eq!(moved2.len(), 2);
    assert_eq!(moved2[1].0, dst.join("sub/also.txt"));
    assert_eq!(fs::read(&moved2[1].1).expect("read trashed"), b"also");
    assert!(!dst.join("sub/also.txt").exists());
    assert!(manifest_path(&dst).exists());
}

#[test]
fn two_way_sync_detects_conflicts_and_propagates_changes() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let src = tmp.path().join("source");
    let dst = tmp.path().join("destination");
    let trash_dir = tmp.path().join("trash");
    fs::create_dir_all(&src).expect("src");
    write_file(&src, "shared.txt", b"base shared");
    write_file(&src, "src-only.txt", b"from src");
    write_file(&dst, "dst-only.txt", b"from dst");

    let p = profile("twoway", &src, &dst, SyncMode::TwoWay);
    let trash = Arc::new(TestTrash::new(trash_dir.clone()));
    let engine = BackupEngine::new().with_trash(trash.clone());

    // Initial sync: files only on one side are copied to the other side.
    let plan = engine.plan(&p).expect("initial plan");
    let summary = plan.summary();
    assert_eq!(summary.copy, 3);
    assert_eq!(summary.overwrite, 0);
    assert_eq!(summary.conflicts, 0);
    assert_eq!(summary.trash, 0);
    assert_eq!(copy_actions(&plan).len(), 3);
    let report = engine.apply(&p, &plan).expect("initial apply");
    assert_eq!(report.copied.len(), 3);
    assert_eq!(read_tree(&src), read_tree(&dst));
    assert_eq!(read_tree(&src).len(), 3);

    // Second run has nothing to do.
    let plan_noop = engine.plan(&p).expect("noop plan");
    assert_eq!(plan_noop.summary().copy, 0);
    assert_eq!(plan_noop.summary().trash, 0);
    assert_eq!(plan_noop.summary().unchanged, 3);
    engine.apply(&p, &plan_noop).expect("noop apply");

    // Deletion propagation: files added on each side, synced, then deleted on the opposite
    // side are moved to trash on the remaining side.
    write_file(&src, "delete-on-src.txt", b"delete from source side");
    write_file(&dst, "delete-on-dst.txt", b"delete from dest side");
    let plan_add = engine.plan(&p).expect("add plan");
    assert_eq!(plan_add.summary().copy, 2);
    engine.apply(&p, &plan_add).expect("add apply");
    assert_eq!(read_tree(&src), read_tree(&dst));
    fs::remove_file(src.join("delete-on-src.txt")).expect("remove source copy");
    fs::remove_file(dst.join("delete-on-dst.txt")).expect("remove destination copy");
    let plan_del = engine.plan(&p).expect("del plan");
    assert_eq!(plan_del.summary().trash, 2);
    assert_eq!(plan_del.summary().copy, 0);
    // "delete-on-src.txt" was deleted on the source, so the unchanged destination copy is
    // trashed; "delete-on-dst.txt" was deleted on the destination, so the unchanged source
    // copy is trashed.
    assert!(plan_del.actions.iter().any(|action| matches!(
        action,
        PlanAction::Trash {
            path,
            side: Side::Destination,
            reason: TrashReason::RemovedFromSource,
            ..
        } if path.as_str() == "delete-on-src.txt"
    )));
    assert!(plan_del.actions.iter().any(|action| matches!(
        action,
        PlanAction::Trash {
            path,
            side: Side::Source,
            reason: TrashReason::RemovedFromDestination,
            ..
        } if path.as_str() == "delete-on-dst.txt"
    )));
    let report_del = engine.apply(&p, &plan_del).expect("del apply");
    assert_eq!(report_del.trashed.len(), 2);
    assert!(!src.join("delete-on-src.txt").exists());
    assert!(!dst.join("delete-on-dst.txt").exists());
    assert_eq!(read_tree(&src), read_tree(&dst));
    let moved = trash.moved();
    assert_eq!(moved.len(), 2);
    assert!(moved.iter().any(|(original, trashed)| {
        *original == dst.join("delete-on-src.txt")
            && fs::read(trashed).expect("read trashed dest copy") == b"delete from source side"
    }));
    assert!(moved.iter().any(|(original, trashed)| {
        *original == src.join("delete-on-dst.txt")
            && fs::read(trashed).expect("read trashed source copy") == b"delete from dest side"
    }));

    // One-sided modifications propagate automatically in both directions.
    write_file(&src, "src-only.txt", b"source edited");
    write_file(&dst, "dst-only.txt", b"dest edited");
    let plan_prop = engine.plan(&p).expect("prop plan");
    assert_eq!(plan_prop.summary().copy, 2);
    assert_eq!(plan_prop.summary().overwrite, 2);
    assert_eq!(plan_prop.summary().conflicts, 0);
    assert!(plan_prop.actions.iter().any(|action| matches!(
        action,
        PlanAction::Copy { path, from: Side::Source, to: Side::Destination, overwrite: true, .. }
            if path.as_str() == "src-only.txt"
    )));
    assert!(plan_prop.actions.iter().any(|action| matches!(
        action,
        PlanAction::Copy { path, from: Side::Destination, to: Side::Source, overwrite: true, .. }
            if path.as_str() == "dst-only.txt"
    )));
    engine.apply(&p, &plan_prop).expect("prop apply");
    let tree = read_tree(&src);
    assert_eq!(tree, read_tree(&dst));
    assert_eq!(tree["src-only.txt"], b"source edited");
    assert_eq!(tree["dst-only.txt"], b"dest edited");

    // Conflict: both sides edit the same file differently.
    write_file(&src, "shared.txt", b"source edit of shared");
    write_file(&dst, "shared.txt", b"dest edit of shared");
    let plan_conflict = engine.plan(&p).expect("conflict plan");
    assert!(plan_conflict.has_unresolved_conflicts());
    assert_eq!(plan_conflict.summary().conflicts, 1);
    assert_eq!(plan_conflict.summary().unresolved_conflicts, 1);
    assert_eq!(plan_conflict.summary().copy, 0);
    assert!(plan_conflict.actions.iter().any(|action| matches!(
        action,
        PlanAction::Conflict {
            path,
            kind: ConflictKind::BothChanged,
            resolution: ConflictResolution::Unresolved,
        } if path.as_str() == "shared.txt"
    )));
    let apply_err = engine
        .apply(&p, &plan_conflict)
        .expect_err("unresolved conflict must block apply");
    assert!(matches!(
        apply_err,
        BackupError::UnresolvedConflict { ref path, kind: ConflictKind::BothChanged }
            if path.as_str() == "shared.txt"
    ));
    assert_eq!(
        fs::read(src.join("shared.txt")).expect("read src shared"),
        b"source edit of shared"
    );
    assert_eq!(
        fs::read(dst.join("shared.txt")).expect("read dst shared"),
        b"dest edit of shared"
    );

    // ConflictPolicy::Skip reports and skips the conflict, keeping the base manifest entry so
    // the conflict is still detected on the next run.
    let skip_engine = BackupEngine::new()
        .with_trash(trash.clone())
        .with_conflict_policy(ConflictPolicy::Skip);
    let before_manifest = load_manifest(&dst).expect("load before").expect("manifest");
    let plan_skip = skip_engine.plan(&p).expect("skip plan");
    assert!(plan_skip.actions.iter().any(|action| matches!(
        action,
        PlanAction::Conflict {
            path,
            kind: ConflictKind::BothChanged,
            resolution: ConflictResolution::Skip,
        } if path.as_str() == "shared.txt"
    )));
    assert!(!plan_skip.has_unresolved_conflicts());
    let report_skip = skip_engine.apply(&p, &plan_skip).expect("skip apply");
    assert_eq!(
        report_skip.conflicts_skipped,
        vec!["shared.txt".to_string()]
    );
    assert!(report_skip.copied.is_empty());
    assert_eq!(
        fs::read(src.join("shared.txt")).expect("read src shared"),
        b"source edit of shared"
    );
    assert_eq!(
        fs::read(dst.join("shared.txt")).expect("read dst shared"),
        b"dest edit of shared"
    );
    let after_manifest = load_manifest(&dst).expect("load after").expect("manifest");
    assert_eq!(
        after_manifest.entries["shared.txt"].sha256, before_manifest.entries["shared.txt"].sha256,
        "skipped conflict must keep the base entry"
    );
    let replan = skip_engine.plan(&p).expect("replan");
    assert_eq!(replan.summary().conflicts, 1);

    // ConflictPolicy::PreferSource resolves by copying source -> destination.
    let prefer_src = BackupEngine::new()
        .with_trash(trash.clone())
        .with_conflict_policy(ConflictPolicy::PreferSource);
    let plan_prefer = prefer_src.plan(&p).expect("prefer plan");
    assert!(!plan_prefer.has_unresolved_conflicts());
    assert!(plan_prefer.actions.iter().any(|action| matches!(
        action,
        PlanAction::Copy { path, from: Side::Source, to: Side::Destination, overwrite: true, .. }
            if path.as_str() == "shared.txt"
    )));
    prefer_src.apply(&p, &plan_prefer).expect("prefer apply");
    assert_eq!(read_tree(&src), read_tree(&dst));
    assert_eq!(
        fs::read(src.join("shared.txt")).expect("read src shared"),
        b"source edit of shared"
    );
    assert_eq!(
        fs::read(dst.join("shared.txt")).expect("read dst shared"),
        b"source edit of shared"
    );

    // Deletion conflict: modify on source, delete on destination, in two-way mode.
    write_file(&src, "gone.txt", b"gone base");
    let plan_sync_gone = prefer_src.plan(&p).expect("sync gone plan");
    assert_eq!(plan_sync_gone.summary().copy, 1);
    prefer_src
        .apply(&p, &plan_sync_gone)
        .expect("sync gone apply");
    assert!(dst.join("gone.txt").exists());
    write_file(&src, "gone.txt", b"source edited before dest deleted");
    fs::remove_file(dst.join("gone.txt")).expect("delete dest gone");
    let plan_del_conflict = engine.plan(&p).expect("deletion conflict plan");
    assert!(plan_del_conflict.has_unresolved_conflicts());
    assert!(plan_del_conflict.actions.iter().any(|action| matches!(
        action,
        PlanAction::Conflict {
            path,
            kind: ConflictKind::DestinationDeleted,
            resolution: ConflictResolution::Unresolved,
        } if path.as_str() == "gone.txt"
    )));
    assert!(matches!(
        engine.apply(&p, &plan_del_conflict),
        Err(BackupError::UnresolvedConflict { .. })
    ));
    assert_eq!(
        fs::read(src.join("gone.txt")).expect("read src gone"),
        b"source edited before dest deleted"
    );
    assert!(!dst.join("gone.txt").exists());
    // PreferSource keeps the modified source and recreates the destination copy.
    let plan_restore_gone = prefer_src.plan(&p).expect("prefer deletion plan");
    assert!(plan_restore_gone.actions.iter().any(|action| matches!(
        action,
        PlanAction::Copy {
            path,
            from: Side::Source,
            to: Side::Destination,
            overwrite: false,
            ..
        } if path.as_str() == "gone.txt"
    )));
    prefer_src
        .apply(&p, &plan_restore_gone)
        .expect("apply restore gone");
    assert_eq!(read_tree(&src), read_tree(&dst));
    assert_eq!(
        fs::read(dst.join("gone.txt")).expect("read dst gone"),
        b"source edited before dest deleted"
    );
}

#[test]
fn transform_hook_encodes_destination_payloads_and_verifies_restore() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let src = tmp.path().join("source");
    let dst = tmp.path().join("backup");
    let restore_dir = tmp.path().join("restore");
    fs::create_dir_all(&src).expect("src");
    let big = sample(70_000);
    write_file(&src, "a.txt", b"alpha plaintext content");
    write_file(&src, "sub/b.bin", &big);

    let p = profile("enc", &src, &dst, SyncMode::OneWay);
    let transform = Arc::new(XorTransform);
    let engine = BackupEngine::new().with_transform(transform.clone());
    let plan = engine.plan(&p).expect("plan");
    let report = engine.apply(&p, &plan).expect("apply");
    assert_eq!(report.copied.len(), 2);

    // Destination payloads are encoded and contain no plaintext.
    let stored_a = fs::read(dst.join("a.txt")).expect("read stored a");
    assert_eq!(&stored_a[..5], &b"XFER1"[..]);
    assert!(!stored_a.windows(5).any(|window| window == &b"alpha"[..]));
    let stored_b = fs::read(dst.join("sub/b.bin")).expect("read stored b");
    assert_eq!(stored_b, transform_bytes(transform.as_ref(), &big));
    assert_eq!(stored_b.len(), 5 + big.len());
    let manifest = load_manifest(&dst).expect("load").expect("manifest");
    assert_eq!(manifest.transform.as_deref(), Some("test-xor-v1"));
    assert_eq!(
        manifest.entries["a.txt"].sha256,
        sha256_hex(b"alpha plaintext content")
    );
    assert_eq!(manifest.entries["sub/b.bin"].sha256, sha256_hex(&big));

    // A different engine (plain, or another transform id) is rejected for plan/restore.
    let plain_engine = BackupEngine::new();
    assert!(matches!(
        plain_engine.plan(&p),
        Err(BackupError::TransformMismatch {
            expected: Some(_),
            actual: None
        })
    ));
    let other_transform = BackupEngine::new().with_transform(Arc::new(OtherIdTransform));
    assert!(matches!(
        other_transform.plan(&p),
        Err(BackupError::TransformMismatch {
            expected: Some(_),
            actual: Some(_)
        })
    ));
    let no_transform_restore = tmp.path().join("no-transform-restore");
    assert!(matches!(
        plain_engine.restore(&p, &no_transform_restore, &RestoreOptions::default()),
        Err(BackupError::TransformMismatch { .. })
    ));
    assert!(!no_transform_restore.exists());

    // Second incremental run: destination is decoded for hashing and matches the manifest.
    let plan2 = engine.plan(&p).expect("plan2");
    assert_eq!(plan2.summary().copy, 0);
    assert_eq!(plan2.summary().unchanged, 2);
    engine.apply(&p, &plan2).expect("apply2");

    // Restore decodes payloads and verifies plaintext hashes.
    let restored = engine
        .restore(&p, &restore_dir, &RestoreOptions::default())
        .expect("restore");
    assert_eq!(restored.restored.len(), 2);
    assert_eq!(read_tree(&restore_dir), read_tree(&src));

    // Two-way mode with a transform: modify the encoded destination payload directly. The
    // dest scan decodes it, sees dest changed while source is unchanged, and copies the
    // decoded bytes back into the source root as plaintext.
    let mut p2way = p.clone();
    p2way.mode = SyncMode::TwoWay;
    let mut changed_b: Vec<u8> = big.iter().map(|byte| byte.wrapping_add(1)).collect();
    // Append a byte too, so the encoded destination size changes and the incremental scan
    // re-hashes even on filesystems with coarse mtime granularity.
    changed_b.push(0xEE);
    write_file(
        &dst,
        "sub/b.bin",
        &transform_bytes(transform.as_ref(), &changed_b),
    );
    let plan_tw = engine.plan(&p2way).expect("two-way transform plan");
    assert_eq!(plan_tw.summary().copy, 1);
    assert_eq!(plan_tw.summary().overwrite, 1);
    assert!(plan_tw.actions.iter().any(|action| matches!(
        action,
        PlanAction::Copy { path, from: Side::Destination, to: Side::Source, overwrite: true, .. }
            if path.as_str() == "sub/b.bin"
    )));
    engine
        .apply(&p2way, &plan_tw)
        .expect("two-way transform apply");
    assert_eq!(
        fs::read(src.join("sub/b.bin")).expect("read source b"),
        changed_b
    );
    assert_eq!(
        fs::read(dst.join("sub/b.bin")).expect("read stored b"),
        transform_bytes(transform.as_ref(), &changed_b),
        "destination stays encoded"
    );
    let manifest_tw = load_manifest(&dst).expect("load tw").expect("manifest tw");
    assert_eq!(
        manifest_tw.entries["sub/b.bin"].sha256,
        sha256_hex(&changed_b)
    );

    // Corrupted encoded backup payload: restore fails verification and leaves no output.
    let mut corrupt = fs::read(dst.join("a.txt")).expect("read stored a");
    corrupt[6] ^= 0x01; // flip a payload byte after the 5-byte magic
    fs::write(dst.join("a.txt"), &corrupt).expect("write corrupt a");
    let bad_restore_dir = tmp.path().join("bad-restore");
    let bad_restore = engine.restore(&p2way, &bad_restore_dir, &RestoreOptions::default());
    assert!(
        matches!(&bad_restore, Err(BackupError::ChecksumMismatch { .. })),
        "unexpected corrupt restore result: {bad_restore:?}"
    );
    let leftover = if bad_restore_dir.exists() {
        fs::read_dir(&bad_restore_dir)
            .expect("read bad dir")
            .count()
    } else {
        0
    };
    assert_eq!(
        leftover, 0,
        "corrupt restore must leave no destination or temp files"
    );
    assert!(temp_files_in(tmp.path()).is_empty());
}

fn manifest_key() -> SecretKey32 {
    SecretKey32::from_bytes([0x5Au8; 32])
}

#[test]
fn manifest_hmac_authentication_detects_tampering_and_missing_tag() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let src = tmp.path().join("source");
    let dst = tmp.path().join("backup");
    let restore_dir = tmp.path().join("restore");
    fs::create_dir_all(&src).expect("src");
    write_file(&src, "a.txt", b"alpha");
    write_file(&src, "sub/b.bin", &sample(4096));
    let p = profile("signed", &src, &dst, SyncMode::OneWay);
    let engine = BackupEngine::new().with_manifest_key(manifest_key());

    // First run creates the manifest and its detached HMAC tag.
    let plan = engine.plan(&p).expect("plan");
    engine.apply(&p, &plan).expect("apply");
    let manifest_file = manifest_path(&dst);
    let mac_file = manifest_mac_path(&dst);
    assert!(manifest_file.exists());
    assert!(mac_file.exists());
    let verified = load_manifest_authenticated(&dst, &manifest_key())
        .expect("verified load")
        .expect("manifest present");
    assert_eq!(verified.entries.len(), 2);
    // The legacy unauthenticated loader remains available and reads the same JSON.
    assert_eq!(
        load_manifest(&dst).expect("legacy load"),
        Some(verified.clone())
    );

    // Restoring with the signed engine works.
    engine
        .restore(&p, &restore_dir, &RestoreOptions::default())
        .expect("signed restore");
    assert_eq!(read_tree(&restore_dir)["a.txt"], b"alpha");

    // Tampering with manifest bytes (even still-valid JSON) fails authentication.
    let original_manifest = fs::read(&manifest_file).expect("read manifest");
    let mut tampered_manifest = original_manifest.clone();
    tampered_manifest.push(b'\n');
    fs::write(&manifest_file, &tampered_manifest).expect("write tampered manifest");
    assert!(matches!(
        load_manifest_authenticated(&dst, &manifest_key()),
        Err(BackupError::ManifestAuthentication(_))
    ));
    assert!(matches!(
        engine.plan(&p),
        Err(BackupError::ManifestAuthentication(_))
    ));
    let tampered_restore_dir = tmp.path().join("tampered-restore");
    assert!(matches!(
        engine.restore(&p, &tampered_restore_dir, &RestoreOptions::default()),
        Err(BackupError::ManifestAuthentication(_))
    ));
    assert!(!tampered_restore_dir.exists());
    fs::write(&manifest_file, &original_manifest).expect("restore manifest");

    // Removing the tag is fail-closed (cannot downgrade by deleting the sidecar).
    fs::remove_file(&mac_file).expect("remove mac");
    assert!(matches!(
        load_manifest_authenticated(&dst, &manifest_key()),
        Err(BackupError::ManifestAuthentication(_))
    ));
    assert!(matches!(
        engine.plan(&p),
        Err(BackupError::ManifestAuthentication(_))
    ));
    assert!(matches!(
        engine.restore(&p, &tampered_restore_dir, &RestoreOptions::default()),
        Err(BackupError::ManifestAuthentication(_))
    ));

    // A malformed or wrong tag is also rejected.
    fs::write(&mac_file, b"zzzz\n").expect("write bad mac");
    assert!(matches!(
        load_manifest_authenticated(&dst, &manifest_key()),
        Err(BackupError::ManifestAuthentication(_))
    ));
    fs::write(&mac_file, format!("{}\n", "00".repeat(32))).expect("write wrong mac");
    assert!(matches!(
        load_manifest_authenticated(&dst, &manifest_key()),
        Err(BackupError::ManifestAuthentication(_))
    ));

    // Re-running apply with the signed engine repairs the tag and succeeds again.
    let plan2 = engine.plan(&p);
    assert!(matches!(plan2, Err(BackupError::ManifestAuthentication(_))));
    // A no-key engine still reads the legacy manifest; applying with it removes the stale tag
    // (callers that want authentication must configure a key).
    let legacy_engine = BackupEngine::new();
    let legacy_plan = legacy_engine.plan(&p).expect("legacy plan");
    legacy_engine.apply(&p, &legacy_plan).expect("legacy apply");
    assert!(!mac_file.exists());
    assert!(matches!(
        load_manifest_authenticated(&dst, &manifest_key()),
        Err(BackupError::ManifestAuthentication(_))
    ));
}

struct CancelAtPath {
    cancel_before: &'static str,
    progress: Mutex<Vec<(usize, usize, String)>>,
}

impl RestoreControl for CancelAtPath {
    fn on_progress(&self, entries_done: usize, entries_total: usize, path: &str) -> bool {
        self.progress.lock().expect("progress lock").push((
            entries_done,
            entries_total,
            path.to_string(),
        ));
        path != self.cancel_before
    }
}

struct CancelMidEntry {
    entries_seen: std::sync::atomic::AtomicUsize,
}

impl RestoreControl for CancelMidEntry {
    fn on_progress(&self, _entries_done: usize, _entries_total: usize, _path: &str) -> bool {
        self.entries_seen
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        true
    }

    fn is_cancelled(&self) -> bool {
        self.entries_seen.load(std::sync::atomic::Ordering::SeqCst) >= 2
    }
}

#[test]
fn restore_rolls_back_on_failure_and_cancellation() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let src = tmp.path().join("source");
    let dst = tmp.path().join("backup");
    fs::create_dir_all(&src).expect("src");
    write_file(&src, "a.txt", b"alpha restored");
    write_file(&src, "sub/b.txt", b"bravo restored");
    write_file(&src, "z.txt", b"zulu restored");
    let p = profile("tx", &src, &dst, SyncMode::OneWay);
    let engine = BackupEngine::new();
    let plan = engine.plan(&p).expect("plan");
    engine.apply(&p, &plan).expect("apply");

    // Tamper the last entry (z.txt) so earlier entries commit before the failure.
    let z_backup = dst.join("z.txt");
    let z_original = fs::read(&z_backup).expect("read z backup");
    let mut z_tampered = z_original.clone();
    z_tampered[0] ^= 0x01;
    fs::write(&z_backup, &z_tampered).expect("tamper z backup");

    // Overwriting restore must restore the previous local file and remove new files/dirs.
    let overwrite_dir = tmp.path().join("overwrite-restore");
    write_file(&overwrite_dir, "a.txt", b"stale local content");
    let result = engine.restore(&p, &overwrite_dir, &RestoreOptions { overwrite: true });
    assert!(
        matches!(&result, Err(BackupError::ChecksumMismatch { .. })),
        "unexpected result: {result:?}"
    );
    assert_eq!(
        fs::read(overwrite_dir.join("a.txt")).expect("read a"),
        b"stale local content",
        "overwritten destination must be restored on rollback"
    );
    assert!(!overwrite_dir.join("sub/b.txt").exists());
    assert!(!overwrite_dir.join("sub").exists());
    assert!(!overwrite_dir.join("z.txt").exists());
    assert!(temp_files_in(&overwrite_dir).is_empty());
    assert!(temp_files_in(&overwrite_dir.join("sub")).is_empty());

    // Fresh restore: failure rolls back earlier entries and created directories.
    let fresh_dir = tmp.path().join("fresh-restore");
    let result = engine.restore(&p, &fresh_dir, &RestoreOptions::default());
    assert!(matches!(result, Err(BackupError::ChecksumMismatch { .. })));
    assert!(!fresh_dir.join("a.txt").exists());
    assert!(!fresh_dir.join("sub/b.txt").exists());
    assert!(
        !fresh_dir.exists(),
        "empty rollback directory must be removed"
    );

    // Cancelling before the second entry rolls back the first and reports progress.
    let cancel_dir = tmp.path().join("cancel-restore");
    let control = CancelAtPath {
        cancel_before: "sub/b.txt",
        progress: Mutex::new(Vec::new()),
    };
    let result = engine.restore_with_control(&p, &cancel_dir, &RestoreOptions::default(), &control);
    assert!(matches!(result, Err(BackupError::RestoreCancelled)));
    assert!(
        !cancel_dir.exists(),
        "cancelled restore must leave no destination"
    );
    let progress = control.progress.lock().expect("progress").clone();
    assert_eq!(
        progress,
        vec![(0, 3, "a.txt".to_string()), (1, 3, "sub/b.txt".to_string()),]
    );

    // Cancelling while a file is being decoded also aborts and rolls back.
    let mid_dir = tmp.path().join("mid-cancel-restore");
    let mid_control = CancelMidEntry {
        entries_seen: std::sync::atomic::AtomicUsize::new(0),
    };
    let result =
        engine.restore_with_control(&p, &mid_dir, &RestoreOptions::default(), &mid_control);
    assert!(
        matches!(result, Err(BackupError::RestoreCancelled)),
        "unexpected mid-stream cancel result: {result:?}"
    );
    assert!(!mid_dir.exists());
    assert!(temp_files_in(&tmp.path().join(".")).is_empty());

    // After repairing the backup payload a normal restore succeeds with no leftovers.
    fs::write(&z_backup, &z_original).expect("restore z backup");
    let ok = engine
        .restore(&p, &fresh_dir, &RestoreOptions::default())
        .expect("restore after repair");
    assert_eq!(ok.restored.len(), 3);
    assert_eq!(read_tree(&fresh_dir), read_tree(&src));
    assert!(temp_files_in(&fresh_dir).is_empty());
    let noop = engine.restore_with_control(
        &p,
        &tmp.path().join("noop-restore"),
        &RestoreOptions::default(),
        &NoopRestoreControl,
    );
    assert!(noop.is_ok());
}
