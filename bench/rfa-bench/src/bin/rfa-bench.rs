//! Host benchmark harness for the RustyFiles core hot paths (no criterion dependency).
//!
//! Usage:
//!   rfa-bench [--label <name>] [--with-1m] [--out <file>]
//!
//! Emits one JSON document (schema `rfa-bench/1`, `kind: "host"`) on stdout (and optionally to
//! `--out`). Every numeric metric is lower-is-better; units are suffixes (`_ms`, `_bytes`).
//! This is a **host** measurement with the synthetic `rfa-mock` backend, never an Android result.

use std::fs;
use std::io::Write;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rfa_api::{
    CancelToken, Event, EventReceiver, FsBackend, GenerationId, SortDir, SortKey, SortSpec, TabId,
    event_channel,
};
use rfa_core::{ArenaSink, EntryArena, ListingPipeline, SnapshotCache, encode_snapshot};
use rfa_mock::MockFs;

fn recv_done(rx: &EventReceiver, generation: GenerationId) -> usize {
    let mut batches = 0usize;
    loop {
        match rx.recv_timeout(Duration::from_secs(120)).expect("event") {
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

fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 1000.0 * 1000.0).round() / 1000.0
}

struct Metrics(Vec<(String, f64)>);

impl Metrics {
    fn new() -> Self {
        Self(Vec::new())
    }
    fn push(&mut self, name: &str, value: f64) {
        assert!(value.is_finite(), "non-finite metric {name}");
        self.0.push((name.to_string(), value));
    }
}

fn bench_listing(
    fs: &Arc<dyn FsBackend>,
    location: rfa_api::Location,
    capacity: usize,
) -> (f64, usize) {
    let mut samples = Vec::new();
    let mut last_batches = 0;
    for run in 0..5 {
        let (tx, rx) = event_channel(capacity);
        let arena = Arc::new(RwLock::new(EntryArena::new()));
        let pipeline = ListingPipeline::new(Arc::clone(fs), tx, Arc::clone(&arena));
        let generation = GenerationId(run as u64 + 1);
        let start = Instant::now();
        pipeline.navigate(TabId(1), location.clone(), generation);
        last_batches = recv_done(&rx, generation);
        let elapsed = start.elapsed();
        pipeline.join_current();
        samples.push(elapsed);
    }
    (ms(median(samples)), last_batches)
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn main() {
    let mut label = format!("host-{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    let mut with_1m = false;
    let mut out_path: Option<String> = None;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--label" => {
                i += 1;
                label = args.get(i).expect("--label needs a value").clone();
            }
            "--with-1m" => with_1m = true,
            "--out" => {
                i += 1;
                out_path = Some(args.get(i).expect("--out needs a value").clone());
            }
            other => {
                eprintln!("unknown argument: {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }

    let mut m = Metrics::new();

    // --- Listing through the real pipeline (bounded channel + worker thread + ArenaSink). ---
    let mock = MockFs::new().with_batch_size(512);
    for (folder, capacity, key) in [
        ("1k", 1024usize, "list_1k_ms"),
        ("10k", 2048, "list_10k_ms"),
        ("100k", 4096, "list_100k_ms"),
    ] {
        let location = mock.folder(folder);
        let fs: Arc<dyn FsBackend> = Arc::new(MockFs::new().with_batch_size(512));
        let (median_ms, batches) = bench_listing(&fs, location, capacity);
        m.push(key, median_ms);
        eprintln!("bench listing {folder}: median={median_ms:.3} ms ({batches} batches, 5 runs)");
    }
    if with_1m {
        let location = mock.folder("1m");
        let fs: Arc<dyn FsBackend> = Arc::new(MockFs::new().with_batch_size(512));
        let (median_ms, batches) = bench_listing(&fs, location, 8192);
        m.push("list_1m_ms", median_ms);
        eprintln!("bench listing 1m: median={median_ms:.3} ms ({batches} batches, 5 runs)");
    }
    let fs: Arc<dyn FsBackend> = Arc::new(MockFs::new().with_batch_size(512));

    // --- Build a 100k arena for read/sort/snapshot benchmarks. ---
    let location = mock.folder("100k");
    let arena_handle = Arc::new(RwLock::new(EntryArena::new()));
    {
        let cancel = CancelToken::new();
        let mut sink = ArenaSink::without_events(Arc::clone(&arena_handle), cancel.clone());
        fs.list(&location, &mut sink, &cancel).unwrap();
        sink.finish();
        arena_handle.write().unwrap().shrink_to_fit();
    }
    m.push(
        "arena_heap_100k_bytes",
        arena_handle.read().unwrap().approx_heap_bytes() as f64,
    );

    // Full per-row read/iteration pass.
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
                checksum = checksum.wrapping_add(view.meta().size as usize);
            }
            samples.push(start.elapsed());
        }
        let value = ms(median(samples));
        m.push("arena_read_100k_ms", value);
        eprintln!(
            "bench read/iterate 100k permuted rows: median={value:.3} ms (checksum {checksum})"
        );
    }

    // Sorting the 100k permutation.
    let specs = [
        ("sort_100k_name_asc_ms", SortSpec::default()),
        (
            "sort_100k_name_desc_ms",
            SortSpec {
                key: SortKey::Name,
                dir: SortDir::Descending,
                dirs_first: true,
            },
        ),
        (
            "sort_100k_size_desc_ms",
            SortSpec {
                key: SortKey::Size,
                dir: SortDir::Descending,
                dirs_first: true,
            },
        ),
        (
            "sort_100k_type_asc_ms",
            SortSpec {
                key: SortKey::Type,
                dir: SortDir::Ascending,
                dirs_first: true,
            },
        ),
    ];
    for (key, spec) in specs {
        let mut samples = Vec::new();
        for _ in 0..5 {
            let start = Instant::now();
            arena_handle.write().unwrap().sort(&spec);
            samples.push(start.elapsed());
        }
        let value = ms(median(samples));
        m.push(key, value);
        eprintln!("bench {key}: median={value:.3} ms");
    }

    // Snapshot encode/save/load.
    {
        let dir = std::env::temp_dir().join(format!("rfa-bench-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cache = SnapshotCache::new(&dir, 64 * 1024 * 1024);
        let (encode_ms, encoded_len, save_ms) = {
            let guard = arena_handle.read().unwrap();
            let start = Instant::now();
            let encoded = encode_snapshot(&guard, &location).unwrap();
            let encode_ms = ms(start.elapsed());
            let len = encoded.len();
            drop(encoded);
            let start = Instant::now();
            let size = cache.save(&location, &guard).unwrap();
            assert_eq!(size, len as u64, "cache.save size must match encode size");
            (encode_ms, len, ms(start.elapsed()))
        };
        let start = Instant::now();
        let loaded = cache.load(&location).unwrap();
        let load_ms = ms(start.elapsed());
        let entries = loaded.len();
        let _ = cache.release_all();
        let _ = std::fs::remove_dir_all(&dir);

        m.push("snapshot_encode_100k_ms", encode_ms);
        m.push("snapshot_encode_100k_bytes", encoded_len as f64);
        m.push("snapshot_save_100k_ms", save_ms);
        m.push("snapshot_load_100k_ms", load_ms);
        eprintln!(
            "bench snapshot 100k: encode={encode_ms:.3} ms ({encoded_len} B), save={save_ms:.3} ms, load={load_ms:.3} ms ({entries} entries)"
        );
    }

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut json = String::new();
    json.push_str("{\n");
    json.push_str("  \"schema\": \"rfa-bench/1\",\n");
    json.push_str("  \"kind\": \"host\",\n");
    json.push_str(&format!("  \"timestamp_unix\": {timestamp},\n"));
    json.push_str("  \"device\": {\n");
    json.push_str(&format!("    \"label\": \"{}\",\n", json_escape(&label)));
    json.push_str(&format!(
        "    \"os\": \"{}\",\n",
        json_escape(std::env::consts::OS)
    ));
    json.push_str(&format!(
        "    \"arch\": \"{}\"\n",
        json_escape(std::env::consts::ARCH)
    ));
    json.push_str("  },\n");
    json.push_str("  \"backend\": \"rfa-mock\",\n");
    json.push_str("  \"metrics\": {\n");
    for (idx, (name, value)) in m.0.iter().enumerate() {
        let comma = if idx + 1 == m.0.len() { "" } else { "," };
        json.push_str(&format!("    \"{name}\": {value}{comma}\n"));
    }
    json.push_str("  }\n");
    json.push_str("}\n");

    print!("{json}");
    let _ = std::io::stdout().flush();
    if let Some(path) = out_path {
        fs::write(&path, &json).expect("write --out");
    }
}
