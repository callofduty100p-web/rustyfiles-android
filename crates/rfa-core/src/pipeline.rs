//! One-job-per-navigation listing pipeline over a bounded event channel.
//!
//! The UI sends a navigation; [`ListingPipeline::navigate`] cancels the previous
//! job (generation token), clears the shared arena and spawns one worker thread
//! that calls [`FsBackend::list`] with an [`ArenaSink`]. Batches and coalesced
//! metadata ranges are announced as `Event::ListingBatch` /
//! `Event::ListingMetadata`; every terminal path emits exactly one
//! `ListingDone` or one `ListingError` for that generation. Cancelling does not
//! join the worker: the caller gets control back immediately and the worker
//! observes the token between batches (and inside the arena write lock).

use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::thread::JoinHandle;

use rfa_api::{CancelToken, Event, EventSender, FsBackend, FsError, GenerationId, Location, TabId};

use crate::arena::EntryArena;
use crate::sink::{ArenaSink, send_event};
use crate::snapshot::SnapshotCache;

struct ActiveJob {
    generation: GenerationId,
    token: CancelToken,
    handle: Option<JoinHandle<()>>,
}

/// Drives listings for the visible tab into a shared [`EntryArena`].
pub struct ListingPipeline {
    backend: Arc<dyn FsBackend>,
    events: EventSender,
    arena: Arc<RwLock<EntryArena>>,
    current: Mutex<Option<ActiveJob>>,
}

impl ListingPipeline {
    pub fn new(
        backend: Arc<dyn FsBackend>,
        events: EventSender,
        arena: Arc<RwLock<EntryArena>>,
    ) -> Self {
        Self {
            backend,
            events,
            arena,
            current: Mutex::new(None),
        }
    }

    /// Shared arena the UI reads through `read()` and the worker writes.
    pub fn arena(&self) -> Arc<RwLock<EntryArena>> {
        Arc::clone(&self.arena)
    }

    pub fn events(&self) -> &EventSender {
        &self.events
    }

    /// Locks the active-job slot, recovering the inner value if a previous
    /// panic poisoned the mutex. The slot only holds an `Option<ActiveJob>`,
    /// so recovering and replacing/cancelling it is safe.
    fn lock_current(&self) -> MutexGuard<'_, Option<ActiveJob>> {
        self.current
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Cancel the active job (if any) and return immediately. Does not join.
    pub fn cancel(&self) {
        if let Some(job) = self.lock_current().as_ref() {
            job.token.cancel();
        }
    }

    pub fn active_generation(&self) -> Option<GenerationId> {
        self.lock_current().as_ref().map(|job| job.generation)
    }

    /// Wait for the active worker to finish (tests / orderly shutdown). Returns
    /// `true` when a worker was joined, `false` when there was none.
    pub fn join_current(&self) -> bool {
        let handle = self
            .lock_current()
            .as_mut()
            .and_then(|job| job.handle.take());
        match handle {
            Some(handle) => {
                let _ = handle.join();
                true
            }
            None => false,
        }
    }

    /// Start a listing for `tab`/`location` at `generation`. Cancels and
    /// supersedes any previous job, clears the shared arena (keeping its
    /// capacity) and returns the new cancel token.
    pub fn navigate(
        &self,
        tab: TabId,
        location: Location,
        generation: GenerationId,
    ) -> CancelToken {
        let token = CancelToken::new();
        {
            let mut guard = self.lock_current();
            if let Some(previous) = guard.take() {
                previous.token.cancel();
            }
            // New job recorded without a handle yet; filled below.
            *guard = Some(ActiveJob {
                generation,
                token: token.clone(),
                handle: None,
            });
        }
        if let Ok(mut arena) = self.arena.write() {
            arena.clear();
        }
        let backend = Arc::clone(&self.backend);
        let arena = Arc::clone(&self.arena);
        let events = self.events.clone();
        let thread_token = token.clone();
        let spawned = std::thread::Builder::new()
            .name(format!("rfa-list-{}", generation.0))
            .spawn(move || {
                run_listing(
                    backend,
                    arena,
                    events,
                    tab,
                    generation,
                    location,
                    thread_token,
                );
            });
        match spawned {
            Ok(handle) => {
                let mut guard = self.lock_current();
                if let Some(job) = guard.as_mut()
                    && job.generation == generation
                {
                    job.handle = Some(handle);
                }
            }
            Err(error) => {
                let _ = send_event(
                    &self.events,
                    &Event::ListingError {
                        tab,
                        generation,
                        error: FsError::Other(
                            format!("failed to spawn listing thread: {error}").into(),
                        ),
                    },
                    None,
                );
            }
        }
        token
    }

    /// Paint a cached snapshot for `location` under `generation` for an instant
    /// first frame, then let the caller start [`navigate`](Self::navigate) with
    /// the next generation to rescan the backend. Cancels any active job. Does
    /// safe file reads, so call it from an engine worker, never the UI thread.
    /// Returns `true` when a snapshot was loaded and announced.
    pub fn show_snapshot(
        &self,
        tab: TabId,
        location: &Location,
        generation: GenerationId,
        cache: &SnapshotCache,
    ) -> bool {
        self.cancel();
        let Some(snapshot) = cache.load(location) else {
            return false;
        };
        let count = snapshot.len() as u32;
        if let Ok(mut arena) = self.arena.write() {
            *arena = snapshot;
        }
        if count > 0 {
            let _ = send_event(
                &self.events,
                &Event::ListingBatch {
                    tab,
                    generation,
                    range: 0..count,
                },
                None,
            );
            let _ = send_event(
                &self.events,
                &Event::ListingMetadata {
                    tab,
                    generation,
                    range: 0..count,
                },
                None,
            );
        }
        let _ = send_event(
            &self.events,
            &Event::ListingDone {
                tab,
                generation,
                cancelled: false,
            },
            None,
        );
        true
    }
}

impl Drop for ListingPipeline {
    fn drop(&mut self) {
        if let Some(job) = self.lock_current().take() {
            job.token.cancel();
        }
    }
}

fn run_listing(
    backend: Arc<dyn FsBackend>,
    arena: Arc<RwLock<EntryArena>>,
    events: EventSender,
    tab: TabId,
    generation: GenerationId,
    location: Location,
    cancel: CancelToken,
) {
    let mut sink = ArenaSink::new(
        Arc::clone(&arena),
        Some(events.clone()),
        tab,
        generation,
        cancel.clone(),
    );
    let result = if cancel.is_cancelled() {
        Err(FsError::Cancelled)
    } else {
        backend.list(&location, &mut sink, &cancel)
    };

    if cancel.is_cancelled() || matches!(result, Err(FsError::Cancelled)) {
        // No more batches/metadata for this generation; one terminal done.
        let _ = send_event(
            &events,
            &Event::ListingDone {
                tab,
                generation,
                cancelled: true,
            },
            None,
        );
        return;
    }

    match result {
        Ok(()) => {
            sink.finish();
            if cancel.is_cancelled() {
                let _ = send_event(
                    &events,
                    &Event::ListingDone {
                        tab,
                        generation,
                        cancelled: true,
                    },
                    None,
                );
            } else if sink.capacity_exceeded() {
                let _ = send_event(
                    &events,
                    &Event::ListingError {
                        tab,
                        generation,
                        error: FsError::Other("listing exceeded the entry arena capacity".into()),
                    },
                    None,
                );
            } else {
                if let Ok(mut guard) = arena.write()
                    && !cancel.is_cancelled()
                {
                    guard.shrink_to_fit();
                }
                let _ = send_event(
                    &events,
                    &Event::ListingDone {
                        tab,
                        generation,
                        cancelled: false,
                    },
                    None,
                );
            }
        }
        Err(error) => {
            if cancel.is_cancelled() {
                let _ = send_event(
                    &events,
                    &Event::ListingDone {
                        tab,
                        generation,
                        cancelled: true,
                    },
                    None,
                );
            } else {
                sink.finish();
                let _ = send_event(
                    &events,
                    &Event::ListingError {
                        tab,
                        generation,
                        error,
                    },
                    None,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_api::{Event, ListingSink, RawEntry, event_channel};
    use rfa_mock::MockFs;
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::{Duration, Instant};

    fn recv_terminal(rx: &rfa_api::EventReceiver, generation: GenerationId) -> Event {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match rx.recv_timeout(remaining) {
                Ok(
                    event @ (Event::ListingDone { generation: g, .. }
                    | Event::ListingError { generation: g, .. }),
                ) if g == generation => return event,
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => {
                    panic!("timed out waiting for terminal event")
                }
                Err(RecvTimeoutError::Disconnected) => panic!("event channel disconnected"),
            }
        }
    }

    #[test]
    fn pipeline_recovers_from_poisoned_mutex() {
        let fs = Arc::new(MockFs::new());
        let location = fs.root();
        let (tx, rx) = event_channel(64);
        let arena = Arc::new(RwLock::new(EntryArena::new()));
        let pipeline = ListingPipeline::new(fs, tx, Arc::clone(&arena));

        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = pipeline.current.lock().unwrap();
            panic!("intentional pipeline mutex poison");
        }));
        assert!(pipeline.current.is_poisoned());

        let generation = GenerationId(77);
        pipeline.navigate(TabId(1), location, generation);
        let terminal = recv_terminal(&rx, generation);
        assert!(matches!(
            terminal,
            Event::ListingDone {
                generation: g,
                cancelled: false,
                ..
            } if g == generation
        ));
        assert_eq!(pipeline.active_generation(), Some(generation));
        assert!(pipeline.join_current());
        pipeline.cancel();
    }

    #[test]
    fn pipeline_reports_arena_overflow_as_listing_error() {
        let fs = Arc::new(MockFs::new());
        let location = fs.root();
        let (tx, rx) = event_channel(64);
        let arena = Arc::new(RwLock::new(EntryArena::new()));
        arena.write().unwrap().set_limits_for_tests(100, 1);
        let pipeline = ListingPipeline::new(fs, tx, Arc::clone(&arena));
        let generation = GenerationId(88);
        pipeline.navigate(TabId(1), location, generation);
        let terminal = recv_terminal(&rx, generation);
        assert!(matches!(
            terminal,
            Event::ListingError {
                generation: g,
                ..
            } if g == generation
        ));
        assert!(pipeline.join_current());
        assert_eq!(arena.read().unwrap().len(), 0);

        // Direct sink contract used by the pipeline above.
        let sink_arena = Arc::new(RwLock::new(EntryArena::new()));
        let mut sink = ArenaSink::without_events(sink_arena, CancelToken::new());
        sink.batch(&[RawEntry::from_str("x", rfa_api::Kind::File)]);
        assert!(!sink.capacity_exceeded());
    }
}
