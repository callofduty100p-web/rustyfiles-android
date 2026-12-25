//! Host tests for `rfa-android`: codec, exception mapping, global-ref
//! accounting, the bridge over a fake native backend, shell logic, callbacks,
//! events, and the `rfa-mock` fakes for every `rfa-api` bridge trait.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use rfa_android::bridge::AndroidBridge;
use rfa_android::callbacks::CallbackRegistry;
use rfa_android::codec;
use rfa_android::events::{EventBus, ShellEvent};
use rfa_android::exception::map_java_exception;
use rfa_android::global_ref::{RefCounters, RefLease};
use rfa_android::jni_backend::JniBackend;
use rfa_android::native::{ListPage, ListRecord, NativeBackend};
use rfa_android::shell::{AccessState, Shell, ShellBackend};
use rfa_api::{
    Bitmap, CancelToken, FsError, JobHost, JobId, Kind, ListingSink, MediaBridge, Meta, Mode,
    OwnedFd, Platform, RawEntry, SafBridge, Volume, VolumeKind, VolumeProvider,
};
use rfa_mock::fakes::{
    FakeJobHost, FakeMediaBridge, FakePlatform, FakeSafBridge, FakeVolumeProvider, JobHostEvent,
};

fn record(name: &str, kind: Kind, size: u64, modified_ms: i64, mime: &str) -> ListRecord {
    ListRecord {
        name: name.to_owned(),
        kind,
        size,
        modified_ms,
        mime: mime.to_owned(),
    }
}

// ---------------------------------------------------------------------------
// codec
// ---------------------------------------------------------------------------

#[test]
fn codec_field_escaping_round_trips_special_characters() {
    for raw in [
        "",
        "plain.txt",
        "tab\there",
        "line\nbreak",
        "carriage\rreturn",
        "back\\slash",
        "\\n literal",
        "unicode 😀 name",
    ] {
        let encoded = codec::escape_field(raw);
        assert!(
            !encoded.contains('\n') && !encoded.contains('\t'),
            "{raw:?}"
        );
        assert_eq!(codec::unescape_field(&encoded), raw);
    }
}

#[test]
fn codec_records_and_volumes_round_trip() {
    let volumes = vec![
        Volume {
            id: "primary".into(),
            label: "Internal\tstorage".into(),
            kind: VolumeKind::Internal,
        },
        Volume {
            id: "1234-5678".into(),
            label: "SD\ncard".into(),
            kind: VolumeKind::SdCard,
        },
        Volume {
            id: "usb".into(),
            label: "USB".into(),
            kind: VolumeKind::Usb,
        },
    ];
    let encoded = codec::encode_volumes(&volumes);
    assert!(encoded.ends_with('\n'));
    assert_eq!(codec::decode_volumes(&encoded).unwrap(), volumes);
    assert_eq!(codec::decode_volumes("").unwrap(), Vec::new());
    assert!(codec::decode_volumes("only\ttwo\n").is_err());
}

#[test]
fn codec_pages_carry_done_flag_and_metadata_fields() {
    let page = ListPage {
        records: vec![
            record("dir", Kind::Dir, 0, 100, "vnd.android.document/directory"),
            record("a\tb.txt", Kind::File, 42, -5, "text/plain"),
        ],
        done: false,
    };
    let encoded = codec::encode_page(&page);
    assert!(encoded.starts_with("M\n"));
    assert_eq!(codec::decode_page(&encoded).unwrap(), page);

    let last = ListPage::last(Vec::new());
    let encoded = codec::encode_page(&last);
    assert_eq!(encoded, "D\n");
    assert_eq!(codec::decode_page(&encoded).unwrap(), last);
    assert!(codec::decode_page("X\n").is_err());
    assert!(codec::decode_page("no header").is_err());
}

#[test]
fn codec_stat_string_list_and_meta_conversion() {
    let stat = record("", Kind::Dir, 7, 1234, "vnd.android.document/directory");
    let encoded = codec::encode_stat(&stat);
    let decoded = codec::decode_stat(&encoded).unwrap();
    assert_eq!(decoded.kind, Kind::Dir);
    assert_eq!(decoded.size, 7);
    assert_eq!(decoded.modified_ms, 1234);
    assert_eq!(decoded.mime, "vnd.android.document/directory");
    assert!(codec::decode_stat("").is_err());

    let items = vec!["content://tree/1".to_owned(), "with space".to_owned()];
    let encoded = codec::encode_string_list(&items);
    assert_eq!(codec::decode_string_list(&encoded).unwrap(), items);
    assert_eq!(codec::decode_string_list("").unwrap(), Vec::<String>::new());

    let hidden = record(".secret", Kind::File, 1, 2, "application/octet-stream");
    let meta = codec::meta_from_record(&hidden);
    assert_eq!(
        meta.attributes & rfa_api::attrs::HIDDEN,
        rfa_api::attrs::HIDDEN
    );
    assert_eq!(meta.mime.unwrap().as_str(), "application/octet-stream");
    let plain = record(
        "x",
        Kind::File,
        0,
        0,
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    );
    assert!(codec::meta_from_record(&plain).mime.is_none());
    assert_eq!(codec::mode_wire(Mode::Read), "r");
    assert_eq!(codec::mode_wire(Mode::WriteTruncate), "w");
    assert_eq!(codec::mode_wire(Mode::WriteAppend), "wa");
    assert_eq!(codec::mode_wire(Mode::ReadWrite), "rw");
}

// ---------------------------------------------------------------------------
// exception mapping
// ---------------------------------------------------------------------------

#[test]
fn java_exceptions_map_to_typed_fs_errors() {
    assert_eq!(
        map_java_exception("java.io.FileNotFoundException", "gone"),
        FsError::NotFound
    );
    assert_eq!(
        map_java_exception("java.lang.SecurityException", "no grant"),
        FsError::PermissionDenied
    );
    assert_eq!(
        map_java_exception("java.nio.file.FileAlreadyExistsException", "dup"),
        FsError::AlreadyExists
    );
    assert_eq!(
        map_java_exception("java.lang.UnsupportedOperationException", "nope"),
        FsError::Unsupported
    );
    assert_eq!(
        map_java_exception(
            "java.io.IOException",
            "write failed: ENOSPC (No space left on device)"
        ),
        FsError::OutOfSpace
    );
    assert_eq!(
        map_java_exception("java.io.IOException", "EROFS read-only"),
        FsError::ReadOnly
    );
    assert_eq!(
        map_java_exception("java.io.IOException", "Permission Denial: opening provider"),
        FsError::PermissionDenied
    );
    assert_eq!(
        map_java_exception("java.io.IOException", "ENOENT"),
        FsError::NotFound
    );
    assert_eq!(
        map_java_exception("java.lang.IllegalStateException", "query returned null"),
        FsError::Other("IllegalStateException: query returned null".into())
    );
    assert_eq!(
        map_java_exception("java.lang.OutOfMemoryError", ""),
        FsError::Other("java.lang.OutOfMemoryError".into())
    );
}

// ---------------------------------------------------------------------------
// global ref accounting
// ---------------------------------------------------------------------------

#[test]
fn ref_counters_track_live_references_and_leases_release_on_drop() {
    let counters = RefCounters::new();
    assert_eq!(
        (counters.created(), counters.deleted(), counters.live()),
        (0, 0, 0)
    );
    {
        let _a = RefLease::acquire(&counters);
        {
            let _b = RefLease::acquire(&counters);
            assert_eq!(counters.live(), 2);
        }
        assert_eq!(counters.live(), 1);
        assert_eq!(counters.deleted(), 1);
    }
    assert_eq!(counters.live(), 0);
    assert_eq!(counters.created(), 2);
    assert_eq!(counters.deleted(), 2);
    assert_eq!(
        rfa_android::GLOBAL_REFS.live(),
        0,
        "no test created JNI refs"
    );
}

// ---------------------------------------------------------------------------
// Fake native backend + AndroidBridge
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Recorder {
    events: Vec<String>,
}

struct FakeNative {
    volumes: Result<Vec<Volume>, FsError>,
    pages: Mutex<Vec<Result<ListPage, FsError>>>,
    sessions: Mutex<Vec<i64>>,
    next_session: Mutex<i64>,
    opened: Mutex<Vec<(String, String)>>,
    closed: Mutex<Vec<i64>>,
    page_limits: Mutex<Vec<u32>>,
    stat: Mutex<Result<ListRecord, FsError>>,
    open_fd: Mutex<Result<i32, FsError>>,
    recorded: Mutex<Recorder>,
    callbacks: CallbackRegistry,
    multicast: Mutex<Vec<bool>>,
    thumbnail: Mutex<Option<Bitmap>>,
    page_gate: PageGate,
}

type PageGate = Mutex<Option<Box<dyn Fn(u32) + Send>>>;

impl Default for FakeNative {
    fn default() -> Self {
        Self {
            volumes: Ok(Vec::new()),
            pages: Mutex::new(Vec::new()),
            sessions: Mutex::new(Vec::new()),
            next_session: Mutex::new(1),
            opened: Mutex::new(Vec::new()),
            closed: Mutex::new(Vec::new()),
            page_limits: Mutex::new(Vec::new()),
            stat: Mutex::new(Ok(record("", Kind::File, 0, 0, ""))),
            open_fd: Mutex::new(Ok(55)),
            recorded: Mutex::new(Recorder::default()),
            callbacks: CallbackRegistry::new(),
            multicast: Mutex::new(Vec::new()),
            thumbnail: Mutex::new(None),
            page_gate: Mutex::new(None),
        }
    }
}

impl NativeBackend for FakeNative {
    fn volumes(&self) -> Result<Vec<Volume>, FsError> {
        self.volumes.clone()
    }

    fn saf_list_open(&self, tree: &str, document: &str) -> Result<i64, FsError> {
        self.opened
            .lock()
            .unwrap()
            .push((tree.to_owned(), document.to_owned()));
        let mut next = self.next_session.lock().unwrap();
        let id = *next;
        *next += 1;
        self.sessions.lock().unwrap().push(id);
        Ok(id)
    }

    fn saf_list_page(&self, session: i64, limit: u32) -> Result<ListPage, FsError> {
        self.page_limits.lock().unwrap().push(limit);
        self.sessions.lock().unwrap().push(session);
        if let Some(gate) = self.page_gate.lock().unwrap().as_ref() {
            gate(limit);
        }
        let mut pages = self.pages.lock().unwrap();
        if pages.is_empty() {
            return Ok(ListPage::last(Vec::new()));
        }
        pages.remove(0)
    }

    fn saf_list_close(&self, session: i64) {
        self.closed.lock().unwrap().push(session);
    }

    fn saf_stat(&self, _tree: &str, _document: &str) -> Result<ListRecord, FsError> {
        self.stat.lock().unwrap().clone()
    }

    fn saf_open_fd(&self, uri: &str, mode: Mode) -> Result<OwnedFd, FsError> {
        self.recorded
            .lock()
            .unwrap()
            .events
            .push(format!("open:{uri}:{mode:?}"));
        match &*self.open_fd.lock().unwrap() {
            Ok(fd) => Ok(OwnedFd(*fd)),
            Err(error) => Err(error.clone()),
        }
    }

    fn saf_create(
        &self,
        tree: &str,
        parent: &str,
        name: &str,
        kind: Kind,
    ) -> Result<String, FsError> {
        Ok(format!("content://new/{tree}/{parent}/{name}/{kind:?}"))
    }

    fn saf_rename(&self, tree: &str, document: &str, new_name: &str) -> Result<String, FsError> {
        Ok(format!("content://renamed/{tree}/{document}/{new_name}"))
    }

    fn saf_remove(&self, _tree: &str, document: &str) -> Result<(), FsError> {
        self.recorded
            .lock()
            .unwrap()
            .events
            .push(format!("remove:{document}"));
        Ok(())
    }

    fn media_thumbnail(&self, _uri: &str, _max_px: u32) -> Option<Bitmap> {
        self.thumbnail.lock().unwrap().clone()
    }

    fn job_started(&self, id: JobId, title: &str) {
        self.recorded
            .lock()
            .unwrap()
            .events
            .push(format!("started:{}:{title}", id.0));
    }

    fn job_progress(&self, id: JobId, done: u64, total: u64) {
        self.recorded
            .lock()
            .unwrap()
            .events
            .push(format!("progress:{}:{done}/{total}", id.0));
    }

    fn job_finished(&self, id: JobId) {
        self.recorded
            .lock()
            .unwrap()
            .events
            .push(format!("finished:{}", id.0));
    }

    fn on_low_memory(&self, callback: Box<dyn Fn() + Send + Sync>) {
        self.callbacks.register(callback);
    }

    fn multicast_lock(&self, held: bool) {
        self.multicast.lock().unwrap().push(held);
    }

    // Keystore stubs (WP-13)
    fn keystore_store(
        &self,
        _handle_id: &str,
        _handle_label: &str,
        _handle_username: &str,
        _password: Option<&str>,
        _private_key_pem: Option<&str>,
        _private_key_passphrase: Option<&str>,
    ) -> Result<(), FsError> {
        Err(FsError::Other(
            "keystore store not implemented in test fake".into(),
        ))
    }

    fn keystore_retrieve(
        &self,
        _handle_id: &str,
    ) -> Result<(Option<String>, Option<String>, Option<String>), FsError> {
        Err(FsError::Other(
            "keystore retrieve not implemented in test fake".into(),
        ))
    }

    fn keystore_delete(&self, _handle_id: &str) -> Result<(), FsError> {
        Err(FsError::Other(
            "keystore delete not implemented in test fake".into(),
        ))
    }

    fn keystore_list(&self) -> Result<Vec<(String, String, String)>, FsError> {
        Err(FsError::Other(
            "keystore list not implemented in test fake".into(),
        ))
    }

    fn keystore_exists(&self, _handle_id: &str) -> Result<bool, FsError> {
        Err(FsError::Other(
            "keystore exists not implemented in test fake".into(),
        ))
    }
}

#[derive(Default)]
struct CollectSink {
    batches: Vec<Vec<(String, Kind)>>,
    metas: Vec<(u32, Meta)>,
    cancel_on_first: Option<CancelToken>,
}

impl ListingSink for CollectSink {
    fn batch(&mut self, raw: &[RawEntry<'_>]) {
        let batch: Vec<(String, Kind)> = raw
            .iter()
            .map(|e| (e.name.to_string_lossy().into_owned(), e.kind))
            .collect();
        self.batches.push(batch);
        if let Some(token) = &self.cancel_on_first {
            token.cancel();
        }
    }

    fn metadata(&mut self, index: u32, meta: &Meta) {
        self.metas.push((index, *meta));
    }
}

#[test]
fn bridge_volumes_stat_and_metadata_conversion() {
    let native = FakeNative {
        volumes: Ok(vec![Volume {
            id: "primary".into(),
            label: "Internal".into(),
            kind: VolumeKind::Internal,
        }]),
        ..Default::default()
    };
    *native.stat.lock().unwrap() = Ok(record(
        ".hidden",
        Kind::Dir,
        9,
        77,
        "vnd.android.document/directory",
    ));
    let bridge = AndroidBridge::new(native);
    assert_eq!(bridge.volumes().len(), 1);

    let meta = bridge.stat("tree", "doc").unwrap();
    assert_eq!(meta.kind, Kind::Dir);
    assert_eq!(meta.size, 9);
    assert_eq!(meta.modified_ms, 77);
    assert_eq!(meta.attributes, rfa_api::attrs::HIDDEN);
    assert_eq!(
        meta.mime.unwrap().as_str(),
        "vnd.android.document/directory"
    );

    *bridge.backend().stat.lock().unwrap() = Err(FsError::PermissionDenied);
    assert_eq!(bridge.stat("tree", "doc"), Err(FsError::PermissionDenied));
}

#[test]
fn bridge_volumes_error_becomes_empty_list() {
    let native = FakeNative {
        volumes: Err(FsError::PermissionDenied),
        ..Default::default()
    };
    assert!(AndroidBridge::new(native).volumes().is_empty());
}

#[test]
fn bridge_lists_pages_progressively_and_closes_session() {
    let native = FakeNative::default();
    *native.pages.lock().unwrap() = vec![
        Ok(ListPage {
            records: vec![
                record("a", Kind::File, 1, 10, "text/plain"),
                record("b", Kind::Dir, 0, 20, "vnd.android.document/directory"),
            ],
            done: false,
        }),
        Ok(ListPage::last(vec![record("c", Kind::File, 3, 30, "")])),
    ];
    let bridge = AndroidBridge::with_page_size(native, 2);
    let mut sink = CollectSink::default();
    bridge
        .list_children("tree://1", "doc", &mut sink, &CancelToken::new())
        .unwrap();

    assert_eq!(sink.batches.len(), 2);
    assert_eq!(
        sink.batches[0],
        vec![("a".into(), Kind::File), ("b".into(), Kind::Dir)]
    );
    assert_eq!(sink.batches[1], vec![("c".into(), Kind::File)]);
    assert_eq!(sink.metas.len(), 3);
    assert_eq!(sink.metas[0].0, 0);
    assert_eq!(sink.metas[2].0, 2);
    assert_eq!(sink.metas[2].1.modified_ms, 30);
    assert_eq!(
        bridge.backend().opened.lock().unwrap().as_slice(),
        [("tree://1".into(), "doc".into())]
    );
    assert_eq!(*bridge.backend().page_limits.lock().unwrap(), vec![2, 2]);
    assert_eq!(*bridge.backend().closed.lock().unwrap(), vec![1]);
}

#[test]
fn bridge_cancel_mid_listing_and_pre_cancel_close_or_skip_session() {
    let token = CancelToken::new();
    token.cancel();
    let native = FakeNative::default();
    let bridge = AndroidBridge::new(native);
    let mut sink = CollectSink::default();
    assert_eq!(
        bridge.list_children("t", "d", &mut sink, &token),
        Err(FsError::Cancelled)
    );
    assert!(bridge.backend().opened.lock().unwrap().is_empty());
    assert!(sink.batches.is_empty());

    let token = CancelToken::new();
    let native = FakeNative::default();
    *native.pages.lock().unwrap() = vec![
        Ok(ListPage {
            records: vec![record("a", Kind::File, 0, 0, "")],
            done: false,
        }),
        Ok(ListPage::last(vec![record("never", Kind::File, 0, 0, "")])),
    ];
    let bridge = AndroidBridge::new(native);
    let mut sink = CollectSink {
        cancel_on_first: Some(token.clone()),
        ..Default::default()
    };
    assert_eq!(
        bridge.list_children("t", "d", &mut sink, &token),
        Err(FsError::Cancelled)
    );
    assert_eq!(sink.batches.len(), 1);
    assert_eq!(sink.batches[0][0].0, "a");
    assert_eq!(*bridge.backend().closed.lock().unwrap(), vec![1]);
    assert_eq!(bridge.backend().page_limits.lock().unwrap().len(), 1);
}

#[test]
fn bridge_closes_session_and_propagates_errors() {
    let native = FakeNative::default();
    *native.pages.lock().unwrap() = vec![Err(FsError::PermissionDenied)];
    let bridge = AndroidBridge::new(native);
    let mut sink = CollectSink::default();
    assert_eq!(
        bridge.list_children("t", "d", &mut sink, &CancelToken::new()),
        Err(FsError::PermissionDenied)
    );
    assert_eq!(*bridge.backend().closed.lock().unwrap(), vec![1]);

    // Empty page that is not marked done is a backend bug, not an infinite loop.
    let native = FakeNative::default();
    *native.pages.lock().unwrap() = vec![Ok(ListPage {
        records: Vec::new(),
        done: false,
    })];
    let bridge = AndroidBridge::new(native);
    let result = bridge.list_children("t", "d", &mut sink, &CancelToken::new());
    assert!(matches!(result, Err(FsError::Other(_))));
    assert_eq!(bridge.backend().page_limits.lock().unwrap().len(), 1);
}

#[test]
fn bridge_fd_create_rename_remove_validation() {
    let native = FakeNative::default();
    *native.open_fd.lock().unwrap() = Ok(77);
    let bridge = AndroidBridge::new(native);
    assert_eq!(
        bridge.open_fd("content://doc/1", Mode::Read).unwrap(),
        OwnedFd(77)
    );
    assert_eq!(bridge.open_fd("", Mode::Read), Err(FsError::NotFound));
    *bridge.backend().open_fd.lock().unwrap() = Ok(-1);
    assert!(matches!(
        bridge.open_fd("content://doc/1", Mode::Read),
        Err(FsError::Other(_))
    ));

    assert_eq!(
        bridge.create("t", "p", "new.txt", Kind::File).unwrap(),
        "content://new/t/p/new.txt/File"
    );
    assert_eq!(
        bridge.create("t", "p", "dir", Kind::Dir).unwrap(),
        "content://new/t/p/dir/Dir"
    );
    assert!(matches!(
        bridge.create("t", "p", "", Kind::File),
        Err(FsError::Other(_))
    ));
    assert!(matches!(
        bridge.create("t", "p", "a/b", Kind::File),
        Err(FsError::Other(_))
    ));
    assert_eq!(
        bridge.create("t", "p", "link", Kind::Symlink),
        Err(FsError::Unsupported)
    );
    assert_eq!(
        bridge.rename("t", "d", "renamed").unwrap(),
        "content://renamed/t/d/renamed"
    );
    assert!(matches!(
        bridge.rename("t", "d", ""),
        Err(FsError::Other(_))
    ));
    bridge.remove("t", "d").unwrap();
    assert_eq!(
        bridge.backend().recorded.lock().unwrap().events,
        vec![
            "open:content://doc/1:Read",
            "open:content://doc/1:Read",
            "remove:d"
        ]
    );
}

#[test]
fn bridge_media_jobs_platform_and_callback_dispatch() {
    let native = FakeNative::default();
    let bitmap = Bitmap::new_rgba8(1, 1, vec![1, 2, 3, 4]);
    *native.thumbnail.lock().unwrap() = bitmap.clone();
    let bridge = AndroidBridge::new(native);

    assert_eq!(bridge.thumbnail("content://img", 64), bitmap);
    assert_eq!(bridge.thumbnail("", 64), None);
    assert_eq!(bridge.thumbnail("content://img", 0), None);

    bridge.job_started(JobId(5), "Copy 3 files");
    bridge.job_progress(JobId(5), 2, 3);
    bridge.job_finished(JobId(5));
    assert_eq!(
        bridge.backend().recorded.lock().unwrap().events,
        vec!["started:5:Copy 3 files", "progress:5:2/3", "finished:5"]
    );

    let hits = Arc::new(AtomicUsize::new(0));
    for _ in 0..3 {
        let hits = Arc::clone(&hits);
        bridge.on_low_memory(Box::new(move || {
            hits.fetch_add(1, Ordering::SeqCst);
        }));
    }
    assert_eq!(bridge.backend().callbacks.count(), 3);
    assert_eq!(bridge.backend().callbacks.dispatch(), 3);
    assert_eq!(hits.load(Ordering::SeqCst), 3);

    bridge.multicast_lock(true);
    bridge.multicast_lock(false);
    assert_eq!(
        *bridge.backend().multicast.lock().unwrap(),
        vec![true, false]
    );
}

#[test]
fn bridge_callback_registry_runs_every_callback_and_allows_registration_during_dispatch() {
    let registry = CallbackRegistry::new();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_a = Arc::clone(&hits);
    registry.register(Box::new(move || {
        hits_a.fetch_add(1, Ordering::SeqCst);
    }));
    let hits_b = Arc::clone(&hits);
    registry.register(Box::new(move || {
        hits_b.fetch_add(10, Ordering::SeqCst);
    }));
    assert_eq!(registry.dispatch(), 2);
    assert_eq!(hits.load(Ordering::SeqCst), 11);
    assert_eq!(registry.count(), 2);
}

// ---------------------------------------------------------------------------
// Shell logic
// ---------------------------------------------------------------------------

#[derive(Default)]
struct FakeShell {
    all_files: bool,
    grants: Mutex<Vec<String>>,
    valid_grants: Mutex<Vec<String>>,
    calls: Mutex<Vec<String>>,
    clipboard: Mutex<Option<String>>,
}

impl ShellBackend for FakeShell {
    fn all_files_access(&self) -> bool {
        self.all_files
    }
    fn open_all_files_settings(&self) {
        self.calls.lock().unwrap().push("open-all-files".into());
    }
    fn pick_tree(&self) {
        self.calls.lock().unwrap().push("pick-tree".into());
    }
    fn persisted_tree_uris(&self) -> Vec<String> {
        self.grants.lock().unwrap().clone()
    }
    fn has_tree_grant(&self, uri: &str) -> bool {
        self.valid_grants.lock().unwrap().iter().any(|g| g == uri)
    }
    fn release_tree_grant(&self, uri: &str) -> bool {
        self.calls.lock().unwrap().push(format!("release:{uri}"));
        self.grants.lock().unwrap().retain(|g| g != uri);
        true
    }
    fn keyboard_show(&self) {
        self.calls.lock().unwrap().push("kb-show".into());
    }
    fn keyboard_hide(&self) {
        self.calls.lock().unwrap().push("kb-hide".into());
    }
    fn keyboard_commit_text(&self, text: &str) {
        self.calls.lock().unwrap().push(format!("kb-commit:{text}"));
    }
    fn clipboard_set_text(&self, text: &str) -> bool {
        *self.clipboard.lock().unwrap() = Some(text.to_owned());
        true
    }
    fn clipboard_get_text(&self) -> Option<String> {
        self.clipboard.lock().unwrap().clone()
    }
    fn share_file(&self, path: &str, mime: &str, title: &str) -> bool {
        self.calls
            .lock()
            .unwrap()
            .push(format!("share:{path}:{mime}:{title}"));
        true
    }
    fn open_file(&self, path: &str, mime: &str) -> bool {
        self.calls
            .lock()
            .unwrap()
            .push(format!("open:{path}:{mime}"));
        true
    }
}

#[test]
fn shell_access_states_and_revocation_events() {
    let events = Arc::new(EventBus::new());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_clone = Arc::clone(&seen);
    events.subscribe(Box::new(move |event| {
        seen_clone.lock().unwrap().push(event)
    }));

    let shell = Shell::new(FakeShell::default(), Arc::clone(&events));
    let state = shell.access_state();
    assert_eq!(state, AccessState::Denied);
    assert!(state.explanation().contains("denied"));

    shell
        .backend()
        .grants
        .lock()
        .unwrap()
        .push("content://tree/ok".into());
    shell
        .backend()
        .grants
        .lock()
        .unwrap()
        .push("content://tree/gone".into());
    shell
        .backend()
        .valid_grants
        .lock()
        .unwrap()
        .push("content://tree/ok".into());
    let state = shell.access_state();
    assert_eq!(
        state,
        AccessState::SafTreesOnly(vec!["content://tree/ok".into()])
    );
    assert_eq!(
        *seen.lock().unwrap(),
        vec![ShellEvent::TreeRevoked("content://tree/gone".into())]
    );

    assert!(shell.check_tree_grant("content://tree/ok"));
    assert!(!shell.check_tree_grant("content://tree/gone"));
    assert_eq!(seen.lock().unwrap().len(), 2);

    assert!(shell.release_tree_grant("content://tree/ok"));
    assert_eq!(
        seen.lock().unwrap().last(),
        Some(&ShellEvent::TreeRevoked("content://tree/ok".into()))
    );
    assert_eq!(shell.backend().grants.lock().unwrap().len(), 1);
}

#[test]
fn shell_all_files_short_circuits_and_forwards_actions() {
    let events = Arc::new(EventBus::new());
    let native = FakeShell {
        all_files: true,
        ..Default::default()
    };
    let shell = Shell::new(native, events);
    assert_eq!(shell.access_state(), AccessState::AllFilesGranted);
    assert!(shell.access_state().explanation().contains("granted"));
    shell.request_all_files_access();
    shell.request_tree_access();
    shell.keyboard_show();
    shell.keyboard_hide();
    shell.keyboard_commit_text("hello");
    assert!(shell.clipboard_set_text("copied"));
    assert_eq!(shell.clipboard_get_text(), Some("copied".into()));
    assert!(shell.share_file("/cache/shared/a.txt", "text/plain", "Share"));
    assert!(shell.open_file("/cache/shared/a.txt", "text/plain"));
    assert_eq!(
        *shell.backend().calls.lock().unwrap(),
        vec![
            "open-all-files",
            "pick-tree",
            "kb-show",
            "kb-hide",
            "kb-commit:hello",
            "share:/cache/shared/a.txt:text/plain:Share",
            "open:/cache/shared/a.txt:text/plain",
        ]
    );
}

#[test]
fn event_bus_isolates_panicking_listener_and_keeps_others() {
    let bus = EventBus::new();
    bus.subscribe(Box::new(|_| panic!("listener failure")));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_clone = Arc::clone(&seen);
    bus.subscribe(Box::new(move |event| {
        seen_clone.lock().unwrap().push(event)
    }));
    assert_eq!(bus.listener_count(), 2);
    bus.emit(ShellEvent::TextCommitted("abc".into()));
    bus.emit(ShellEvent::TreePicked("content://tree/1".into()));
    assert_eq!(
        *seen.lock().unwrap(),
        vec![
            ShellEvent::TextCommitted("abc".into()),
            ShellEvent::TreePicked("content://tree/1".into()),
        ]
    );
}

// ---------------------------------------------------------------------------
// JniBackend on a host without a JVM: typed failure, never a panic.
// ---------------------------------------------------------------------------

#[test]
fn jni_backend_without_vm_fails_gracefully() {
    let backend = JniBackend;
    assert_eq!(backend.volumes(), Err(FsError::Unsupported));
    assert_eq!(backend.saf_list_open("t", "d"), Err(FsError::Unsupported));
    assert_eq!(backend.saf_stat("t", "d"), Err(FsError::Unsupported));
    assert_eq!(
        backend.saf_open_fd("u", Mode::Read),
        Err(FsError::Unsupported)
    );
    assert!(backend.media_thumbnail("u", 32).is_none());
    assert!(!backend.all_files_access());
    assert_eq!(backend.persisted_tree_uris(), Vec::<String>::new());
    assert!(!backend.has_tree_grant("u"));
    assert!(backend.clipboard_get_text().is_none());
    backend.saf_list_close(1);
    backend.job_started(JobId(1), "t");
    backend.job_progress(JobId(1), 1, 2);
    backend.job_finished(JobId(1));
    backend.multicast_lock(true);
    let bridge = AndroidBridge::new(JniBackend);
    assert!(bridge.volumes().is_empty());
    assert!(bridge.stat("t", "d").is_err());
    let mut sink = CollectSink::default();
    assert!(
        bridge
            .list_children("t", "d", &mut sink, &CancelToken::new())
            .is_err()
    );
}

// ---------------------------------------------------------------------------
// rfa-mock fakes cover every rfa-api bridge trait
// ---------------------------------------------------------------------------

#[test]
fn rfa_mock_fakes_implement_all_bridge_traits() {
    let volumes: &dyn VolumeProvider = &FakeVolumeProvider::standard();
    assert_eq!(volumes.volumes().len(), 2);

    let saf: &dyn SafBridge = &FakeSafBridge::standard();
    let mut sink = CollectSink::default();
    saf.list_children("tree", "1k", &mut sink, &CancelToken::new())
        .unwrap();
    assert_eq!(sink.batches.iter().map(Vec::len).sum::<usize>(), 1_000);
    assert_eq!(sink.metas.len(), 1_000);
    assert_eq!(saf.stat("tree", "1k").unwrap().kind, Kind::Dir);
    assert_eq!(
        saf.open_fd("content://doc/1", Mode::Read).unwrap(),
        OwnedFd(1000)
    );
    assert!(
        saf.create("tree", "root", "new.txt", Kind::File)
            .unwrap()
            .contains("new.txt")
    );
    assert!(
        saf.rename("tree", "doc", "b.txt")
            .unwrap()
            .ends_with("b.txt")
    );
    saf.remove("tree", "doc").unwrap();

    let media: &dyn MediaBridge = &FakeMediaBridge::new();
    let thumb = media.thumbnail("content://media/1", 128).unwrap();
    assert_eq!((thumb.width(), thumb.height()), (2, 2));
    assert!(media.thumbnail("content://media/missing", 128).is_none());

    let jobs: &dyn JobHost = &FakeJobHost::new();
    jobs.job_started(JobId(1), "Copy");
    jobs.job_progress(JobId(1), 1, 2);
    jobs.job_finished(JobId(1));

    let platform: &dyn Platform = &FakePlatform::new();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_clone = Arc::clone(&hits);
    platform.on_low_memory(Box::new(move || {
        hits_clone.fetch_add(1, Ordering::SeqCst);
    }));
    platform.multicast_lock(true);
    platform.multicast_lock(false);
    let fake_platform = FakePlatform::new();
    fake_platform.on_low_memory(Box::new(|| {}));
    fake_platform.trigger_low_memory();
    assert_eq!(hits.load(Ordering::SeqCst), 0);

    let host = FakeJobHost::new();
    host.job_started(JobId(9), "Copy 20 files");
    host.job_progress(JobId(9), 5, 20);
    host.job_finished(JobId(9));
    assert!(matches!(host.events().last(), Some(JobHostEvent::Finished { id }) if *id == JobId(9)));
}
