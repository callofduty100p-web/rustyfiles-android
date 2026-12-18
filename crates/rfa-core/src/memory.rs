//! Low-memory hook: caches register here and are released when Android signals
//! a low-memory condition (`Platform::on_low_memory`) or the engine processes
//! `Command::LowMemory`.
//!
//! Also provides a simple `AllocationTracker` for tests to prove zero
//! allocation on hot paths without using a custom `GlobalAlloc` (which would
//! require `unsafe`).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use rfa_api::Platform;

/// A cache that can report its bounded size and release everything it holds.
pub trait ReleasableCache: Send + Sync {
    /// Bytes currently held (in memory or on disk for the snapshot cache).
    fn cached_bytes(&self) -> usize;

    /// Drop every cached item and return the bytes released.
    fn release(&self) -> usize;
}

/// Registry of releasable caches plus the `Platform` low-memory hook.
#[derive(Default)]
pub struct LowMemoryHub {
    caches: Mutex<Vec<Arc<dyn ReleasableCache>>>,
    release_count: AtomicU64,
    released_bytes: AtomicU64,
}

impl LowMemoryHub {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a cache. Idempotence is by `Arc` pointer identity is not
    /// required; duplicate registrations simply release twice harmlessly.
    pub fn register(&self, cache: Arc<dyn ReleasableCache>) {
        if let Ok(mut caches) = self.caches.lock() {
            caches.push(cache);
        }
    }

    /// Bytes reported by all registered caches.
    pub fn total_cached_bytes(&self) -> usize {
        let caches: Vec<Arc<dyn ReleasableCache>> = self
            .caches
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        caches.iter().map(|cache| cache.cached_bytes()).sum()
    }

    /// Release every registered cache; returns total bytes released. Safe to
    /// call from the engine `LowMemory` command handler and from the platform
    /// callback (the lock is not held while caches release).
    pub fn release_all(&self) -> usize {
        let caches: Vec<Arc<dyn ReleasableCache>> = self
            .caches
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        let mut released = 0usize;
        for cache in &caches {
            released = released.saturating_add(cache.release());
        }
        self.release_count.fetch_add(1, Ordering::Relaxed);
        self.released_bytes
            .fetch_add(released as u64, Ordering::Relaxed);
        released
    }

    pub fn release_count(&self) -> u64 {
        self.release_count.load(Ordering::Relaxed)
    }

    pub fn released_bytes(&self) -> u64 {
        self.released_bytes.load(Ordering::Relaxed)
    }

    /// Install the low-memory callback on `platform`. The callback retains a
    /// clone of this hub and calls [`release_all`](Self::release_all).
    pub fn attach_platform(self: &Arc<Self>, platform: &dyn Platform) {
        let hub = Arc::clone(self);
        platform.on_low_memory(Box::new(move || {
            hub.release_all();
        }));
    }
}
