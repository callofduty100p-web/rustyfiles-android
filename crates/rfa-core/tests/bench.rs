//! Host benchmark suite (no external bench framework / criterion dependency).
//! Run with:
//! `cargo test --release -p rfa-core --test bench -- --ignored --nocapture`

use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use rfa_api::{
    CancelToken, Event, EventReceiver, FsBackend, GenerationId, SortDir, SortKey, SortSpec, TabId,
    event_channel,
};
use rfa_core::{ArenaSink, EntryArena, ListingPipeline, SnapshotCache, encode_snapshot};
use rfa_mock::MockFs;

fn recv_done(rx: &EventReceiver, generation: GenerationId) -> usize {
    let mut batches = 0usize;
    loop {
        match rx.recv_timeout(Duration::from_secs(60)).expect("event") {
            Event::ListingBatch { generation: g, .. } if g == generation => batches += 1,
            Event::ListingDone { generation: g, .. } if g == generation => return batches,
            _ => {}
        }
    }
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    samples[samples.len() / 2]
}

#[test]
#[ignore = "benchmark; run in release with --ignored --nocapture"]
fn bench_core_hot_paths() {
    let mock = MockFs::new().with_batch_size(512);
    let folder_1k = mock.folder("1k");
    let folder_100k = mock.folder("100k");
    let fs: Arc<dyn FsBackend> = Arc::new(mock);

    // Listing 1k and 100k through the real pipeline (bounded channel + thread).
    for (folder, location, capacity) in [
        ("1k", folder_1k, 1024usize),
        ("100k", folder_100k.clone(), 4096),
    ] {
        let mut samples = Vec::new();
        let mut last_batches = 0;
        for run in 0..5 {
            let (tx, rx) = event_channel(capacity);
            let arena = Arc::new(RwLock::new(EntryArena::new()));
            let pipeline = ListingPipeline::new(Arc::clone(&fs), tx, Arc::clone(&arena));
            let generation = GenerationId(run as u64 + 1);
            let start = Instant::now();
            pipeline.navigate(TabId(1), location.clone(), generation);
            last_batches = recv_done(&rx, generation);
            let elapsed = start.elapsed();
            pipeline.join_current();
            samples.push(elapsed);
        }
        println!(
            "bench listing {folder}: median={:?} ({} batches, 5 runs)",
            median(samples),
            last_batches
        );
    }

    // Build a 100k arena for read/sort/snapshot benchmarks.
    let location = folder_100k;
    let arena_handle = Arc::new(RwLock::new(EntryArena::new()));
    {
        let cancel = CancelToken::new();
        let mut sink = ArenaSink::without_events(Arc::clone(&arena_handle), cancel.clone());
        fs.list(&location, &mut sink, &cancel).unwrap();
        sink.finish();
        let mut guard = arena_handle.write().unwrap();
        guard.shrink_to_fit();
    }

    // Full per-row read/iteration pass (zero allocations).
    {
        let guard = arena_handle.read().unwrap();
        let mut samples = Vec::new();
        let mut checksum = 0usize;
        for _ in 0..7 {
            let start = Instant::now();
            for view in guard.iter_permuted() {
                checksum = checksum
                    .wrapping_add(view.name().len())
                    .wrapping_add(view.extension().len());
                let meta = view.meta();
                checksum = checksum.wrapping_add(meta.size as usize);
            }
            samples.push(start.elapsed());
        }
        println!(
            "bench read/iterate 100k permuted rows: median={:?} (checksum {checksum})",
            median(samples)
        );
    }

    // Sorting the 100k permutation for several specs.
    let specs = [
        ("name asc dirs-first", SortSpec::default()),
        (
            "name desc dirs-first",
            SortSpec {
                key: SortKey::Name,
                dir: SortDir::Descending,
                dirs_first: true,
            },
        ),
        (
            "size desc dirs-first",
            SortSpec {
                key: SortKey::Size,
                dir: SortDir::Descending,
                dirs_first: true,
            },
        ),
        (
            "type asc dirs-first",
            SortSpec {
                key: SortKey::Type,
                dir: SortDir::Ascending,
                dirs_first: true,
            },
        ),
    ];
    for (label, spec) in specs {
        let mut samples = Vec::new();
        for _ in 0..5 {
            let start = Instant::now();
            arena_handle.write().unwrap().sort(&spec);
            samples.push(start.elapsed());
        }
        println!("bench sort 100k {label}: median={:?}", median(samples));
    }

    // Snapshot encode/save/load for the 100k arena.
    {
        let guard = arena_handle.read().unwrap();
        let start = Instant::now();
        let encoded = encode_snapshot(&guard, &location).unwrap();
        println!(
            "bench snapshot encode 100k: {:?} ({} bytes, {:.2} MiB)",
            start.elapsed(),
            encoded.len(),
            encoded.len() as f64 / 1_048_576.0
        );
        drop(encoded);
        let dir = std::env::temp_dir().join(format!("rfa-core-bench-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = SnapshotCache::new(&dir, 64 * 1024 * 1024);
        let start = Instant::now();
        let size = cache.save(&location, &guard).unwrap();
        println!(
            "bench snapshot save 100k: {:?} ({size} bytes)",
            start.elapsed()
        );
        drop(guard);
        let start = Instant::now();
        let loaded = cache.load(&location).unwrap();
        println!(
            "bench snapshot load 100k (fresh decode into arena): {:?} ({} entries)",
            start.elapsed(),
            loaded.len()
        );
        let _ = cache.release_all();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
