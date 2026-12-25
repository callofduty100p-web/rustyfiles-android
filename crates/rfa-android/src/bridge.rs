//! `rfa-api` bridge trait implementations over a [`NativeBackend`].

use rfa_api::{
    Bitmap, CancelToken, FsError, JobHost, JobId, Kind, ListingSink, MediaBridge, Meta, Mode,
    OwnedFd, Platform, RawEntry, SafBridge, Volume, VolumeProvider,
};

use crate::codec::meta_from_record;
use crate::native::{KeystoreCredential, ListPage, NativeBackend};

/// Maximum entries requested per SAF page (bounded allocation per JNI call).
pub const DEFAULT_SAF_PAGE_SIZE: u32 = 512;

/// Implements the five `rfa-api` Android traits over a backend. `Send + Sync`
/// whenever the backend is.
pub struct AndroidBridge<B: NativeBackend> {
    backend: B,
    page_size: u32,
}

impl<B: NativeBackend> AndroidBridge<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            page_size: DEFAULT_SAF_PAGE_SIZE,
        }
    }

    pub fn with_page_size(backend: B, page_size: u32) -> Self {
        Self {
            backend,
            page_size: page_size.max(1),
        }
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }
}

/// Closes a SAF listing session on every exit path (success, error, cancel,
/// unwind) so the Java-side cursor never leaks.
struct SessionGuard<'a, B: NativeBackend> {
    backend: &'a B,
    session: Option<i64>,
}

impl<'a, B: NativeBackend> SessionGuard<'a, B> {
    fn new(backend: &'a B, session: i64) -> Self {
        Self {
            backend,
            session: Some(session),
        }
    }
}

impl<B: NativeBackend> Drop for SessionGuard<'_, B> {
    fn drop(&mut self) {
        if let Some(session) = self.session.take() {
            self.backend.saf_list_close(session);
        }
    }
}

impl<B: NativeBackend> VolumeProvider for AndroidBridge<B> {
    fn volumes(&self) -> Vec<Volume> {
        self.backend.volumes().unwrap_or_default()
    }
}

impl<B: NativeBackend> SafBridge for AndroidBridge<B> {
    fn list_children(
        &self,
        tree: &str,
        document: &str,
        sink: &mut dyn ListingSink,
        cancel: &CancelToken,
    ) -> Result<(), FsError> {
        if cancel.is_cancelled() {
            return Err(FsError::Cancelled);
        }
        let session = self.backend.saf_list_open(tree, document)?;
        if session < 0 {
            return Err(FsError::NotFound);
        }
        let guard = SessionGuard::new(&self.backend, session);
        let mut emitted: u32 = 0;
        loop {
            if cancel.is_cancelled() {
                return Err(FsError::Cancelled);
            }
            let page = self.backend.saf_list_page(session, self.page_size)?;
            emit_page(&page, &mut emitted, sink)?;
            if page.done {
                break;
            }
        }
        drop(guard);
        Ok(())
    }

    fn stat(&self, tree: &str, document: &str) -> Result<Meta, FsError> {
        let record = self.backend.saf_stat(tree, document)?;
        Ok(meta_from_record(&record))
    }

    fn open_fd(&self, uri: &str, mode: Mode) -> Result<OwnedFd, FsError> {
        if uri.is_empty() {
            return Err(FsError::NotFound);
        }
        let fd = self.backend.saf_open_fd(uri, mode)?;
        if fd.0 < 0 {
            return Err(FsError::Other("SAF open returned a negative fd".into()));
        }
        Ok(fd)
    }

    fn create(&self, tree: &str, parent: &str, name: &str, kind: Kind) -> Result<String, FsError> {
        if name.is_empty() || name.contains('/') || name.contains('\0') {
            return Err(FsError::Other("invalid document name".into()));
        }
        if !matches!(kind, Kind::File | Kind::Dir) {
            return Err(FsError::Unsupported);
        }
        self.backend.saf_create(tree, parent, name, kind)
    }

    fn rename(&self, tree: &str, document: &str, new_name: &str) -> Result<String, FsError> {
        if new_name.is_empty() || new_name.contains('/') || new_name.contains('\0') {
            return Err(FsError::Other("invalid document name".into()));
        }
        self.backend.saf_rename(tree, document, new_name)
    }

    fn remove(&self, tree: &str, document: &str) -> Result<(), FsError> {
        self.backend.saf_remove(tree, document)
    }
}

fn emit_page(
    page: &ListPage,
    emitted: &mut u32,
    sink: &mut dyn ListingSink,
) -> Result<(), FsError> {
    if page.records.is_empty() {
        if page.done {
            return Ok(());
        }
        return Err(FsError::Other(
            "SAF page was empty but not marked done".into(),
        ));
    }
    {
        let raw: Vec<RawEntry<'_>> = page
            .records
            .iter()
            .map(|record| RawEntry::from_str(&record.name, record.kind))
            .collect();
        sink.batch(&raw);
    }
    for (index, record) in page.records.iter().enumerate() {
        let meta = meta_from_record(record);
        let sink_index = emitted
            .checked_add(u32::try_from(index).map_err(|_| FsError::Unsupported)?)
            .ok_or(FsError::Unsupported)?;
        sink.metadata(sink_index, &meta);
    }
    *emitted = emitted
        .checked_add(u32::try_from(page.records.len()).map_err(|_| FsError::Unsupported)?)
        .ok_or(FsError::Unsupported)?;
    Ok(())
}

impl<B: NativeBackend> MediaBridge for AndroidBridge<B> {
    fn thumbnail(&self, uri: &str, max_px: u32) -> Option<Bitmap> {
        if uri.is_empty() || max_px == 0 {
            return None;
        }
        self.backend
            .media_thumbnail(uri, max_px)
            .filter(|bitmap| bitmap.width() > 0 && bitmap.height() > 0)
    }
}

impl<B: NativeBackend> JobHost for AndroidBridge<B> {
    fn job_started(&self, id: JobId, title: &str) {
        self.backend.job_started(id, title);
    }

    fn job_progress(&self, id: JobId, done: u64, total: u64) {
        self.backend.job_progress(id, done, total);
    }

    fn job_finished(&self, id: JobId) {
        self.backend.job_finished(id);
    }
}

impl<B: NativeBackend> Platform for AndroidBridge<B> {
    fn on_low_memory(&self, f: Box<dyn Fn() + Send + Sync>) {
        self.backend.on_low_memory(f);
    }

    fn multicast_lock(&self, held: bool) {
        self.backend.multicast_lock(held);
    }
}

// --- Keystore passthrough (WP-13) ---
// AndroidBridge exposes the NativeBackend keystore methods so that
// rfa-net's AndroidKeystore can delegate to the Java-side Bridge.
#[allow(dead_code)]
impl<B: NativeBackend> AndroidBridge<B> {
    pub fn keystore_store(
        &self,
        handle_id: &str,
        handle_label: &str,
        handle_username: &str,
        password: Option<&str>,
        private_key_pem: Option<&str>,
        private_key_passphrase: Option<&str>,
    ) -> Result<(), FsError> {
        self.backend.keystore_store(
            handle_id,
            handle_label,
            handle_username,
            password,
            private_key_pem,
            private_key_passphrase,
        )
    }

    pub fn keystore_retrieve(&self, handle_id: &str) -> KeystoreCredential {
        self.backend.keystore_retrieve(handle_id)
    }

    pub fn keystore_delete(&self, handle_id: &str) -> Result<(), FsError> {
        self.backend.keystore_delete(handle_id)
    }

    pub fn keystore_list(&self) -> Result<Vec<(String, String, String)>, FsError> {
        self.backend.keystore_list()
    }

    pub fn keystore_exists(&self, handle_id: &str) -> Result<bool, FsError> {
        self.backend.keystore_exists(handle_id)
    }
}
