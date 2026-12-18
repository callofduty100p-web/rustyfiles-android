//! Host-test fakes for the Android bridge traits in `rfa-api`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rfa_api::{
    Bitmap, CancelToken, FsError, JobHost, JobId, Kind, ListingSink, MediaBridge, Meta, Mode,
    OwnedFd, Platform, SafBridge, Volume, VolumeKind, VolumeProvider,
};

use crate::synthetic::emit_synthetic_entries;

const FAKE_DIR_MS: i64 = 1_704_067_200_000;

fn fake_dir_meta() -> Meta {
    Meta {
        kind: Kind::Dir,
        size: 0,
        modified_ms: FAKE_DIR_MS,
        created_ms: FAKE_DIR_MS,
        attributes: 0,
        mime: None,
    }
}

/// In-memory volume list for host tests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FakeVolumeProvider {
    volumes: Vec<Volume>,
}

impl FakeVolumeProvider {
    pub fn new(volumes: Vec<Volume>) -> Self {
        Self { volumes }
    }

    /// Internal storage plus an SD card, matching a typical phone.
    pub fn standard() -> Self {
        Self::new(vec![
            Volume {
                id: "primary".into(),
                label: "Internal storage".into(),
                kind: VolumeKind::Internal,
            },
            Volume {
                id: "sdcard".into(),
                label: "SD card".into(),
                kind: VolumeKind::SdCard,
            },
        ])
    }
}

impl Default for FakeVolumeProvider {
    fn default() -> Self {
        Self::standard()
    }
}

impl VolumeProvider for FakeVolumeProvider {
    fn volumes(&self) -> Vec<Volume> {
        self.volumes.clone()
    }
}

/// Recorded calls into [`FakeSafBridge`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SafCall {
    ListChildren {
        tree: String,
        document: String,
    },
    Stat {
        tree: String,
        document: String,
    },
    OpenFd {
        uri: String,
        mode: Mode,
    },
    Create {
        tree: String,
        parent: String,
        name: String,
        kind: Kind,
    },
    Rename {
        tree: String,
        document: String,
        new_name: String,
    },
    Remove {
        tree: String,
        document: String,
    },
}

struct FakeSafInner {
    docs: HashMap<String, usize>,
    calls: Mutex<Vec<SafCall>>,
    next_fd: AtomicI32,
    batch_size: AtomicUsize,
}

/// SAF bridge fake that serves synthetic documents and records every call.
#[derive(Clone)]
pub struct FakeSafBridge {
    inner: Arc<FakeSafInner>,
}

impl FakeSafBridge {
    pub fn with_docs<I, S>(docs: I) -> Self
    where
        I: IntoIterator<Item = (S, usize)>,
        S: Into<String>,
    {
        let docs = docs.into_iter().map(|(k, v)| (k.into(), v)).collect();
        Self {
            inner: Arc::new(FakeSafInner {
                docs,
                calls: Mutex::new(Vec::new()),
                next_fd: AtomicI32::new(1000),
                batch_size: AtomicUsize::new(512),
            }),
        }
    }

    pub fn standard() -> Self {
        Self::with_docs([
            ("root", 4usize),
            ("1k", 1_000),
            ("10k", 10_000),
            ("100k", 100_000),
            ("1m", 1_000_000),
        ])
    }

    pub fn with_batch_size(self, batch_size: usize) -> Self {
        self.inner
            .batch_size
            .store(batch_size.max(1), Ordering::Relaxed);
        self
    }

    pub fn calls(&self) -> Vec<SafCall> {
        self.inner.calls.lock().unwrap().clone()
    }

    pub fn clear_calls(&self) {
        self.inner.calls.lock().unwrap().clear();
    }
}

impl Default for FakeSafBridge {
    fn default() -> Self {
        Self::standard()
    }
}

impl SafBridge for FakeSafBridge {
    fn list_children(
        &self,
        tree: &str,
        document: &str,
        sink: &mut dyn ListingSink,
        cancel: &CancelToken,
    ) -> Result<(), FsError> {
        self.inner
            .calls
            .lock()
            .unwrap()
            .push(SafCall::ListChildren {
                tree: tree.to_owned(),
                document: document.to_owned(),
            });
        let count = self
            .inner
            .docs
            .get(document)
            .copied()
            .ok_or(FsError::NotFound)?;
        emit_synthetic_entries(
            count,
            self.inner.batch_size.load(Ordering::Relaxed),
            Duration::ZERO,
            sink,
            cancel,
        )
    }

    fn stat(&self, tree: &str, document: &str) -> Result<Meta, FsError> {
        self.inner.calls.lock().unwrap().push(SafCall::Stat {
            tree: tree.to_owned(),
            document: document.to_owned(),
        });
        if self.inner.docs.contains_key(document) {
            Ok(fake_dir_meta())
        } else {
            Err(FsError::NotFound)
        }
    }

    fn open_fd(&self, uri: &str, mode: Mode) -> Result<OwnedFd, FsError> {
        self.inner.calls.lock().unwrap().push(SafCall::OpenFd {
            uri: uri.to_owned(),
            mode,
        });
        if uri.is_empty() {
            return Err(FsError::NotFound);
        }
        Ok(OwnedFd(self.inner.next_fd.fetch_add(1, Ordering::Relaxed)))
    }

    fn create(&self, tree: &str, parent: &str, name: &str, kind: Kind) -> Result<String, FsError> {
        self.inner.calls.lock().unwrap().push(SafCall::Create {
            tree: tree.to_owned(),
            parent: parent.to_owned(),
            name: name.to_owned(),
            kind,
        });
        if name.is_empty() {
            return Err(FsError::Other("empty name".into()));
        }
        Ok(format!("content://fake/{tree}/{parent}/{name}"))
    }

    fn rename(&self, tree: &str, document: &str, new_name: &str) -> Result<String, FsError> {
        self.inner.calls.lock().unwrap().push(SafCall::Rename {
            tree: tree.to_owned(),
            document: document.to_owned(),
            new_name: new_name.to_owned(),
        });
        if new_name.is_empty() {
            return Err(FsError::Other("empty name".into()));
        }
        Ok(format!("content://fake/{tree}/{new_name}"))
    }

    fn remove(&self, tree: &str, document: &str) -> Result<(), FsError> {
        self.inner.calls.lock().unwrap().push(SafCall::Remove {
            tree: tree.to_owned(),
            document: document.to_owned(),
        });
        Ok(())
    }
}

/// Media bridge fake returning small deterministic bitmaps.
#[derive(Clone, Default)]
pub struct FakeMediaBridge {
    calls: Arc<Mutex<Vec<(String, u32)>>>,
}

impl FakeMediaBridge {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn calls(&self) -> Vec<(String, u32)> {
        self.calls.lock().unwrap().clone()
    }
}

impl MediaBridge for FakeMediaBridge {
    fn thumbnail(&self, uri: &str, max_px: u32) -> Option<Bitmap> {
        self.calls.lock().unwrap().push((uri.to_owned(), max_px));
        if max_px == 0 || uri.contains("missing") {
            return None;
        }
        let edge = if max_px >= 2 { 2u32 } else { 1u32 };
        let mut pixels = Vec::with_capacity((edge * edge * 4) as usize);
        for y in 0..edge {
            for x in 0..edge {
                pixels.extend_from_slice(&[
                    (0xE8u32 + x * 16) as u8,
                    (0x62u32 + y * 16) as u8,
                    0x2C,
                    0xFF,
                ]);
            }
        }
        Bitmap::new_rgba8(edge, edge, pixels)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobHostEvent {
    Started { id: JobId, title: String },
    Progress { id: JobId, done: u64, total: u64 },
    Finished { id: JobId },
}

/// Records job notifications for assertion in host tests.
#[derive(Clone, Default)]
pub struct FakeJobHost {
    events: Arc<Mutex<Vec<JobHostEvent>>>,
}

impl FakeJobHost {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn events(&self) -> Vec<JobHostEvent> {
        self.events.lock().unwrap().clone()
    }
}

impl JobHost for FakeJobHost {
    fn job_started(&self, id: JobId, title: &str) {
        self.events.lock().unwrap().push(JobHostEvent::Started {
            id,
            title: title.to_owned(),
        });
    }

    fn job_progress(&self, id: JobId, done: u64, total: u64) {
        self.events
            .lock()
            .unwrap()
            .push(JobHostEvent::Progress { id, done, total });
    }

    fn job_finished(&self, id: JobId) {
        self.events
            .lock()
            .unwrap()
            .push(JobHostEvent::Finished { id });
    }
}

struct FakePlatformInner {
    callbacks: Mutex<Vec<Arc<dyn Fn() + Send + Sync>>>,
    multicast_held: AtomicBool,
    multicast_history: Mutex<Vec<bool>>,
}

/// Host platform fake: retains every low-memory callback and records multicast
/// lock transitions. Clones share state.
#[derive(Clone)]
pub struct FakePlatform {
    inner: Arc<FakePlatformInner>,
}

impl Default for FakePlatform {
    fn default() -> Self {
        Self::new()
    }
}

impl FakePlatform {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(FakePlatformInner {
                callbacks: Mutex::new(Vec::new()),
                multicast_held: AtomicBool::new(false),
                multicast_history: Mutex::new(Vec::new()),
            }),
        }
    }

    /// Simulates Android's low-memory callback, invoking every registered listener.
    pub fn trigger_low_memory(&self) {
        let callbacks = self.inner.callbacks.lock().unwrap().clone();
        for callback in callbacks {
            callback();
        }
    }

    pub fn low_memory_callback_count(&self) -> usize {
        self.inner.callbacks.lock().unwrap().len()
    }

    pub fn multicast_lock_held(&self) -> bool {
        self.inner.multicast_held.load(Ordering::Acquire)
    }

    pub fn multicast_history(&self) -> Vec<bool> {
        self.inner.multicast_history.lock().unwrap().clone()
    }
}

impl Platform for FakePlatform {
    fn on_low_memory(&self, f: Box<dyn Fn() + Send + Sync>) {
        self.inner.callbacks.lock().unwrap().push(Arc::from(f));
    }

    fn multicast_lock(&self, held: bool) {
        self.inner.multicast_held.store(held, Ordering::Release);
        self.inner.multicast_history.lock().unwrap().push(held);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn volume_provider_returns_standard_volumes() {
        let provider = FakeVolumeProvider::standard();
        let volumes = provider.volumes();
        assert_eq!(volumes.len(), 2);
        assert_eq!(volumes[0].kind, VolumeKind::Internal);
        assert_eq!(volumes[1].kind, VolumeKind::SdCard);
    }

    #[test]
    fn platform_retains_all_low_memory_callbacks_and_records_multicast() {
        let platform = FakePlatform::new();
        let a = Arc::new(AtomicUsize::new(0));
        let b = Arc::new(AtomicUsize::new(0));
        let a2 = Arc::clone(&a);
        let b2 = Arc::clone(&b);
        platform.on_low_memory(Box::new(move || {
            a2.fetch_add(1, Ordering::SeqCst);
        }));
        platform.on_low_memory(Box::new(move || {
            b2.fetch_add(1, Ordering::SeqCst);
        }));
        assert_eq!(platform.low_memory_callback_count(), 2);
        platform.trigger_low_memory();
        platform.trigger_low_memory();
        assert_eq!(a.load(Ordering::SeqCst), 2);
        assert_eq!(b.load(Ordering::SeqCst), 2);
        assert!(!platform.multicast_lock_held());
        platform.multicast_lock(true);
        assert!(platform.multicast_lock_held());
        platform.multicast_lock(false);
        assert!(!platform.multicast_lock_held());
        assert_eq!(platform.multicast_history(), vec![true, false]);
    }

    #[test]
    fn media_and_job_fakes_record_calls() {
        let media = FakeMediaBridge::new();
        let bitmap = media.thumbnail("content://media/1", 128).unwrap();
        assert_eq!((bitmap.width(), bitmap.height()), (2, 2));
        assert_eq!(bitmap.byte_len(), 16);
        assert!(media.thumbnail("content://media/missing", 128).is_none());
        assert!(media.thumbnail("content://media/1", 0).is_none());
        assert_eq!(media.calls().len(), 3);

        let host = FakeJobHost::new();
        host.job_started(JobId(9), "Copy 20 files");
        host.job_progress(JobId(9), 5, 20);
        host.job_finished(JobId(9));
        assert_eq!(
            host.events(),
            vec![
                JobHostEvent::Started {
                    id: JobId(9),
                    title: "Copy 20 files".into(),
                },
                JobHostEvent::Progress {
                    id: JobId(9),
                    done: 5,
                    total: 20,
                },
                JobHostEvent::Finished { id: JobId(9) },
            ]
        );
    }

    #[test]
    fn saf_fake_records_calls_and_serves_stat_create_fd_rename_remove() {
        let saf = FakeSafBridge::standard();
        let meta = saf.stat("tree-1", "100k").unwrap();
        assert_eq!(meta.kind, Kind::Dir);
        assert_eq!(saf.stat("tree-1", "nope"), Err(FsError::NotFound));
        let fd_a = saf.open_fd("content://docs/100k", Mode::Read).unwrap();
        let fd_b = saf.open_fd("content://docs/100k", Mode::Read).unwrap();
        assert_ne!(fd_a, fd_b);
        assert_eq!(saf.open_fd("", Mode::Read), Err(FsError::NotFound));
        assert_eq!(
            saf.create("tree-1", "root", "new.txt", Kind::File).unwrap(),
            "content://fake/tree-1/root/new.txt"
        );
        assert_eq!(
            saf.rename("tree-1", "doc-1", "renamed.txt").unwrap(),
            "content://fake/tree-1/renamed.txt"
        );
        saf.remove("tree-1", "doc-1").unwrap();
        assert_eq!(saf.calls().len(), 8);
    }
}
