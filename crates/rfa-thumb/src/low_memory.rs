//! Low-memory event handling and cache release coordination.

use rfa_api::Platform;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::lock::lock_unpoisoned;

/// Registry for low-memory callbacks from multiple caches.
pub struct LowMemoryRegistry {
    callbacks: Mutex<Vec<Arc<dyn Fn() + Send + Sync>>>,
    release_count: Mutex<u64>,
    last_release: Mutex<Option<Instant>>,
}

impl std::fmt::Debug for LowMemoryRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LowMemoryRegistry")
            .field("callback_count", &lock_unpoisoned(&self.callbacks).len())
            .field("release_count", &*lock_unpoisoned(&self.release_count))
            .field("last_release", &*lock_unpoisoned(&self.last_release))
            .finish()
    }
}

impl LowMemoryRegistry {
    /// Creates a new low-memory registry.
    pub fn new() -> Self {
        Self {
            callbacks: Mutex::new(Vec::new()),
            release_count: Mutex::new(0),
            last_release: Mutex::new(None),
        }
    }

    /// Registers a callback to be invoked on low-memory events.
    pub fn register(&self, callback: impl Fn() + Send + Sync + 'static) {
        lock_unpoisoned(&self.callbacks).push(Arc::new(callback));
    }

    /// Invokes all registered callbacks (called by Platform::on_low_memory).
    pub fn release_all(&self) {
        let callbacks = lock_unpoisoned(&self.callbacks).clone();
        let start = Instant::now();

        for callback in callbacks {
            callback();
        }

        *lock_unpoisoned(&self.release_count) += 1;
        *lock_unpoisoned(&self.last_release) = Some(start);
    }

    /// Returns the number of times release_all has been called.
    pub fn release_count(&self) -> u64 {
        *lock_unpoisoned(&self.release_count)
    }

    /// Returns the timestamp of the last release.
    pub fn last_release(&self) -> Option<Instant> {
        *lock_unpoisoned(&self.last_release)
    }

    /// Returns the number of registered callbacks.
    pub fn callback_count(&self) -> usize {
        lock_unpoisoned(&self.callbacks).len()
    }
}

impl Default for LowMemoryRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// Registers the low-memory handler with the platform.
/// This should be called once during app initialization.
pub fn register_low_memory_handler(platform: &dyn Platform, registry: Arc<LowMemoryRegistry>) {
    let registry_clone = Arc::clone(&registry);
    platform.on_low_memory(Box::new(move || {
        registry_clone.release_all();
    }));
}

/// Trait for caches that can release memory on low-memory events.
pub trait ReleasableCache {
    /// Releases all cached data.
    fn release_all(&self);

    /// Returns the current memory usage in bytes.
    fn current_bytes(&self) -> usize;
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_mock::fakes::FakePlatform;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::Duration;

    #[test]
    fn low_memory_registry_registers_and_calls() {
        let registry = LowMemoryRegistry::new();
        let called = Arc::new(AtomicBool::new(false));
        let called_clone = Arc::clone(&called);

        registry.register(move || {
            called_clone.store(true, Ordering::SeqCst);
        });

        assert_eq!(registry.callback_count(), 1);
        assert!(!called.load(Ordering::SeqCst));

        registry.release_all();
        assert!(called.load(Ordering::SeqCst));
        assert_eq!(registry.release_count(), 1);
        assert!(registry.last_release().is_some());
    }

    #[test]
    fn low_memory_registry_multiple_callbacks() {
        let registry = LowMemoryRegistry::new();
        let counter = Arc::new(std::sync::atomic::AtomicUsize::new(0));

        for _ in 0..5 {
            let c = Arc::clone(&counter);
            registry.register(move || {
                c.fetch_add(1, Ordering::SeqCst);
            });
        }

        assert_eq!(registry.callback_count(), 5);
        registry.release_all();
        assert_eq!(counter.load(Ordering::SeqCst), 5);

        registry.release_all();
        assert_eq!(counter.load(Ordering::SeqCst), 10);
        assert_eq!(registry.release_count(), 2);
    }

    #[test]
    fn register_low_memory_handler_with_platform() {
        let platform = FakePlatform::new();
        let registry = Arc::new(LowMemoryRegistry::new());
        let called = Arc::new(AtomicBool::new(false));
        let called_clone = Arc::clone(&called);

        registry.register(move || {
            called_clone.store(true, Ordering::SeqCst);
        });

        register_low_memory_handler(&platform, registry);

        assert_eq!(platform.low_memory_callback_count(), 1);
        assert!(!called.load(Ordering::SeqCst));

        platform.trigger_low_memory();
        assert!(called.load(Ordering::SeqCst));
    }

    #[test]
    fn low_memory_release_timing() {
        let registry = LowMemoryRegistry::new();
        let start = Instant::now();

        // Register a callback that does some work
        registry.register(|| {
            thread::sleep(Duration::from_millis(10));
        });

        registry.release_all();
        let elapsed = start.elapsed();

        // Should complete within reasonable time (callbacks run sequentially)
        assert!(elapsed >= Duration::from_millis(10));
        assert!(elapsed < Duration::from_millis(100)); // Not too much overhead
    }

    #[test]
    fn releasable_cache_trait() {
        struct TestCache {
            bytes: Mutex<usize>,
        }

        impl ReleasableCache for TestCache {
            fn release_all(&self) {
                *self.bytes.lock().unwrap() = 0;
            }

            fn current_bytes(&self) -> usize {
                *self.bytes.lock().unwrap()
            }
        }

        let cache = TestCache {
            bytes: Mutex::new(1000),
        };
        assert_eq!(cache.current_bytes(), 1000);
        cache.release_all();
        assert_eq!(cache.current_bytes(), 0);
    }

    fn poison_mutex<T>(mutex: &Mutex<T>) {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = mutex.lock().unwrap();
            panic!("intentional test poison");
        }));
    }

    #[test]
    fn low_memory_registry_recovers_from_poisoned_locks() {
        let registry = LowMemoryRegistry::new();
        registry.register(|| {});
        poison_mutex(&registry.callbacks);
        poison_mutex(&registry.release_count);
        poison_mutex(&registry.last_release);

        assert_eq!(registry.callback_count(), 1);
        let debug = format!("{registry:?}");
        assert!(debug.contains("LowMemoryRegistry"));
        registry.release_all();
        assert_eq!(registry.release_count(), 1);
        assert!(registry.last_release().is_some());
    }
}
