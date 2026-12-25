//! Benchmarks for file operations.
//!
//! These are true benchmarks (10k-file throughput against a naive `std::fs`
//! loop, journal add/commit with fsync, and progress throttling). They are
//! ignored by default so `cargo test --workspace` stays fast on CI; run them
//! explicitly with:
//!
//! `cargo test -p rfa-ops --test bench -- --ignored --nocapture`

use rfa_api::{BackendId, CancelToken, Location};
use rfa_fs::DirectFs;
use rfa_ops::{ConflictPolicy, JobHandle, Journal, Trash};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tempfile::tempdir;

fn loc(backend: BackendId, path: &Path) -> Location {
    Location::new(backend, path)
}

fn setup_bench() -> (tempfile::TempDir, Arc<DirectFs>, Journal, Trash) {
    let dir = tempdir().unwrap();
    let mock = Arc::new(DirectFs::new(BackendId(1)).with_batch_size(4096));
    let journal = Journal::new(dir.path()).unwrap();
    let trash = Trash::with_root(dir.path().join(".trash"), 10000).unwrap();
    (dir, mock, journal, trash)
}

fn create_test_files(dir: &Path, count: usize) -> Vec<PathBuf> {
    let mut paths = Vec::with_capacity(count);
    for i in 0..count {
        let path = dir.join(format!("bench_file_{:05}.txt", i));
        fs::write(&path, [0u8; 1024]).unwrap(); // 1KB files
        paths.push(path);
    }
    paths
}

/// Creates a `src/` directory containing `count` files. Keeping it separate
/// from the benchmark root avoids copying/moving a directory into its own
/// descendant and keeps the journal/trash out of the source tree.
fn make_src_dir(root: &Path, count: usize) -> PathBuf {
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    create_test_files(&src, count);
    src
}

#[test]
#[ignore = "10k-file benchmark; run with --ignored --nocapture"]
fn bench_copy_10000_small_files() {
    let (dir, mock, _journal, _trash) = setup_bench();
    let src = make_src_dir(dir.path(), 10000);

    let source = loc(BackendId(1), &src);
    let dest = loc(BackendId(1), &dir.path().join("copy"));

    let cancel = CancelToken::new();
    let (progress_tx, _rx) = crossbeam_channel::bounded(1000);
    let job = JobHandle::new(cancel, progress_tx);

    let start = Instant::now();
    // Throughput benchmark: journal fsync per entry is measured separately in
    // bench_journal_operations; here we test copy throughput without journal.
    let result = rfa_ops::copy(
        &*mock,
        vec![source],
        dest,
        ConflictPolicy::Replace,
        &job,
        None,
    );
    let elapsed = start.elapsed();

    assert!(result.is_ok());
    let bytes = result.unwrap();
    assert!(bytes > 0);

    println!(
        "COPY 10k files: {:?} ({} bytes, {:.2} MB/s)",
        elapsed,
        bytes,
        bytes as f64 / 1024.0 / 1024.0 / elapsed.as_secs_f64()
    );

    // Should complete in reasonable time
    assert!(elapsed < Duration::from_secs(60));
}

#[test]
#[ignore = "10k-file benchmark; run with --ignored --nocapture"]
fn bench_copy_10000_small_files_naive() {
    let (dir, _mock, _journal, _trash) = setup_bench();
    let naive_src = dir.path().join("naive_src");
    fs::create_dir_all(&naive_src).unwrap();
    let sources = create_test_files(&naive_src, 10_000);
    let naive_dst = dir.path().join("naive");
    fs::create_dir_all(&naive_dst).unwrap();

    // Naive loop: copy 10k small files one at a time with std::fs.
    let start = Instant::now();
    let mut total_bytes = 0u64;
    for source in &sources {
        let name = source.file_name().unwrap();
        total_bytes += fs::copy(source, naive_dst.join(name)).unwrap();
    }
    let elapsed = start.elapsed();

    println!(
        "NAIVE COPY 10k files: {:?} ({} bytes, {:.2} MB/s)",
        elapsed,
        total_bytes,
        total_bytes as f64 / 1024.0 / 1024.0 / elapsed.as_secs_f64()
    );

    assert!(elapsed < Duration::from_secs(120));
}

#[test]
#[ignore = "10k-file benchmark; run with --ignored --nocapture"]
fn bench_move_same_volume_10000() {
    let (dir, mock, _journal, _trash) = setup_bench();
    let src = make_src_dir(dir.path(), 10000);

    let source = loc(BackendId(1), &src);
    let dest = loc(BackendId(1), &dir.path().join("move"));

    let cancel = CancelToken::new();
    let (progress_tx, _rx) = crossbeam_channel::bounded(1000);
    let job = JobHandle::new(cancel, progress_tx);

    let start = Instant::now();
    // Throughput benchmark: journal fsync per entry is measured separately.
    let result = rfa_ops::move_op(
        &*mock,
        vec![source],
        dest,
        ConflictPolicy::Replace,
        &job,
        None,
        None,
    );
    let elapsed = start.elapsed();

    assert!(result.is_ok());
    let bytes = result.unwrap();

    println!(
        "MOVE 10k files (same volume): {:?} ({} bytes, {:.2} MB/s)",
        elapsed,
        bytes,
        bytes as f64 / 1024.0 / 1024.0 / elapsed.as_secs_f64()
    );

    assert!(elapsed < Duration::from_secs(60));
}

#[test]
#[ignore = "10k-file benchmark; run with --ignored --nocapture"]
fn bench_trash_10000() {
    let (dir, mock, _journal, trash) = setup_bench();
    let trash_src = dir.path().join("trash_src");
    fs::create_dir_all(&trash_src).unwrap();
    create_test_files(&trash_src, 10000);

    let cancel = CancelToken::new();
    let (progress_tx, _rx) = crossbeam_channel::bounded(1000);
    let job = JobHandle::new(cancel, progress_tx);

    let sources: Vec<Location> = (0..10000)
        .map(|i| {
            loc(
                BackendId(1),
                &trash_src.join(format!("bench_file_{:05}.txt", i)),
            )
        })
        .collect();

    let start = Instant::now();
    // Throughput benchmark: journal fsync per entry is measured separately.
    let result = rfa_ops::trash_op(&*mock, sources, &job, None, &trash);
    let elapsed = start.elapsed();

    assert!(result.is_ok());
    let bytes = result.unwrap();
    assert_eq!(bytes, 10000 * 1024);
    assert_eq!(trash.list_entries().unwrap().len(), 10000);

    println!(
        "TRASH 10k files: {:?} ({} bytes, {:.2} MB/s)",
        elapsed,
        bytes,
        bytes as f64 / 1024.0 / 1024.0 / elapsed.as_secs_f64()
    );

    assert!(elapsed < Duration::from_secs(60));
}

#[test]
#[ignore = "journal fsync benchmark; run with --ignored --nocapture"]
fn bench_journal_operations() {
    let dir = tempdir().unwrap();
    let journal = Journal::new(dir.path()).unwrap();

    // Benchmark adding 1000 entries
    let start = Instant::now();
    for i in 0..1000 {
        let entry = rfa_ops::JournalEntry::new(
            rfa_ops::OpType::Copy,
            vec![PathBuf::from(format!("/src/file{}.txt", i))],
            Some(PathBuf::from(format!("/dst/file{}.txt", i))),
        );
        journal.add(entry).unwrap();
    }
    let add_elapsed = start.elapsed();

    // Benchmark committing 1000 entries
    let entries = journal.list().unwrap();
    let start = Instant::now();
    for entry in entries {
        journal.commit(&entry.id).unwrap();
    }
    let commit_elapsed = start.elapsed();

    println!("JOURNAL add 1000: {:?}", add_elapsed);
    println!("JOURNAL commit 1000: {:?}", commit_elapsed);

    // More realistic assertions for journal with fsync
    assert!(add_elapsed < Duration::from_secs(60));
    assert!(commit_elapsed < Duration::from_secs(120));
}

#[test]
#[ignore = "10k-file benchmark; run with --ignored --nocapture"]
fn bench_progress_reporting() {
    let (dir, mock, _journal, _trash) = setup_bench();
    let src = make_src_dir(dir.path(), 10000);
    let source = loc(BackendId(1), &src);
    let dest = loc(BackendId(1), &dir.path().join("progress"));

    let cancel = CancelToken::new();
    let (progress_tx, progress_rx) = crossbeam_channel::bounded(10000);
    let job = JobHandle::new(cancel, progress_tx);

    let start = Instant::now();
    let result = rfa_ops::copy(
        &*mock,
        vec![source],
        dest,
        ConflictPolicy::Replace,
        &job,
        None,
    );
    let elapsed = start.elapsed();
    assert!(result.is_ok());

    // Count progress updates received
    let mut update_count = 0;
    while progress_rx.try_recv().is_ok() {
        update_count += 1;
    }

    println!(
        "PROGRESS updates for 10k: {} in {:?} ({:.1} updates/sec)",
        update_count,
        elapsed,
        update_count as f64 / elapsed.as_secs_f64()
    );

    // Should be throttled to ~10/sec
    let updates_per_sec = update_count as f64 / elapsed.as_secs_f64();
    assert!(updates_per_sec < 50.0); // Allow some burst, but not hundreds
    // Note: on very fast operations, might get 0 updates if completes before first tick
}
