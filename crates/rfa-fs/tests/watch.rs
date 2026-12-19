mod common;

use std::ffi::OsString;
use std::fs;
use std::sync::mpsc;
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use common::TempDir;
use rfa_api::FsError;
use rfa_fs::{DirStamp, watch, watch_with_poll};

fn sorted_names(mut names: Vec<OsString>) -> Vec<String> {
    names.sort();
    names
        .into_iter()
        .map(|name| name.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn debounce_coalesces_a_burst_into_one_batch() {
    let dir = TempDir::new("watch-debounce");
    let (tx, rx) = mpsc::channel();
    let guard = watch(dir.path(), Duration::from_millis(80), move |batch| {
        let _ = tx.send(batch);
    })
    .unwrap();

    fs::write(dir.join("a.txt"), b"1").unwrap();
    fs::write(dir.join("b.txt"), b"2").unwrap();
    std::thread::sleep(Duration::from_millis(10));
    fs::write(dir.join("c.txt"), b"3").unwrap();

    let batch = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("watcher should report the burst");
    let names = sorted_names(batch.names);
    assert!(
        batch.rescan || names == vec!["a.txt", "b.txt", "c.txt"],
        "names={names:?} rescan={}",
        batch.rescan
    );
    if !batch.rescan {
        assert_eq!(names, vec!["a.txt", "b.txt", "c.txt"]);
    }
    assert!(batch.stamp.exists);
    assert!(batch.stamp.is_dir);

    // Quiet window: the burst must not produce a second batch.
    let second = rx.recv_timeout(Duration::from_millis(300));
    assert!(second.is_err(), "unexpected second batch: {second:?}");
    drop(guard);
}

#[test]
fn watcher_runs_on_background_thread_and_drop_stops_callbacks() {
    let dir = TempDir::new("watch-stop");
    let caller_thread = std::thread::current().id();
    let (tx, rx) = mpsc::channel::<(ThreadId, rfa_fs::WatchBatch)>();
    let start = Instant::now();
    let guard = watch_with_poll(
        dir.path(),
        Duration::from_millis(40),
        Duration::from_millis(10),
        move |batch| {
            let _ = tx.send((std::thread::current().id(), batch));
        },
    )
    .unwrap();
    assert!(start.elapsed() < Duration::from_millis(200));

    fs::write(dir.join("x.txt"), b"x").unwrap();
    let (id, batch) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_ne!(id, caller_thread, "callback must run on the watcher thread");
    assert!(!batch.names.is_empty() || batch.rescan);

    drop(guard);
    // Drain anything that was already queued, then verify no new callbacks.
    while rx.try_recv().is_ok() {}
    std::thread::sleep(Duration::from_millis(40));
    fs::write(dir.join("late.txt"), b"late").unwrap();
    assert!(
        rx.recv_timeout(Duration::from_millis(250)).is_err(),
        "no callbacks after the guard is dropped"
    );
}

#[test]
fn reopen_mtime_stamp_detects_changes_and_missing_directories() {
    let dir = TempDir::new("watch-stamp");
    let stamp = DirStamp::capture(dir.path()).unwrap();
    assert!(stamp.exists && stamp.is_dir);
    assert!(!stamp.changed_since(dir.path()).unwrap());

    std::thread::sleep(Duration::from_millis(25));
    fs::write(dir.join("new.txt"), b"x").unwrap();
    assert!(stamp.changed_since(dir.path()).unwrap());

    let stamp = DirStamp::capture(dir.path()).unwrap();
    std::thread::sleep(Duration::from_millis(25));
    fs::remove_file(dir.join("new.txt")).unwrap();
    assert!(stamp.changed_since(dir.path()).unwrap());

    let stamp = DirStamp::capture(dir.path()).unwrap();
    fs::remove_dir(dir.path()).unwrap();
    assert!(stamp.changed_since(dir.path()).unwrap());
    let missing = DirStamp::capture(dir.path()).unwrap();
    assert!(!missing.exists);
    assert!(!missing.changed_since(dir.path()).unwrap());
}

#[test]
fn watch_rejects_missing_or_non_directory_paths() {
    let dir = TempDir::new("watch-errors");
    let missing = dir.join("missing");
    assert_eq!(
        watch(&missing, Duration::from_millis(20), |_| {}).err(),
        Some(FsError::NotFound)
    );
    let file = dir.join("file.txt");
    fs::write(&file, b"x").unwrap();
    assert_eq!(
        watch(&file, Duration::from_millis(20), |_| {}).err(),
        Some(FsError::NotADirectory)
    );
}

#[test]
fn watch_reports_odd_unicode_and_space_names() {
    let dir = TempDir::new("watch-names");
    let (tx, rx) = mpsc::channel();
    let guard = watch_with_poll(
        dir.path(),
        Duration::from_millis(50),
        Duration::from_millis(10),
        move |batch| {
            let _ = tx.send(batch);
        },
    )
    .unwrap();
    let odd = " spaced é 😀 name.txt";
    fs::write(dir.join(odd), b"x").unwrap();
    let batch = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    if !batch.rescan {
        assert!(batch.names.iter().any(|name| name == odd));
    }
    drop(guard);
}
