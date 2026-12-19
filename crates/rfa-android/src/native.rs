//! Capability trait between [`crate::bridge::AndroidBridge`] and the Android
//! implementation (`JniBackend`, or a host-test fake).
//!
//! All methods are synchronous calls into Android APIs executed on a worker
//! thread; none of them may be called from the UI thread. The trait is
//! JNI-free so the bridge logic (batching, cancellation, error mapping,
//! metadata conversion) is unit-tested on the host.

use rfa_api::{Bitmap, FsError, JobId, Kind, Mode, OwnedFd, Volume};

/// One SAF/list record as returned by the shim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListRecord {
    pub name: String,
    pub kind: Kind,
    pub size: u64,
    pub modified_ms: i64,
    pub mime: String,
}

/// One page of a SAF directory listing. `done` means the cursor is exhausted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListPage {
    pub records: Vec<ListRecord>,
    pub done: bool,
}

impl ListPage {
    pub fn last(records: Vec<ListRecord>) -> Self {
        Self {
            records,
            done: true,
        }
    }
}

/// Android platform operations needed by the `rfa-api` bridge traits.
///
/// `saf_list_open`/`saf_list_page`/`saf_list_close` model a server-side cursor
/// session: Rust owns the session id and always closes it (even on cancel or
/// error) via a drop guard in [`crate::bridge::AndroidBridge`].
pub trait NativeBackend: Send + Sync {
    fn volumes(&self) -> Result<Vec<Volume>, FsError>;

    fn saf_list_open(&self, tree: &str, document: &str) -> Result<i64, FsError>;
    fn saf_list_page(&self, session: i64, limit: u32) -> Result<ListPage, FsError>;
    fn saf_list_close(&self, session: i64);

    fn saf_stat(&self, tree: &str, document: &str) -> Result<ListRecord, FsError>;
    fn saf_open_fd(&self, uri: &str, mode: Mode) -> Result<OwnedFd, FsError>;
    fn saf_create(
        &self,
        tree: &str,
        parent: &str,
        name: &str,
        kind: Kind,
    ) -> Result<String, FsError>;
    fn saf_rename(&self, tree: &str, document: &str, new_name: &str) -> Result<String, FsError>;
    fn saf_remove(&self, tree: &str, document: &str) -> Result<(), FsError>;

    fn media_thumbnail(&self, uri: &str, max_px: u32) -> Option<Bitmap>;

    fn job_started(&self, id: JobId, title: &str);
    fn job_progress(&self, id: JobId, done: u64, total: u64);
    fn job_finished(&self, id: JobId);

    fn on_low_memory(&self, callback: Box<dyn Fn() + Send + Sync>);
    fn multicast_lock(&self, held: bool);
}
