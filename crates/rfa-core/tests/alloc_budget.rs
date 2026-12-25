//! Heap-budget and zero-allocation read-path proof.
//!
//! The library itself is `#![forbid(unsafe_code)]`. This test uses a test-only
//! `TrackingAlloc` global allocator defined here (which is only compiled into
//! this test binary, not the library crate) to track allocations.

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

use rfa_api::{CancelToken, EntryId, FsBackend, SortSpec};
use rfa_core::{ArenaSink, EntryArena};
use rfa_mock::MockFs;

struct TrackingAlloc;

static TOTAL_ALLOCS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for TrackingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        TOTAL_ALLOCS.fetch_add(1, Ordering::SeqCst);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: TrackingAlloc = TrackingAlloc;

fn allocation_count() -> usize {
    TOTAL_ALLOCS.load(Ordering::SeqCst)
}

/// One test in this binary so the global counters are not disturbed by
/// parallel tests.
#[test]
fn heap_budget_100k_and_zero_allocation_read_iteration() {
    let mock = MockFs::new().with_batch_size(512);
    let folder_100k = mock.folder("100k");
    let fs: Arc<dyn FsBackend> = Arc::new(mock);

    let arena_handle = Arc::new(RwLock::new(EntryArena::new()));

    {
        let cancel = CancelToken::new();
        let mut sink = ArenaSink::without_events(Arc::clone(&arena_handle), cancel.clone());
        fs.list(&folder_100k, &mut sink, &cancel)
            .expect("list 100k");
        sink.finish();
        assert_eq!(sink.entries(), 100_000);
    }

    {
        let mut guard = arena_handle.write().unwrap();
        guard.shrink_to_fit();
    }
    let arena = arena_handle.read().unwrap();
    assert_eq!(arena.len(), 100_000);
    assert!(arena.iter().all(|view| view.has_meta()));
    let reported = arena.approx_heap_bytes();

    println!(
        "ALLOC 100k: arena_approx={reported} bytes ({:.2} MiB)",
        reported as f64 / 1_048_576.0
    );

    // Acceptance budget: at most about 6 MB steady-state heap for 100k entries.
    assert!(
        reported <= 6_000_000,
        "100k arena heap {reported} bytes exceeds 6 MB"
    );
    assert!(
        reported <= 6 * 1024 * 1024,
        "100k arena heap {reported} bytes exceeds 6 MiB"
    );

    // Zero allocation per row on the read/iteration path.
    let before = allocation_count();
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
    let allocs = allocation_count().saturating_sub(before);
    println!(
        "ALLOC read/iteration: tracker reported {allocs} allocations (checksum {})",
        black_box(checksum)
    );
    assert_eq!(
        allocs, 0,
        "read/iteration path allocated {allocs} times (tracked via TrackingAlloc)"
    );

    // Sorting may allocate one scratch buffer for the algorithm; record it.
    drop(arena);
    let before = allocation_count();
    {
        let mut guard = arena_handle.write().unwrap();
        guard.sort(&SortSpec::default());
    }
    let sort_allocs = allocation_count().saturating_sub(before);
    println!("ALLOC sort (one 100k natural sort): {sort_allocs} allocations");
}
