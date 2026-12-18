//! Snapshot format, round-trip (save, reopen, rescan), LRU bound and low-memory
//! release tests.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use rfa_api::{
    CancelToken, Event, EventReceiver, FsBackend, GenerationId, Location, SortSpec, TabId,
    event_channel,
};
use rfa_core::{
    ArenaSink, EntryArena, ListingPipeline, LowMemoryHub, ReleasableCache, SNAPSHOT_HEADER_SIZE,
    SNAPSHOT_MAGIC, SnapshotCache, SnapshotError, decode_snapshot, encode_snapshot,
};
use rfa_mock::{FakePlatform, MockFs};

static DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new() -> Self {
        let id = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("rfa-core-test-{}-{}", std::process::id(), id));
        let _ = std::fs::remove_dir_all(&path);
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn collect_listing(fs: &MockFs, location: &Location) -> EntryArena {
    let arena = Arc::new(RwLock::new(EntryArena::new()));
    let cancel = CancelToken::new();
    let mut sink = ArenaSink::without_events(Arc::clone(&arena), cancel.clone());
    fs.list(location, &mut sink, &cancel).unwrap();
    sink.finish();
    let mut guard = arena.write().unwrap();
    guard.shrink_to_fit();
    std::mem::take(&mut *guard)
}

fn assert_arenas_equal(a: &EntryArena, b: &EntryArena) {
    assert_eq!(a.len(), b.len());
    // Both may have different permutations only if sorted differently; compare
    // the full logical entries plus permutation.
    for i in 0..a.len() as u32 {
        let va = a.view(i);
        let vb = b.view(i);
        assert_eq!(va.name(), vb.name(), "name at {i}");
        assert_eq!(va.kind(), vb.kind(), "kind at {i}");
        assert_eq!(va.is_lossy_name(), vb.is_lossy_name());
        assert_eq!(va.has_meta(), vb.has_meta());
        assert_eq!(va.extension(), vb.extension());
        assert_eq!(va.meta(), vb.meta(), "meta at {i}");
    }
    assert_eq!(a.perm(), b.perm());
}

fn recv_until_done(rx: &EventReceiver, generation: GenerationId) -> Vec<Event> {
    let mut events = Vec::new();
    loop {
        let event = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("event before timeout");
        let done = matches!(
            &event,
            Event::ListingDone { generation: g, .. } if *g == generation
        );
        events.push(event);
        if done {
            return events;
        }
    }
}

#[test]
fn snapshot_roundtrip_save_reopen_rescan_and_mmap_layout() {
    let temp = TempDir::new();
    let fs = MockFs::new().with_batch_size(512);
    let location = fs.folder("1k");
    let mut arena = collect_listing(&fs, &location);
    arena.sort(&SortSpec::default());
    let expected_perm = arena.perm().to_vec();

    let cache = SnapshotCache::new(&temp.path, 16 * 1024 * 1024);
    let size = cache.save(&location, &arena).unwrap();
    assert!(size > 0);
    assert_eq!(cache.cached_bytes(), size);
    assert_eq!(cache.cached_count(), 1);
    let file = temp.path.join(format!("snap-{:04x}-", location.backend.0));
    let entries: Vec<PathBuf> = std::fs::read_dir(&temp.path)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(entries.len(), 1);
    assert!(
        entries[0]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with(".rfsnap")
    );
    let _ = file;

    let bytes = std::fs::read(&entries[0]).unwrap();
    assert_eq!(&bytes[..8], &SNAPSHOT_MAGIC);
    assert!(bytes.len() > SNAPSHOT_HEADER_SIZE);
    // Every section offset in the header is 8-byte aligned (mmap/zero-copy friendly).
    for slot in 0..10 {
        let off = u64::from_le_bytes(bytes[48 + slot * 8..48 + slot * 8 + 8].try_into().unwrap());
        assert_eq!(off % 8, 0, "section {slot} alignment");
        assert!(off >= SNAPSHOT_HEADER_SIZE as u64);
        assert!(off <= bytes.len() as u64);
    }
    // Decoding the raw byte slice (what a future read-only mmap wrapper passes).
    let decoded = decode_snapshot(&bytes, &location).unwrap();
    assert_arenas_equal(&arena, &decoded);
    assert_eq!(decoded.perm(), &expected_perm[..]);

    // Decode validation errors.
    let other = fs.root();
    assert_eq!(
        decode_snapshot(&bytes, &other).unwrap_err(),
        SnapshotError::LocationMismatch
    );
    let mut corrupt = bytes.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 0xFF;
    assert_eq!(
        decode_snapshot(&corrupt, &location).unwrap_err(),
        SnapshotError::ChecksumMismatch
    );
    assert_eq!(
        decode_snapshot(&bytes[..SNAPSHOT_HEADER_SIZE - 1], &location).unwrap_err(),
        SnapshotError::Truncated
    );
    let mut bad_magic = bytes.clone();
    bad_magic[0] = b'X';
    assert_eq!(
        decode_snapshot(&bad_magic, &location).unwrap_err(),
        SnapshotError::InvalidMagic
    );

    // Reopen: a fresh cache instance (new process equivalent) loads from disk.
    let reopened = SnapshotCache::new(&temp.path, 16 * 1024 * 1024);
    let loaded = reopened.load(&location).expect("reopened snapshot");
    assert_arenas_equal(&arena, &loaded);
    assert!(reopened.cached_bytes() >= size);
    // Missing location yields None.
    assert!(reopened.load(&other).is_none());

    // Rescan the backend through the pipeline and compare with the snapshot.
    let (tx, rx) = event_channel(1024);
    let live = Arc::new(RwLock::new(EntryArena::new()));
    let pipeline = ListingPipeline::new(Arc::new(fs.clone()), tx, Arc::clone(&live));
    let generation = GenerationId(5);
    pipeline.navigate(TabId(1), location.clone(), generation);
    let events = recv_until_done(&rx, generation);
    assert!(matches!(
        events.last(),
        Some(Event::ListingDone {
            generation: g,
            cancelled: false,
            ..
        }) if *g == generation
    ));
    pipeline.join_current();
    let rescan = std::mem::take(&mut *live.write().unwrap());
    assert_eq!(rescan.len(), loaded.len());
    for (i, view) in rescan.iter().enumerate() {
        let cached = loaded.view(i as u32);
        assert_eq!(view.name(), cached.name());
        assert_eq!(view.kind(), cached.kind());
        assert_eq!(view.meta(), cached.meta());
    }

    // Pipeline snapshot first-paint then rescan with the next generation.
    let (tx2, rx2) = event_channel(1024);
    let live2 = Arc::new(RwLock::new(EntryArena::new()));
    let pipeline2 = ListingPipeline::new(Arc::new(fs.clone()), tx2, Arc::clone(&live2));
    let preview_gen = GenerationId(10);
    assert!(pipeline2.show_snapshot(TabId(2), &location, preview_gen, &reopened));
    let preview_events = recv_until_done(&rx2, preview_gen);
    assert!(matches!(
        &preview_events[0],
        Event::ListingBatch {
            tab: TabId(2),
            generation: g,
            range,
        } if *g == preview_gen && range.start == 0 && range.end == 1000
    ));
    assert!(matches!(
        preview_events.last(),
        Some(Event::ListingDone {
            generation: g,
            cancelled: false,
            ..
        }) if *g == preview_gen
    ));
    assert_eq!(live2.read().unwrap().len(), 1000);
    assert!(live2.read().unwrap().iter().all(|v| v.has_meta()));
    // Unknown location has no snapshot.
    assert!(!pipeline2.show_snapshot(TabId(2), &other, GenerationId(11), &reopened));
    // Rescan after preview.
    let rescan_gen = GenerationId(12);
    pipeline2.navigate(TabId(2), location, rescan_gen);
    recv_until_done(&rx2, rescan_gen);
    pipeline2.join_current();
    assert_eq!(live2.read().unwrap().len(), 1000);
}

#[test]
fn snapshot_handles_lossy_names_unicode_and_extreme_metadata() {
    let temp = TempDir::new();
    let location = Location::new(rfa_api::BackendId(3), "/weird");
    let mut arena = EntryArena::new();
    let names = [
        "Résumé – 日本語の資料 – Ελληνικά – Отчёт.pdf",
        "照片 假期 2024 — Ελλάδα.jpg",
        "ملف مهم.txt",
        "한국어 문서.docx",
        "café-naïve-e\u{0301}.txt",
        "Zürich Reise.png",
        "file10.tar.gz",
    ];
    for (i, name) in names.iter().enumerate() {
        let id = arena.push_str(
            name,
            if i % 2 == 0 {
                rfa_api::Kind::Dir
            } else {
                rfa_api::Kind::File
            },
        );
        arena.set_meta(
            id,
            &rfa_api::Meta {
                kind: arena.view(id).kind(),
                size: if i == 0 { u64::MAX } else { i as u64 * 1000 },
                modified_ms: if i == 1 {
                    i64::MAX
                } else {
                    1_700_000_000_000 + i as i64
                },
                created_ms: if i == 2 { i64::MIN } else { -42 },
                attributes: if i == 3 { 0xDEAD_BEEF } else { i as u32 & 0x3F },
                mime: rfa_api::SmallText::new("image/jpeg"),
            },
        );
    }
    #[cfg(unix)]
    {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let bad = OsStr::from_bytes(b"bad\xFFname.txt");
        let id = arena.push_raw(bad, rfa_api::Kind::File);
        arena.set_meta(
            id,
            &rfa_api::Meta {
                kind: rfa_api::Kind::File,
                size: 1,
                modified_ms: 0,
                created_ms: 0,
                attributes: 0,
                mime: None,
            },
        );
    }
    arena.sort(&SortSpec::default());
    let cache = SnapshotCache::new(&temp.path, 1024 * 1024);
    assert!(cache.save(&location, &arena).unwrap() > 0);
    let loaded = cache.load(&location).unwrap();
    assert_arenas_equal(&arena, &loaded);
    assert!(encode_snapshot(&arena, &location).is_ok());
}

#[test]
fn snapshot_cache_evicts_lru_and_respects_byte_bound() {
    let temp = TempDir::new();
    let fs = MockFs::new();
    let root = fs.root();
    let one_k = fs.folder("1k");
    let root_arena = collect_listing(&fs, &root);
    let one_k_arena = collect_listing(&fs, &one_k);
    let root_size = encode_snapshot(&root_arena, &root).unwrap().len() as u64;
    let one_k_size = encode_snapshot(&one_k_arena, &one_k).unwrap().len() as u64;
    let root_copy = Location::new(rfa_mock::MOCK_BACKEND_ID, "/root-copy");
    let max = root_size + one_k_size;
    let cache = SnapshotCache::new(&temp.path, max);

    assert_eq!(cache.save(&root, &root_arena).unwrap(), root_size);
    assert_eq!(cache.save(&one_k, &one_k_arena).unwrap(), one_k_size);
    assert_eq!(cache.cached_count(), 2);
    assert_eq!(cache.cached_bytes(), max);

    // Loading root makes it most recently used. Saving a second root-sized
    // snapshot overflows the bound by root_size, so the least-recently-used
    // entry (1k) is evicted.
    assert!(cache.load(&root).is_some());
    assert_eq!(cache.save(&root_copy, &root_arena).unwrap(), root_size);
    assert_eq!(cache.cached_count(), 2);
    assert_eq!(cache.cached_bytes(), root_size * 2);
    assert!(cache.cached_bytes() <= cache.max_bytes());
    assert!(cache.load(&one_k).is_none());
    assert!(cache.load(&root).is_some());
    assert!(cache.load(&root_copy).is_some());

    // A snapshot larger than the whole cache is not kept.
    let tiny = SnapshotCache::new(temp.path.join("tiny"), 100);
    assert_eq!(tiny.save(&root, &root_arena).unwrap(), 0);
    assert_eq!(tiny.cached_bytes(), 0);
    assert_eq!(tiny.cached_count(), 0);
}

#[test]
fn low_memory_event_and_engine_command_release_snapshot_cache() {
    let temp = TempDir::new();
    let fs = MockFs::new();
    let location = fs.folder("1k");
    let arena = collect_listing(&fs, &location);
    let cache = Arc::new(SnapshotCache::new(&temp.path, 8 * 1024 * 1024));
    let size = cache.save(&location, &arena).unwrap();
    assert!(size > 0);
    let files_before: Vec<PathBuf> = std::fs::read_dir(&temp.path)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(files_before.len(), 1);

    let hub = Arc::new(LowMemoryHub::new());
    hub.register(Arc::clone(&cache) as Arc<dyn ReleasableCache>);
    let platform = FakePlatform::new();
    hub.attach_platform(&platform);
    assert_eq!(platform.low_memory_callback_count(), 1);
    assert_eq!(hub.total_cached_bytes() as u64, size);

    // Android low-memory callback path.
    platform.trigger_low_memory();
    assert_eq!(cache.cached_bytes(), 0);
    assert_eq!(cache.cached_count(), 0);
    assert!(std::fs::read_dir(&temp.path).unwrap().next().is_none());
    assert!(cache.load(&location).is_none());
    assert_eq!(hub.release_count(), 1);
    assert_eq!(hub.released_bytes(), size);
    assert_eq!(hub.total_cached_bytes(), 0);

    // Engine Command::LowMemory path calls release_all directly.
    let size2 = cache.save(&location, &arena).unwrap();
    assert!(size2 > 0);
    let released = hub.release_all();
    assert_eq!(released as u64, size2);
    assert_eq!(cache.cached_bytes(), 0);
    assert_eq!(hub.release_count(), 2);
    assert!(std::fs::read_dir(&temp.path).unwrap().next().is_none());
}
