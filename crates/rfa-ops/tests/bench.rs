//! Benchmarks for file operations.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use rfa_api::{BackendId, CancelToken, Location};
use rfa_fs::DirectFs;
use rfa_ops::{ConflictPolicy, JobHandle, Journal, Trash};
use tempfile::tempdir;

fn loc(backend: BackendId, path: &std::path::Path) -> Location {
    Location::new(backend, path)
}

fn setup_bench() -> (tempfile::TempDir, Arc<DirectFs>, Journal, Trash) {
    let dir = tempdir().unwrap();
    let mock = Arc::new(DirectFs::new(BackendId(1)).with_batch_size(4096));
    let journal = Journal::new(dir.path()).unwrap();
    let trash = Trash::with_root(dir.path().join(".trash"), 10000).unwrap();
    (dir, mock, journal, trash)
}

fn create_test_files(dir: &std::path::Path, count: usize) -> Vec<PathBuf> {
    let mut paths = Vec::with_capacity(count);
    for i in 0..count {
        let path = dir.join(format!("bench_file_{:05}.txt", i));
        fs::write(&path, [0u8; 1024]).unwrap(); // 1KB files
        paths.push(path);
    }
    paths
}

fn copy_into_dir(src_dir: &std::path::Path, dst_dir: &std::path::Path, count: usize) {
    fs::create_dir_all(dst_dir).unwrap();
    for i in 0..count {
        let name = format!("bench_file_{:05}.txt", i);
        fs::copy(src_dir.join(&name), dst_dir.join(&name)).unwrap();
    }
}

#[test]
fn bench_copy_10000_small_files() {
    let (dir, mock, _journal, _trash) = setup_bench();

    // Create real test files
    create_test_files(dir.path(), 10000);

    let source = loc(BackendId(1), dir.path());
    let dest = loc(BackendId(1), &dir.path().join("copy"));

    let cancel = CancelToken::new();
    let (progress_tx, _rx) = crossbeam_channel::bounded(1000);
    let job = JobHandle::new(cancel, progress_tx);

    let start = Instant::now();
    // Throughput benchmark: journal fsync per entry is measured separately in
    // bench_journal_operations; here we test copy throughput without journal.
    let result = rfa_ops::copy(&*mock, vec![source], dest, ConflictPolicy::Replace, &job, None);
    let elapsed = start.elapsed();

    assert!(result.is_ok());
    let bytes = result.unwrap();

    println!("COPY 10k files: {:?} ({} bytes, {:.2} MB/s)", elapsed, bytes, bytes as f64 / 1024.0 / 1024.0 / elapsed.as_secs_f64());

    // Should complete in reasonable time
    assert!(elapsed < Duration::from_secs(60));
}

#[test]
fn bench_copy_10000_small_files_naive() {
    let (dir, mock, journal, _trash) = setup_bench();

    // Create real test files
    create_test_files(dir.path(), 10000);

    // Naive loop: create 10k files and copy them one at a time with std::fs.
    let start = Instant::now();
    let mut total_bytes = 0u64;
    let naive_src = dir.path().join("naive_src");
    let naive_dst = dir.path().join("naive");
    fs::create_dir_all(&naive_src).unwrap();
    for i in 0..10_000 {
        let path = naive_src.join(format!("bench_file_{:05}.txt", i));
        fs::write(&path, [0u8; 1024]).unwrap();
        total_bytes += fs::metadata(&path).unwrap().len();
    }
    fs::create_dir_all(&naive_dst).unwrap();
    for i in 0..10_000 {
        let name = format!("bench_file_{:05}.txt", i);
        total_bytes += fs::copy(naive_src.join(&name), naive_dst.join(&name)).unwrap();
    }

    let elapsed = start.elapsed();

    println!("NAIVE COPY 10k files: {:?} ({} bytes, {:.2} MB/s)", elapsed, total_bytes, total_bytes as f64 / 1024.0 / 1024.0 / elapsed.as_secs_f64());

    assert!(elapsed < Duration::from_secs(120));
}

#[test]
fn bench_move_same_volume_10000() {
    let (dir, mock, _journal, _trash) = setup_bench();

    create_test_files(dir.path(), 10000);

    let source = loc(BackendId(1), dir.path());
    let dest = loc(BackendId(1), &dir.path().join("move"));

    let cancel = CancelToken::new();
    let (progress_tx, _rx) = crossbeam_channel::bounded(1000);
    let job = JobHandle::new(cancel, progress_tx);

    let start = Instant::now();
    // Throughput benchmark: journal fsync per entry is measured separately.
    let result = rfa_ops::move_op(&*mock, vec![source], dest, ConflictPolicy::Replace, &job, None, None);
    let elapsed = start.elapsed();

    assert!(result.is_ok());
    let bytes = result.unwrap();

    println!("MOVE 10k files (same volume): {:?} ({} bytes, {:.2} MB/s)", elapsed, bytes, bytes as f64 / 1024.0 / 1024.0 / elapsed.as_secs_f64());

    assert!(elapsed < Duration::from_secs(60));
}

#[test]
fn bench_trash_10000() {
    let (dir, mock, _journal, trash) = setup_bench();

    // Create real files to trash
    create_test_files(dir.path(), 10000);

    let cancel = CancelToken::new();
    let (progress_tx, _rx) = crossbeam_channel::bounded(1000);
    let job = JobHandle::new(cancel, progress_tx);

    let sources: Vec<Location> = (0..10000)
        .map(|i| loc(BackendId(1), &dir.path().join(format!("bench_file_{:05}.txt", i))))
        .collect();

    let start = Instant::now();
    // Throughput benchmark: journal fsync per entry is measured separately.
    let result = rfa_ops::trash_op(&*mock, sources, &job, None, &trash);
    let elapsed = start.elapsed();

    assert!(result.is_ok());
    let bytes = result.unwrap();

    println!("TRASH 10k files: {:?} ({} bytes, {:.2} MB/s)", elapsed, bytes, bytes as f64 / 1024.0 / 1024.0 / elapsed.as_secs_f64());

    assert!(elapsed < Duration::from_secs(60));
}

#[test]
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
fn bench_progress_reporting() {
    let (dir, mock, _journal, _trash) = setup_bench();

    create_test_files(dir.path(), 10000);
    let _ = mock;

    let source = loc(BackendId(1), dir.path());
    let dest = loc(BackendId(1), &dir.path().join("progress"));

    let cancel = CancelToken::new();
    let (progress_tx, progress_rx) = crossbeam_channel::bounded(10000);
    let job = JobHandle::new(cancel, progress_tx);

    let start = Instant::now();
    let _result = rfa_ops::copy(&*mock, vec![source], dest, ConflictPolicy::Replace, &job, None);
    let elapsed = start.elapsed();

    // Count progress updates received
    let mut update_count = 0;
    while progress_rx.try_recv().is_ok() {
        update_count += 1;
    }

    println!("PROGRESS updates for 10k: {} in {:?} ({:.1} updates/sec)", update_count, elapsed, update_count as f64 / elapsed.as_secs_f64());

    // Should be throttled to ~10/sec
    let updates_per_sec = update_count as f64 / elapsed.as_secs_f64();
    assert!(updates_per_sec < 50.0); // Allow some burst, but not hundreds
    // Note: on very fast operations, might get 0 updates if completes before first tick
}