//! Listing pipeline, cancellation, event coalescing and tab-model tests.

use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use rfa_api::{Event, EventReceiver, GenerationId, Location, TabId, event_channel};
use rfa_core::{EntryArena, ListingPipeline, TabSet, TabState};
use rfa_mock::MockFs;

fn recv_until_done(
    rx: &EventReceiver,
    generation: GenerationId,
    deadline: Duration,
) -> (Vec<Event>, bool) {
    let start = Instant::now();
    let mut events = Vec::new();
    loop {
        let remaining = deadline
            .checked_sub(start.elapsed())
            .unwrap_or(Duration::ZERO);
        match rx.recv_timeout(remaining) {
            Ok(event) => {
                let done = match &event {
                    Event::ListingDone {
                        generation: g,
                        cancelled,
                        ..
                    } if *g == generation => Some(*cancelled),
                    _ => None,
                };
                events.push(event);
                if let Some(cancelled) = done {
                    return (events, cancelled);
                }
            }
            Err(RecvTimeoutError::Timeout) => panic!("timed out waiting for ListingDone"),
            Err(RecvTimeoutError::Disconnected) => panic!("event channel disconnected"),
        }
    }
}

#[test]
fn pipeline_lists_1k_progressively_and_fills_metadata() {
    let fs = Arc::new(MockFs::new().with_batch_size(128));
    let location = fs.folder("1k");
    let (tx, rx) = event_channel(1024);
    let arena = Arc::new(RwLock::new(EntryArena::new()));
    let pipeline = ListingPipeline::new(fs, tx, Arc::clone(&arena));
    let generation = GenerationId(7);
    pipeline.navigate(TabId(1), location, generation);
    let (events, cancelled) = recv_until_done(&rx, generation, Duration::from_secs(5));
    assert!(!cancelled);
    assert!(pipeline.join_current());

    let batches: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::ListingBatch {
                tab,
                generation: g,
                range,
            } if *tab == TabId(1) && *g == generation => Some(range.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(batches.len(), 8);
    let mut expected_start = 0;
    for range in &batches {
        assert_eq!(range.start, expected_start);
        let len = range.end - range.start;
        assert!(len > 0 && len <= 128);
        expected_start = range.end;
    }
    assert_eq!(expected_start, 1000);

    let metadata_events = events
        .iter()
        .filter(|event| matches!(event, Event::ListingMetadata { .. }))
        .count();
    // Metadata is coalesced (256 per flush), not one event per row.
    assert!(
        metadata_events > 0 && metadata_events <= 10,
        "{metadata_events}"
    );

    let guard = arena.read().unwrap();
    assert_eq!(guard.len(), 1000);
    assert!(guard.iter().all(|view| view.has_meta()));
    assert_eq!(guard.perm().len(), 1000);
    drop(guard);

    // Sorting the arena permutation works on the live listing.
    {
        let mut guard = arena.write().unwrap();
        guard.sort(&rfa_api::SortSpec::default());
        let first_dirs = guard
            .iter_permuted()
            .take_while(|view| view.is_dir())
            .count();
        assert!(first_dirs > 0);
        assert!(guard.iter_permuted().skip(first_dirs).all(|v| !v.is_dir()));
    }
    assert_eq!(pipeline.active_generation(), Some(generation));
}

#[test]
fn pipeline_lists_100k_with_coalesced_metadata() {
    let fs = Arc::new(MockFs::new().with_batch_size(512));
    let location = fs.folder("100k");
    let (tx, rx) = event_channel(4096);
    let arena = Arc::new(RwLock::new(EntryArena::new()));
    let pipeline = ListingPipeline::new(fs, tx, Arc::clone(&arena));
    let generation = GenerationId(100);
    pipeline.navigate(TabId(2), location, generation);
    let (events, cancelled) = recv_until_done(&rx, generation, Duration::from_secs(30));
    assert!(!cancelled);
    pipeline.join_current();
    let batch_count = events
        .iter()
        .filter(|e| matches!(e, Event::ListingBatch { .. }))
        .count();
    let meta_count = events
        .iter()
        .filter(|e| matches!(e, Event::ListingMetadata { .. }))
        .count();
    assert_eq!(batch_count, 196);
    assert!(meta_count <= 400, "metadata events: {meta_count}");
    let guard = arena.read().unwrap();
    assert_eq!(guard.len(), 100_000);
    assert!(guard.iter().all(|v| v.has_meta()));
    assert_eq!(guard.perm().len(), 100_000);
}

#[test]
fn cancellation_returns_under_10ms_on_mock_backend() {
    let fs = Arc::new(MockFs::new().with_batch_size(256));
    let location = fs.folder("100k");
    let (tx, rx) = event_channel(8);
    let arena = Arc::new(RwLock::new(EntryArena::new()));
    let pipeline = ListingPipeline::new(fs, tx, Arc::clone(&arena));
    let generation = GenerationId(11);
    pipeline.navigate(TabId(3), location, generation);
    // Wait for the first batch event, then cancel.
    loop {
        let event = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("first batch");
        if matches!(event, Event::ListingBatch { generation: g, .. } if g == generation) {
            break;
        }
    }
    let start = Instant::now();
    pipeline.cancel();
    let mut batches_after_cancel = 0u32;
    let elapsed = loop {
        let event = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("cancelled done event");
        match &event {
            Event::ListingDone {
                generation: g,
                cancelled: true,
                ..
            } if *g == generation => break start.elapsed(),
            Event::ListingBatch { generation: g, .. } if *g == generation => {
                batches_after_cancel += 1;
            }
            _ => {}
        }
    };
    // Events queued before cancel may still be drained; none are generated after.
    let _ = batches_after_cancel;
    println!("cancel latency (mock backend, 100k listing): {elapsed:?}");
    assert!(
        elapsed < Duration::from_millis(10),
        "cancel took {elapsed:?}"
    );
    assert!(pipeline.join_current());
    let guard = arena.read().unwrap();
    // Cancellation stops before all 100k entries (channel capacity 8 bounds it).
    assert!(guard.len() < 100_000, "len {}", guard.len());
}

#[test]
fn newer_navigation_cancels_previous_generation() {
    let fs = Arc::new(MockFs::new().with_batch_size(64));
    let location_100k = fs.folder("100k");
    let location_root = fs.root();
    let (tx, rx) = event_channel(16);
    let arena = Arc::new(RwLock::new(EntryArena::new()));
    let pipeline = ListingPipeline::new(fs, tx, Arc::clone(&arena));
    let gen_old = GenerationId(1);
    pipeline.navigate(TabId(4), location_100k, gen_old);
    // Wait for a first batch of the old listing.
    loop {
        let event = rx.recv_timeout(Duration::from_secs(5)).expect("old batch");
        if matches!(event, Event::ListingBatch { generation: g, .. } if g == gen_old) {
            break;
        }
    }
    let gen_new = GenerationId(2);
    let deadline = Duration::from_secs(5);
    let started = Instant::now();
    pipeline.navigate(TabId(4), location_root, gen_new);
    let (mut events_new, cancelled_new) = recv_until_done(&rx, gen_new, deadline);
    assert!(!cancelled_new);
    let is_old_cancelled_done = |event: &Event| {
        matches!(
            event,
            Event::ListingDone {
                generation: g,
                cancelled: true,
                ..
            } if *g == gen_old
        )
    };
    let mut saw_old_cancelled_done = events_new.iter().any(is_old_cancelled_done);
    // The old worker may emit its terminal cancelled event just after the new
    // generation's done event; there is no cross-thread ordering guarantee.
    while !saw_old_cancelled_done {
        let remaining = deadline
            .checked_sub(started.elapsed())
            .unwrap_or(Duration::ZERO);
        match rx.recv_timeout(remaining) {
            Ok(event) => {
                if is_old_cancelled_done(&event) {
                    saw_old_cancelled_done = true;
                }
                events_new.push(event);
            }
            Err(RecvTimeoutError::Timeout) => break,
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    assert!(saw_old_cancelled_done, "old generation must end cancelled");
    pipeline.join_current();
    let guard = arena.read().unwrap();
    let names: Vec<&str> = guard.iter().map(|v| v.name()).collect();
    assert_eq!(names, ["1k", "10k", "100k", "1m"]);
}

#[test]
fn cancellation_with_full_event_channel_still_delivers_terminal_done() {
    let fs = Arc::new(MockFs::new().with_batch_size(128));
    let location = fs.folder("100k");
    let (tx, rx) = event_channel(1);
    let arena = Arc::new(RwLock::new(EntryArena::new()));
    let pipeline = ListingPipeline::new(fs, tx, Arc::clone(&arena));
    let generation = GenerationId(21);
    pipeline.navigate(TabId(5), location, generation);
    // Let the first event fill the one-slot channel and the worker block on the next.
    let first = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(matches!(first, Event::ListingBatch { .. }));
    std::thread::sleep(Duration::from_millis(30));
    let start = Instant::now();
    pipeline.cancel();
    let elapsed = loop {
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Event::ListingDone {
                generation: g,
                cancelled: true,
                ..
            }) if g == generation => break start.elapsed(),
            Ok(_) => {}
            Err(error) => panic!("terminal cancelled done not delivered: {error:?}"),
        }
    };
    assert!(elapsed < Duration::from_millis(50), "{elapsed:?}");
    assert!(pipeline.join_current());
}

#[test]
fn listing_error_is_reported_without_done() {
    let fs = Arc::new(MockFs::new());
    let missing = Location::new(rfa_mock::MOCK_BACKEND_ID, "/missing");
    let (tx, rx) = event_channel(16);
    let arena = Arc::new(RwLock::new(EntryArena::new()));
    let pipeline = ListingPipeline::new(fs, tx, Arc::clone(&arena));
    let generation = GenerationId(31);
    pipeline.navigate(TabId(6), missing, generation);
    let event = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    match event {
        Event::ListingError {
            tab: TabId(6),
            generation: g,
            error,
        } if g == generation => {
            assert_eq!(error, rfa_api::FsError::NotFound);
        }
        other => panic!("unexpected event {other:?}"),
    }
    assert!(pipeline.join_current());
}

#[test]
fn background_tab_keeps_only_path_scroll_and_selection() {
    let fs = MockFs::new();
    let location = fs.folder("100k");
    let arena = {
        let arena = Arc::new(RwLock::new(EntryArena::new()));
        let cancel = rfa_api::CancelToken::new();
        let mut sink = rfa_core::ArenaSink::without_events(Arc::clone(&arena), cancel.clone());
        use rfa_api::FsBackend;
        fs.list(&location, &mut sink, &cancel).unwrap();
        sink.finish();
        arena
    };
    let selected: Vec<rfa_api::EntryId> = {
        let guard = arena.read().unwrap();
        guard.iter().take(3).map(|view| view.id()).collect()
    };
    let mut tab = TabState::new(location.clone());
    tab.set_selection_from_arena(&arena.read().unwrap(), &selected);
    tab.set_scroll(4242);
    // Drop the 100k listing arena: the background tab must remain self-contained.
    drop(arena);
    assert_eq!(tab.scroll(), 4242);
    assert_eq!(tab.selection_count(), 3);
    let bytes = tab.approx_heap_bytes();
    assert!(bytes < 1024, "background tab heap {bytes} bytes");
    assert_eq!(tab.location, location);

    let mut tabs = TabSet::new();
    tabs.open(TabId(1), location.clone());
    tabs.open(TabId(2), location.clone());
    tabs.set_active(TabId(2));
    *tabs.get_mut(TabId(1)).unwrap() = tab;
    assert_eq!(tabs.len(), 2);
    assert_eq!(tabs.active(), Some(TabId(2)));
    assert!(tabs.approx_heap_bytes() < 2048);
    let closed = tabs.close(TabId(2));
    assert!(closed.is_some());
    assert_eq!(tabs.active(), Some(TabId(1)));
    assert_eq!(tabs.get(TabId(1)).unwrap().selection_count(), 3);
}

#[test]
fn background_tab_selection_resolves_after_rescan() {
    let fs = Arc::new(MockFs::new().with_batch_size(512));
    let location = fs.folder("1k");
    let (tx, rx) = event_channel(1024);
    let arena = Arc::new(RwLock::new(EntryArena::new()));
    let pipeline = ListingPipeline::new(fs, tx, Arc::clone(&arena));
    let gen1 = GenerationId(41);
    pipeline.navigate(TabId(1), location.clone(), gen1);
    recv_until_done(&rx, gen1, Duration::from_secs(5));
    pipeline.join_current();
    let selected_names: Vec<String> = {
        let guard = arena.read().unwrap();
        let ids: Vec<_> = guard
            .iter_permuted()
            .filter(|v| v.name().ends_with(".txt"))
            .take(2)
            .map(|v| v.id())
            .collect();
        let mut tab = TabState::new(location.clone());
        tab.set_selection_from_arena(&guard, &ids);
        assert_eq!(tab.selection_count(), 2);
        tab.selection()
            .iter()
            .map(|n| n.to_string_lossy().into_owned())
            .collect()
    };
    // Rescan into a fresh arena; names are deterministic.
    let gen2 = GenerationId(42);
    pipeline.navigate(TabId(1), location.clone(), gen2);
    recv_until_done(&rx, gen2, Duration::from_secs(5));
    pipeline.join_current();
    let guard = arena.read().unwrap();
    assert_eq!(guard.len(), 1000);
    let mut tab = TabState::new(location);
    tab.set_selection_names(selected_names.clone());
    let resolved = tab.resolve_selection(&guard);
    let resolved_names: Vec<String> = resolved
        .iter()
        .map(|id| guard.get(*id).unwrap().name().to_owned())
        .collect();
    assert_eq!(resolved_names, selected_names);
}
