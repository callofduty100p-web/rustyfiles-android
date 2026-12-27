//! Progressive listing sink: copies raw names into the shared arena in batches
//! and emits coalesced `ListingMetadata` events over the bounded event channel.

use std::sync::mpsc::TrySendError;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use rfa_api::{CancelToken, Event, EventSender, GenerationId, ListingSink, Meta, RawEntry, TabId};

use crate::arena::EntryArena;

/// Default number of pending metadata items before they are written to the
/// arena and announced with one `ListingMetadata` event. Keeps the event
/// channel from seeing one event per row while still filling metadata before
/// the next batch in practice.
pub const DEFAULT_METADATA_FLUSH: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SendOutcome {
    Sent,
    Cancelled,
    Disconnected,
}

/// Send over the bounded event channel without blocking forever: when the
/// channel is full, poll with short yields/sleeps and honour `cancel` so a
/// cancelled listing stops promptly even if the UI is not draining events.
/// Pass `cancel = None` for the terminal event that must be delivered.
pub(crate) fn send_event(
    sender: &EventSender,
    event: &Event,
    cancel: Option<&CancelToken>,
) -> SendOutcome {
    let mut attempts: u32 = 0;
    loop {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return SendOutcome::Cancelled;
        }
        match sender.try_send(event.clone()) {
            Ok(()) => return SendOutcome::Sent,
            Err(TrySendError::Full(_)) => {
                if attempts < 128 {
                    std::thread::yield_now();
                } else {
                    std::thread::sleep(Duration::from_millis(1));
                }
                attempts = attempts.saturating_add(1);
            }
            Err(TrySendError::Disconnected(_)) => return SendOutcome::Disconnected,
        }
    }
}

/// `ListingSink` implementation writing into a shared [`EntryArena`].
///
/// One sink belongs to one listing job (tab + generation + cancel token). The
/// write lock is taken once per batch, once per metadata flush and checked
/// against the cancel token *inside* the lock so a cancelled old job can never
/// write into the arena after a newer navigation cleared it.
pub struct ArenaSink {
    arena: Arc<RwLock<EntryArena>>,
    events: Option<EventSender>,
    tab: TabId,
    generation: GenerationId,
    cancel: CancelToken,
    pending_meta: Vec<(u32, Meta)>,
    meta_flush: usize,
    entries: u64,
    batches: u64,
    metadata_writes: u64,
    metadata_events: u64,
    events_dropped: u64,
    capacity_exceeded: bool,
}

impl ArenaSink {
    pub fn new(
        arena: Arc<RwLock<EntryArena>>,
        events: Option<EventSender>,
        tab: TabId,
        generation: GenerationId,
        cancel: CancelToken,
    ) -> Self {
        Self {
            arena,
            events,
            tab,
            generation,
            cancel,
            pending_meta: Vec::with_capacity(DEFAULT_METADATA_FLUSH),
            meta_flush: DEFAULT_METADATA_FLUSH,
            entries: 0,
            batches: 0,
            metadata_writes: 0,
            metadata_events: 0,
            events_dropped: 0,
            capacity_exceeded: false,
        }
    }

    /// Sink with no event channel (direct synchronous fill for tests/tools).
    pub fn without_events(arena: Arc<RwLock<EntryArena>>, cancel: CancelToken) -> Self {
        Self::new(arena, None, TabId(0), GenerationId(0), cancel)
    }

    pub fn with_meta_flush(mut self, threshold: usize) -> Self {
        self.meta_flush = threshold.max(1);
        self
    }

    pub fn cancel_token(&self) -> &CancelToken {
        &self.cancel
    }

    pub fn entries(&self) -> u64 {
        self.entries
    }

    pub fn batches(&self) -> u64 {
        self.batches
    }

    pub fn metadata_writes(&self) -> u64 {
        self.metadata_writes
    }

    pub fn metadata_events(&self) -> u64 {
        self.metadata_events
    }

    pub fn events_dropped(&self) -> u64 {
        self.events_dropped
    }

    /// `true` when a batch could not be stored completely because the arena's
    /// entry-id or name-byte capacity was exhausted. The listing pipeline turns
    /// this into a terminal `ListingError` instead of panicking or silently
    /// truncating the listing.
    pub fn capacity_exceeded(&self) -> bool {
        self.capacity_exceeded
    }

    fn emit(&mut self, event: Event, cancellable: bool) {
        let Some(sender) = &self.events else {
            return;
        };
        let cancel = if cancellable {
            Some(&self.cancel)
        } else {
            None
        };
        match send_event(sender, &event, cancel) {
            SendOutcome::Sent => {}
            SendOutcome::Cancelled | SendOutcome::Disconnected => {
                self.events_dropped = self.events_dropped.saturating_add(1);
            }
        }
    }

    fn flush_pending(&mut self) {
        if self.pending_meta.is_empty() {
            return;
        }
        if self.cancel.is_cancelled() || self.capacity_exceeded {
            self.pending_meta.clear();
            return;
        }
        let mut min = u32::MAX;
        let mut max = 0u32;
        let mut any = false;
        let cancelled;
        {
            let Ok(mut arena) = self.arena.write() else {
                self.pending_meta.clear();
                return;
            };
            if self.cancel.is_cancelled() {
                self.pending_meta.clear();
                return;
            }
            for (index, meta) in self.pending_meta.drain(..) {
                if arena.set_meta(index, &meta) {
                    min = min.min(index);
                    max = max.max(index);
                    any = true;
                    self.metadata_writes = self.metadata_writes.saturating_add(1);
                }
            }
            cancelled = self.cancel.is_cancelled();
        }
        if !any || cancelled {
            return;
        }
        self.metadata_events = self.metadata_events.saturating_add(1);
        self.emit(
            Event::ListingMetadata {
                tab: self.tab,
                generation: self.generation,
                range: min..max + 1,
            },
            true,
        );
    }

    /// Flush remaining metadata and return. The pipeline calls this after
    /// `FsBackend::list` returns (and not when the listing was cancelled).
    pub fn finish(&mut self) {
        self.flush_pending();
    }
}

impl ListingSink for ArenaSink {
    fn batch(&mut self, raw: &[RawEntry<'_>]) {
        if self.cancel.is_cancelled() || self.capacity_exceeded {
            return;
        }
        // Metadata for the previous batch is flushed before the next batch so
        // events stay ordered per generation and pending work stays bounded.
        self.flush_pending();
        if self.cancel.is_cancelled() || raw.is_empty() {
            return;
        }
        let start;
        let end;
        let accepted;
        let overflowed;
        {
            let Ok(mut arena) = self.arena.write() else {
                return;
            };
            // Check inside the lock: a newer navigation may have cleared the
            // arena between the check above and acquiring the write lock.
            if self.cancel.is_cancelled() {
                return;
            }
            let name_bytes: usize = raw.iter().map(|entry| entry.name.len()).sum();
            arena.reserve(raw.len(), name_bytes);
            let before = arena.len();
            let mut added = 0usize;
            let mut hit_limit = false;
            for entry in raw {
                if arena.try_push_raw(entry.name, entry.kind).is_some() {
                    added += 1;
                } else {
                    hit_limit = true;
                    break;
                }
            }
            start = before as u32;
            end = arena.len() as u32;
            accepted = added;
            overflowed = hit_limit;
        }
        if overflowed {
            self.capacity_exceeded = true;
        }
        if accepted == 0 {
            return;
        }
        self.entries = self.entries.saturating_add(accepted as u64);
        self.batches = self.batches.saturating_add(1);
        self.emit(
            Event::ListingBatch {
                tab: self.tab,
                generation: self.generation,
                range: start..end,
            },
            true,
        );
    }

    fn metadata(&mut self, index: u32, meta: &Meta) {
        if self.cancel.is_cancelled() || self.capacity_exceeded {
            return;
        }
        self.pending_meta.push((index, *meta));
        if self.pending_meta.len() >= self.meta_flush {
            self.flush_pending();
        }
    }
}

impl std::fmt::Debug for ArenaSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ArenaSink")
            .field("tab", &self.tab)
            .field("generation", &self.generation)
            .field("entries", &self.entries)
            .field("batches", &self.batches)
            .field("metadata_writes", &self.metadata_writes)
            .field("metadata_events", &self.metadata_events)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_api::{Kind, RawEntry};

    #[test]
    fn sink_reports_capacity_exceeded_without_panicking() {
        let arena = Arc::new(RwLock::new(EntryArena::new()));
        arena.write().unwrap().set_limits_for_tests(100, 4);
        let mut sink = ArenaSink::without_events(Arc::clone(&arena), CancelToken::new());

        let batch = [
            RawEntry::from_str("abcd", Kind::File),
            RawEntry::from_str("efgh", Kind::File),
        ];
        sink.batch(&batch);
        assert!(sink.capacity_exceeded());
        assert_eq!(sink.entries(), 1);
        assert_eq!(arena.read().unwrap().len(), 1);

        // Further batches/metadata are ignored safely once capacity is exceeded.
        sink.batch(&[RawEntry::from_str("x", Kind::File)]);
        sink.metadata(
            1,
            &Meta {
                kind: Kind::File,
                size: 1,
                modified_ms: 0,
                created_ms: 0,
                attributes: 0,
                mime: None,
            },
        );
        sink.finish();
        assert_eq!(arena.read().unwrap().len(), 1);
        assert_eq!(sink.metadata_writes(), 0);
    }
}
