#![allow(dead_code)]

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rfa_api::{CancelToken, Kind, ListingSink, Location, Meta, RawEntry};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Self-cleaning unique temp directory for host tests.
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(tag: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("rfa-fs-{tag}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn join(&self, name: impl AsRef<Path>) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Sink that records everything and can cancel on the first batch/metadata.
#[derive(Default)]
pub struct RecordingSink {
    pub entries: Vec<(OsString, Kind)>,
    pub metadata: Vec<(u32, Meta)>,
    pub batches: usize,
    pub metadata_calls: usize,
    pub cancel_on_batch: Option<CancelToken>,
    pub cancel_on_metadata: Option<CancelToken>,
}

impl RecordingSink {
    pub fn with_batch_cancel(token: CancelToken) -> Self {
        Self {
            cancel_on_batch: Some(token),
            ..Self::default()
        }
    }

    pub fn with_metadata_cancel(token: CancelToken) -> Self {
        Self {
            cancel_on_metadata: Some(token),
            ..Self::default()
        }
    }

    pub fn names(&self) -> Vec<OsString> {
        let mut names: Vec<OsString> = self.entries.iter().map(|(n, _)| n.clone()).collect();
        names.sort();
        names
    }
}

impl ListingSink for RecordingSink {
    fn batch(&mut self, raw: &[RawEntry<'_>]) {
        self.batches += 1;
        for entry in raw {
            self.entries.push((entry.name.to_os_string(), entry.kind));
        }
        if let Some(token) = &self.cancel_on_batch {
            token.cancel();
        }
    }

    fn metadata(&mut self, index: u32, meta: &Meta) {
        self.metadata_calls += 1;
        self.metadata.push((index, *meta));
        if let Some(token) = &self.cancel_on_metadata {
            token.cancel();
        }
    }
}

pub fn direct_location(path: &Path, backend: rfa_api::BackendId) -> Location {
    Location::new(backend, path.as_os_str().to_os_string())
}

/// Attempts to create a symlink; returns false when the host lacks privilege
/// (for example Windows without Developer Mode/administrator).
pub fn try_symlink_file(link: &Path, target: &Path) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, link).is_ok()
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (link, target);
        false
    }
}
