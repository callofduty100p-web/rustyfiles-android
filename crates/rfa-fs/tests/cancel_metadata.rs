//! Regression: cancelling during the metadata pass must never hang. The producer
//! uses a bounded channel, so it is blocked in `send` when the consumer is slow.

use std::sync::mpsc;
use std::time::Duration;

use rfa_api::{CancelToken, FsBackend, FsError, ListingSink, Location, Meta, RawEntry};
use rfa_fs::{DIRECT_BACKEND_ID, DirectFs};

/// Enough entries for many more chunks than the channel holds.
const FILES: usize = 4000;

#[derive(Clone, Copy)]
enum Action {
    None,
    CancelOnName,
    CancelOnMetadata,
    PanicOnMetadata,
}

struct Sink {
    action: Action,
    cancel: CancelToken,
    names: usize,
    metadata: usize,
}

impl ListingSink for Sink {
    fn batch(&mut self, raw: &[RawEntry<'_>]) {
        self.names += raw.len();
        if matches!(self.action, Action::CancelOnName) {
            self.cancel.cancel();
        }
    }

    fn metadata(&mut self, _index: u32, _meta: &Meta) {
        self.metadata += 1;
        if self.metadata == 1 {
            // Let the producer fill the channel and block in `send`.
            std::thread::sleep(Duration::from_millis(150));
            match self.action {
                Action::CancelOnMetadata => self.cancel.cancel(),
                Action::PanicOnMetadata => panic!("sink failure"),
                _ => {}
            }
        }
    }
}

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..FILES {
        std::fs::write(dir.path().join(format!("f{i}")), b"").unwrap();
    }
    dir
}

/// Runs `list` on another thread and fails, instead of hanging, on deadlock.
fn run(path: &std::path::Path, action: Action) -> (Result<(), FsError>, usize, usize) {
    let (tx, rx) = mpsc::channel();
    let location = Location::new(DIRECT_BACKEND_ID, path.as_os_str().to_owned());
    std::thread::spawn(move || {
        let cancel = CancelToken::new();
        let mut sink = Sink {
            action,
            cancel: cancel.clone(),
            names: 0,
            metadata: 0,
        };
        let result = DirectFs::default().list(&location, &mut sink, &cancel);
        let _ = tx.send((result, sink.names, sink.metadata));
    });
    rx.recv_timeout(Duration::from_secs(20))
        .expect("listing deadlocked or worker panicked")
}

#[test]
fn large_directory_completes() {
    let dir = fixture();
    assert_eq!(run(dir.path(), Action::None), (Ok(()), FILES, FILES));
}

#[test]
fn cancel_during_enumeration() {
    let dir = fixture();
    let (result, _, metadata) = run(dir.path(), Action::CancelOnName);
    assert_eq!(result, Err(FsError::Cancelled));
    assert_eq!(metadata, 0);
}

#[test]
fn repeated_cancel_while_producer_is_sending() {
    let dir = fixture();
    for _ in 0..5 {
        let (result, names, metadata) = run(dir.path(), Action::CancelOnMetadata);
        assert_eq!(result, Err(FsError::Cancelled));
        assert_eq!(names, FILES);
        assert_eq!(metadata, 1);
    }
}

#[test]
fn receiver_unwinding_releases_the_producer() {
    let dir = fixture();
    let location = Location::new(DIRECT_BACKEND_ID, dir.path().as_os_str().to_owned());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let cancel = CancelToken::new();
        let mut sink = Sink {
            action: Action::PanicOnMetadata,
            cancel: cancel.clone(),
            names: 0,
            metadata: 0,
        };
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            DirectFs::default().list(&location, &mut sink, &cancel)
        }));
        let _ = tx.send(outcome.is_err());
    });
    assert_eq!(rx.recv_timeout(Duration::from_secs(20)), Ok(true));
}
