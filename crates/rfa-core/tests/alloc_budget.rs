//! Heap-budget and zero-allocation read-path proof with a counting allocator.
//!
//! This integration test is a separate crate from `rfa-core`; the library
//! itself is `#![forbid(unsafe_code)]`. A `GlobalAlloc` implementation
//! inherently requires `unsafe impl`/`unsafe fn`, so the tiny counting wrapper
//! lives only here, with `SAFETY` comments, and is not compiled into the
//! library.

#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

use rfa_api::{CancelToken, EntryId, FsBackend, SortSpec};
use rfa_core::{ArenaSink, EntryArena};
use rfa_mock::MockFs;

struct CountingAlloc;

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn add_current(delta: usize) {
    let now = CURRENT.fetch_add(delta, Ordering::SeqCst) + delta;
    PEAK.fetch_max(now, Ordering::SeqCst);
}

fn sub_current(delta: usize) {
    CURRENT.fetch_sub(delta, Ordering::SeqCst);
}

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: forwarding the same layout to the system allocator.
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            add_current(layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: forwarding the same layout to the system allocator.
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            add_current(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr`/`layout` came from the system allocator above.
        unsafe { System.dealloc(ptr, layout) };
        sub_current(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: `ptr`/`layout` came from the system allocator above.
        let new_ptr = unsafe { System.realloc(ptr, layout, new_size) };
        if !new_ptr.is_null() {
            if new_size >= layout.size() {
                add_current(new_size - layout.size());
            } else {
                sub_current(layout.size() - new_size);
            }
        }
        new_ptr
    }
}

#[global_allocator]
static ALLOCATOR: CountingAlloc = CountingAlloc;

/// One test in this binary so the global counters are not disturbed by
/// parallel tests.
#[test]
fn heap_budget_100k_and_zero_allocation_read_iteration() {
    let fs = MockFs::new().with_batch_size(512);
    let location = fs.folder("100k");

    let arena_handle = Arc::new(RwLock::new(EntryArena::new()));
    let baseline = CURRENT.load(Ordering::SeqCst);
    let peak_baseline = PEAK.load(Ordering::SeqCst);
    {
        let cancel = CancelToken::new();
        let mut sink = ArenaSink::without_events(Arc::clone(&arena_handle), cancel.clone());
        fs.list(&location, &mut sink, &cancel).expect("list 100k");
        sink.finish();
        assert_eq!(sink.entries(), 100_000);
    }
    // Allocator is counting live bytes; mock scratch buffers are freed by now.
    let live_before_shrink = CURRENT.load(Ordering::SeqCst) - baseline;
    let peak_during = PEAK.load(Ordering::SeqCst) - peak_baseline;
    {
        let mut guard = arena_handle.write().unwrap();
        guard.shrink_to_fit();
    }
    let live_after_shrink = CURRENT.load(Ordering::SeqCst) - baseline;
    let arena = arena_handle.read().unwrap();
    assert_eq!(arena.len(), 100_000);
    assert!(arena.iter().all(|view| view.has_meta()));
    let reported = arena.approx_heap_bytes();
    println!(
        "ALLOC 100k: live_after_shrink={live_after_shrink} bytes ({:.2} MiB), live_before_shrink={live_before_shrink} bytes ({:.2} MiB), peak_during_listing={peak_during} bytes ({:.2} MiB), arena_approx={reported} bytes",
        live_after_shrink as f64 / 1_048_576.0,
        live_before_shrink as f64 / 1_048_576.0,
        peak_during as f64 / 1_048_576.0,
    );
    // Acceptance budget: at most about 6 MB steady-state heap for 100k entries.
    assert!(
        live_after_shrink <= 6_000_000,
        "100k arena heap {live_after_shrink} bytes exceeds 6 MB"
    );
    assert!(
        live_after_shrink <= 6 * 1024 * 1024,
        "100k arena heap {live_after_shrink} bytes exceeds 6 MiB"
    );
    assert!(reported <= 6_000_000, "approx_heap_bytes {reported}");

    // Zero allocation per row on the read/iteration path.
    let before_reads = CURRENT.load(Ordering::SeqCst);
    let mut checksum = 0usize;
    for view in arena.iter() {
        checksum = checksum.wrapping_add(view.name().len());
        checksum ^= view.kind() as usize;
        checksum = checksum.wrapping_add(view.extension().len());
        checksum = checksum.wrapping_add(view.id().0 as usize);
        let meta = view.meta();
        checksum = checksum.wrapping_add(meta.size as usize);
        checksum = checksum.wrapping_add(meta.modified_ms as usize);
        checksum = checksum.wrapping_add(meta.created_ms as usize);
        checksum = checksum.wrapping_add(meta.attributes as usize);
        checksum = checksum.wrapping_add(meta.mime.map_or(0, |m| m.len()));
    }
    for view in arena.iter_permuted() {
        checksum = checksum.wrapping_add(view.name().len());
        checksum = checksum.wrapping_add(view.size() as usize);
    }
    for index in 0..arena.len() as u32 {
        let view = arena.get(EntryId(index)).expect("entry");
        checksum = checksum.wrapping_add(view.name().as_bytes()[0] as usize);
    }
    let after_reads = CURRENT.load(Ordering::SeqCst);
    println!(
        "ALLOC read/iteration: allocated={} bytes (checksum {})",
        after_reads.saturating_sub(before_reads),
        black_box(checksum)
    );
    assert_eq!(
        after_reads,
        before_reads,
        "read/iteration path allocated {} bytes",
        after_reads.saturating_sub(before_reads)
    );

    // Sorting may allocate one scratch buffer for the algorithm; record it.
    drop(arena);
    let before_sort = CURRENT.load(Ordering::SeqCst);
    {
        let mut guard = arena_handle.write().unwrap();
        guard.sort(&SortSpec::default());
    }
    let sort_allocated = CURRENT.load(Ordering::SeqCst).saturating_sub(before_sort);
    println!("ALLOC sort (one 100k natural sort): {sort_allocated} bytes");
}
