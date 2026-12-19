//! Host benchmark for the S2 virtual-list spike.
//!
//! Everything printed here is a **host** measurement (Windows host CPU, host
//! allocator, no Slint renderer): it validates the arena layout, allocation
//! counts and `row_data` cost. It is NOT an Android device measurement.

use std::alloc::{GlobalAlloc, Layout, System};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rfa_mock::{FOLDER_100K, FOLDER_10K, FOLDER_1K, MockFs};
use s2_virtual_list::arena::list_reserved;
use s2_virtual_list::ArenaModel;
use slint::Model;

struct CountingAlloc;

static TRACKING: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

// SAFETY: forwards every allocation to the system allocator unchanged; the
// counters are relaxed atomics touched only around single-threaded phases.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(new_size, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOC: CountingAlloc = CountingAlloc;

fn tracked<T>(f: impl FnOnce() -> T) -> (T, usize, usize) {
    ALLOCS.store(0, Ordering::SeqCst);
    ALLOC_BYTES.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
    let out = f();
    TRACKING.store(false, Ordering::SeqCst);
    (
        out,
        ALLOCS.load(Ordering::SeqCst),
        ALLOC_BYTES.load(Ordering::SeqCst),
    )
}

fn percentile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * q).round() as usize;
    sorted[idx]
}

fn main() {
    let fs = MockFs::new();

    println!("== S2 host bench (HOST CPU, not Android) ==");
    println!("arena fixed bytes/row: {}", s2_virtual_list::arena::EntryArena::fixed_bytes_per_row());

    for (folder, rows, name_reserve) in [
        (FOLDER_1K, 1_000usize, 30_000usize),
        (FOLDER_10K, 10_000, 300_000),
        (FOLDER_100K, 100_000, 2_600_000),
    ] {
        let location = fs.folder(folder);
        let mut times = Vec::new();
        let mut last = None;
        for _ in 0..5 {
            let (res, allocs, bytes) = tracked(|| list_reserved(&fs, &location, rows, name_reserve));
            let listed = res.expect("mock listing failed");
            times.push(listed.elapsed.as_secs_f64() * 1000.0);
            last = Some((listed, allocs, bytes));
        }
        times.sort_by(|a, b| a.total_cmp(b));
        let (listed, allocs, bytes) = last.unwrap();
        assert_eq!(listed.arena.len(), rows);
        assert_eq!(listed.arena.pending_meta(), 0);
        println!(
            "list {folder}: rows={} median={:.2}ms (min={:.2} max={:.2}) allocs={} alloc_bytes={} arena_heap={}B used={}B ({:.1} B/row) names={}B",
            rows,
            times[2],
            times[0],
            times[4],
            allocs,
            bytes,
            listed.arena.heap_bytes(),
            listed.arena.used_bytes(),
            listed.arena.heap_bytes() as f64 / rows as f64,
            listed.arena.name_bytes(),
        );
        if folder == FOLDER_100K {
            bench_scroll(listed.arena);
        }
    }
}

fn bench_scroll(arena: s2_virtual_list::arena::EntryArena) {
    let model = Rc::new(ArenaModel::new(arena));
    let n = model.row_count();
    let viewport = 30usize;
    let steps = 2_000usize;

    // Warm-up pass.
    for i in 0..viewport {
        let _ = model.row_data(i);
    }

    let mut latencies_ms = Vec::with_capacity(steps);
    let mut allocs_per_step = Vec::with_capacity(steps);
    let mut bytes_per_step = Vec::with_capacity(steps);
    let mut max_scroll = n - viewport;
    for step in 0..steps {
        // Simulate one viewport refill per scroll step (pattern of ListView).
        let top = (step * 41) % (max_scroll + 1);
        let ((fetched, _), allocs, bytes) = tracked(|| {
            let mut fetched = 0usize;
            for row in top..top + viewport {
                let data = model.row_data(row);
                assert!(data.is_some());
                fetched += 1;
            }
            (fetched, ())
        });
        let started = Instant::now();
        // Second pass measures latency without the allocator counter hot path.
        let mut sum = 0usize;
        for row in top..top + viewport {
            let data = model.row_data(row).unwrap();
            sum += data.name.len() + data.detail.len();
        }
        latencies_ms.push(started.elapsed().as_secs_f64() * 1000.0);
        allocs_per_step.push(allocs);
        bytes_per_step.push(bytes);
        assert_eq!(fetched, viewport);
        assert!(sum > 0);
    }
    max_scroll = 0;
    latencies_ms.sort_by(|a, b| a.total_cmp(b));
    allocs_per_step.sort_unstable();
    bytes_per_step.sort_unstable();
    let mean_lat = latencies_ms.iter().sum::<f64>() / latencies_ms.len() as f64;
    println!(
        "scroll-model: rows={} viewport={} steps={} per-step(all {vp} row_data) p50={:.4}ms p95={:.4}ms mean={:.4}ms allocs/step p50={} p95={} bytes/step p50={} p95={} (host CPU only; no rendering)",
        n,
        viewport,
        steps,
        percentile(&latencies_ms, 0.5),
        percentile(&latencies_ms, 0.95),
        mean_lat,
        allocs_per_step[allocs_per_step.len() / 2],
        percentile(&allocs_per_step.iter().map(|v| *v as f64).collect::<Vec<_>>(), 0.95),
        bytes_per_step[bytes_per_step.len() / 2],
        percentile(&bytes_per_step.iter().map(|v| *v as f64).collect::<Vec<_>>(), 0.95),
        vp = viewport,
    );
    let _ = Duration::ZERO;
}
