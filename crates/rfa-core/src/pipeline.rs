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

use std::sync::{Arc, Mutex, RwLock};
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

    /// Cancel the active job (if any) and return immediately. Does not join.
    pub fn cancel(&self) {
        if let Ok(guard) = self.current.lock()
            && let Some(job) = guard.as_ref()
        {
            job.token.cancel();
        }
    }

    pub fn active_generation(&self) -> Option<GenerationId> {
        self.current
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|job| job.generation))
    }

    /// Wait for the active worker to finish (tests / orderly shutdown). Returns
    /// `true` when a worker was joined, `false` when there was none.
    pub fn join_current(&self) -> bool {
        let handle = self
            .current
            .lock()
            .ok()
            .and_then(|mut guard| guard.as_mut().and_then(|job| job.handle.take()));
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
            let mut guard = self.current.lock().expect("pipeline mutex poisoned");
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
                if let Ok(mut guard) = self.current.lock()
                    && let Some(job) = guard.as_mut()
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
        if let Ok(mut guard) = self.current.lock()
            && let Some(job) = guard.take()
        {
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
            if !cancel.is_cancelled() {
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
            } else {
                let _ = send_event(
                    &events,
                    &Event::ListingDone {
                        tab,
                        generation,
                        cancelled: true,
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
