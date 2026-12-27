//! Byte-bounded LRU memory cache for thumbnails.

use lru::LruCache;
use rfa_api::Bitmap;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::num::NonZeroUsize;
use std::sync::Mutex;

use crate::lock::lock_unpoisoned;

/// Configuration for the memory cache.
#[derive(Clone, Copy, Debug)]
pub struct MemCacheConfig {
    /// Maximum total bytes for all cached bitmaps.
    pub max_bytes: usize,
}

impl Default for MemCacheConfig {
    fn default() -> Self {
        Self {
            max_bytes: 24 * 1024 * 1024, // 24 MiB default
        }
    }
}

/// A cached thumbnail entry.
#[derive(Clone, Debug)]
pub struct MemCacheEntry {
    pub bitmap: Bitmap,
    pub byte_size: usize,
    pub access_count: u64,
}

/// Metrics for the memory cache.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct MemCacheMetrics {
    pub current_bytes: usize,
    pub max_bytes: usize,
    pub entry_count: usize,
    pub hit_count: u64,
    pub miss_count: u64,
    pub eviction_count: u64,
    pub total_requests: u64,
}

impl MemCacheMetrics {
    pub fn hit_rate(&self) -> f64 {
        if self.total_requests == 0 {
            0.0
        } else {
            self.hit_count as f64 / self.total_requests as f64
        }
    }

    pub fn utilization(&self) -> f64 {
        if self.max_bytes == 0 {
            0.0
        } else {
            self.current_bytes as f64 / self.max_bytes as f64
        }
    }
}

/// Byte-bounded LRU memory cache.
#[derive(Debug)]
pub struct MemCache {
    cache: Mutex<LruCache<u64, MemCacheEntry>>,
    max_bytes: usize,
    current_bytes: Mutex<usize>,
    metrics: Mutex<MemCacheMetrics>,
}

impl MemCache {
    /// Creates a new memory cache with the given configuration.
    pub fn new(config: MemCacheConfig) -> Self {
        // Constant 10000 is non-zero; use a fallback instead of unwrap to keep
        // construction panic-free even if this constant is ever changed.
        let capacity = NonZeroUsize::new(10000).unwrap_or(NonZeroUsize::MIN); // Max entries (evicted by bytes anyway)
        Self {
            cache: Mutex::new(LruCache::new(capacity)),
            max_bytes: config.max_bytes,
            current_bytes: Mutex::new(0),
            metrics: Mutex::new(MemCacheMetrics {
                max_bytes: config.max_bytes,
                ..Default::default()
            }),
        }
    }

    /// Computes a cache key from a ThumbRequestKey.
    fn compute_key(key: &ThumbRequestKey) -> u64 {
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        hasher.finish()
    }

    /// Gets a cached entry, updating LRU and metrics.
    pub fn get(&self, key: &ThumbRequestKey) -> Option<MemCacheEntry> {
        let hash_key = Self::compute_key(key);
        let mut cache = lock_unpoisoned(&self.cache);
        let mut metrics = lock_unpoisoned(&self.metrics);

        metrics.total_requests += 1;

        if let Some(entry) = cache.get(&hash_key) {
            metrics.hit_count += 1;
            Some(entry.clone())
        } else {
            metrics.miss_count += 1;
            None
        }
    }

    /// Inserts an entry, evicting LRU entries if necessary to stay within byte budget.
    pub fn insert(&self, key: ThumbRequestKey, bitmap: Bitmap) {
        let byte_size = bitmap.byte_len();
        if byte_size > self.max_bytes {
            // Single entry exceeds budget; don't cache
            return;
        }

        let hash_key = Self::compute_key(&key);
        let entry = MemCacheEntry {
            bitmap,
            byte_size,
            access_count: 0,
        };

        let mut cache = lock_unpoisoned(&self.cache);
        let mut current_bytes = lock_unpoisoned(&self.current_bytes);
        let mut metrics = lock_unpoisoned(&self.metrics);

        // Evict LRU entries until we have space. Saturating arithmetic keeps a
        // recovered (possibly poisoned) counter from underflowing/overflowing.
        while current_bytes.saturating_add(byte_size) > self.max_bytes {
            if let Some((_, evicted)) = cache.pop_lru() {
                *current_bytes = current_bytes.saturating_sub(evicted.byte_size);
                metrics.eviction_count += 1;
            } else {
                break; // Cache empty
            }
        }

        // Insert new entry; if the key already existed, subtract its old size.
        if let Some(evicted) = cache.put(hash_key, entry) {
            *current_bytes = current_bytes.saturating_sub(evicted.byte_size);
        }
        *current_bytes = current_bytes.saturating_add(byte_size);
        metrics.current_bytes = *current_bytes;
        metrics.entry_count = cache.len();
    }

    /// Removes an entry by key.
    pub fn remove(&self, key: &ThumbRequestKey) -> Option<MemCacheEntry> {
        let hash_key = Self::compute_key(key);
        let mut cache = lock_unpoisoned(&self.cache);
        let mut current_bytes = lock_unpoisoned(&self.current_bytes);
        let mut metrics = lock_unpoisoned(&self.metrics);

        if let Some(entry) = cache.pop(&hash_key) {
            *current_bytes = current_bytes.saturating_sub(entry.byte_size);
            metrics.current_bytes = *current_bytes;
            metrics.entry_count = cache.len();
            Some(entry)
        } else {
            None
        }
    }

    /// Clears all entries (called on low-memory event).
    pub fn release_all(&self) {
        let mut cache = lock_unpoisoned(&self.cache);
        let mut current_bytes = lock_unpoisoned(&self.current_bytes);
        let mut metrics = lock_unpoisoned(&self.metrics);

        cache.clear();
        *current_bytes = 0;
        metrics.current_bytes = 0;
        metrics.entry_count = 0;
    }

    /// Returns current metrics.
    pub fn metrics(&self) -> MemCacheMetrics {
        // Lock order matches insert/remove (current_bytes before metrics) to
        // avoid an inversion if called concurrently with cache updates.
        let current_bytes = lock_unpoisoned(&self.current_bytes);
        let metrics = lock_unpoisoned(&self.metrics);
        MemCacheMetrics {
            current_bytes: *current_bytes,
            ..*metrics
        }
    }

    /// Returns the current byte usage.
    pub fn current_bytes(&self) -> usize {
        *lock_unpoisoned(&self.current_bytes)
    }

    /// Returns the number of entries.
    pub fn len(&self) -> usize {
        lock_unpoisoned(&self.cache).len()
    }

    /// Returns true if the cache is empty.
    pub fn is_empty(&self) -> bool {
        lock_unpoisoned(&self.cache).is_empty()
    }
}

/// Key for thumbnail requests, derived from source path, mtime, size, and target dimensions.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ThumbRequestKey {
    pub source_id: String,  // Path, URI, or content ID
    pub mtime_ms: i64,      // Modification time for invalidation
    pub size: u64,          // File size for invalidation
    pub max_dimension: u32, // Target max dimension
}

impl ThumbRequestKey {
    pub fn new(source_id: impl Into<String>, mtime_ms: i64, size: u64, max_dimension: u32) -> Self {
        Self {
            source_id: source_id.into(),
            mtime_ms,
            size,
            max_dimension,
        }
    }

    /// Creates a key for MediaBridge sources (no mtime/size available).
    pub fn media_bridge(uri: impl Into<String>, max_dimension: u32) -> Self {
        Self {
            source_id: uri.into(),
            mtime_ms: 0,
            size: 0,
            max_dimension,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_api::Bitmap;

    #[test]
    fn mem_cache_basic_insert_and_get() {
        let cache = MemCache::new(MemCacheConfig { max_bytes: 1024 });
        let key = ThumbRequestKey::new("test.jpg", 1000, 100, 256);
        let bitmap = Bitmap::new_rgba8(2, 2, vec![255; 16]).unwrap();

        cache.insert(key.clone(), bitmap.clone());
        let entry = cache.get(&key).unwrap();
        assert_eq!(entry.bitmap.width(), 2);
        assert_eq!(entry.bitmap.height(), 2);
    }

    #[test]
    fn mem_cache_lru_eviction_by_bytes() {
        let cache = MemCache::new(MemCacheConfig { max_bytes: 500 });
        let key1 = ThumbRequestKey::new("a.jpg", 1000, 100, 256);
        let key2 = ThumbRequestKey::new("b.jpg", 1000, 100, 256);
        let key3 = ThumbRequestKey::new("c.jpg", 1000, 100, 256);
        let bmp1 = Bitmap::new_rgba8(8, 8, vec![1; 256]).unwrap(); // 256 bytes
        let bmp2 = Bitmap::new_rgba8(8, 8, vec![2; 256]).unwrap(); // 256 bytes
        let bmp3 = Bitmap::new_rgba8(8, 8, vec![3; 256]).unwrap(); // 256 bytes

        cache.insert(key1.clone(), bmp1);
        assert_eq!(cache.current_bytes(), 256);
        cache.insert(key2.clone(), bmp2); // Total 512, evicts key1
        assert_eq!(cache.current_bytes(), 256);
        assert!(cache.get(&key1).is_none());
        assert!(cache.get(&key2).is_some());

        cache.insert(key3.clone(), bmp3); // Total 512, evicts key2
        assert_eq!(cache.current_bytes(), 256);
        assert!(cache.get(&key2).is_none());
        assert!(cache.get(&key3).is_some());
    }

    #[test]
    fn mem_cache_single_entry_over_budget_not_cached() {
        let cache = MemCache::new(MemCacheConfig { max_bytes: 100 });
        let key = ThumbRequestKey::new("large.jpg", 1000, 100, 256);
        let bitmap = Bitmap::new_rgba8(10, 10, vec![255; 400]).unwrap(); // 400 bytes > 100 budget
        cache.insert(key.clone(), bitmap);
        assert!(cache.get(&key).is_none());
        assert_eq!(cache.current_bytes(), 0);
    }

    #[test]
    fn mem_cache_release_all() {
        let cache = MemCache::new(MemCacheConfig { max_bytes: 1024 });
        let key = ThumbRequestKey::new("test.jpg", 1000, 100, 256);
        let bitmap = Bitmap::new_rgba8(2, 2, vec![255; 16]).unwrap();
        cache.insert(key.clone(), bitmap);
        assert_eq!(cache.current_bytes(), 16);

        cache.release_all();
        assert_eq!(cache.current_bytes(), 0);
        assert!(cache.get(&key).is_none());
        assert_eq!(cache.metrics().current_bytes, 0);
    }

    #[test]
    fn mem_cache_metrics() {
        let cache = MemCache::new(MemCacheConfig { max_bytes: 1024 });
        let key = ThumbRequestKey::new("test.jpg", 1000, 100, 256);
        let bitmap = Bitmap::new_rgba8(2, 2, vec![255; 16]).unwrap();

        // Miss
        assert!(cache.get(&key).is_none());
        let m = cache.metrics();
        assert_eq!(m.miss_count, 1);
        assert_eq!(m.hit_count, 0);
        assert_eq!(m.total_requests, 1);
        assert_eq!(m.hit_rate(), 0.0);

        // Insert and hit
        cache.insert(key.clone(), bitmap);
        assert!(cache.get(&key).is_some());
        let m = cache.metrics();
        assert_eq!(m.hit_count, 1);
        assert_eq!(m.miss_count, 1);
        assert_eq!(m.total_requests, 2);
        assert!((m.hit_rate() - 0.5).abs() < 0.001);
    }

    #[test]
    fn mem_cache_key_hashing() {
        let key1 = ThumbRequestKey::new("test.jpg", 1000, 100, 256);
        let key2 = ThumbRequestKey::new("test.jpg", 1000, 100, 256);
        let key3 = ThumbRequestKey::new("test.jpg", 2000, 100, 256); // Different mtime
        let key4 = ThumbRequestKey::new("test.jpg", 1000, 100, 512); // Different dimension

        assert_eq!(key1, key2);
        assert_ne!(key1, key3);
        assert_ne!(key1, key4);

        // Test hashing consistency - use separate hashers for each key
        let mut hasher1 = std::collections::hash_map::DefaultHasher::new();
        key1.hash(&mut hasher1);
        let h1 = hasher1.finish();

        let mut hasher2 = std::collections::hash_map::DefaultHasher::new();
        key2.hash(&mut hasher2);
        let h2 = hasher2.finish();

        assert_eq!(h1, h2, "Equal keys should have equal hashes");
    }

    fn poison_mutex<T>(mutex: &Mutex<T>) {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = mutex.lock().unwrap();
            panic!("intentional test poison");
        }));
    }

    #[test]
    fn mem_cache_recovers_from_poisoned_locks() {
        let cache = MemCache::new(MemCacheConfig { max_bytes: 1024 });
        let key = ThumbRequestKey::new("poison.jpg", 1000, 100, 256);
        let bitmap = Bitmap::new_rgba8(2, 2, vec![255; 16]).unwrap();
        cache.insert(key.clone(), bitmap);

        poison_mutex(&cache.cache);
        poison_mutex(&cache.current_bytes);
        poison_mutex(&cache.metrics);

        // Simulate an inconsistent counter left by a panic mid-update.
        {
            let mut bytes = lock_unpoisoned(&cache.current_bytes);
            *bytes = 0;
        }

        assert!(cache.get(&key).is_some());
        assert!(cache.remove(&key).is_some()); // saturating_sub: no underflow panic
        assert_eq!(cache.current_bytes(), 0);
        cache.insert(key.clone(), Bitmap::new_rgba8(2, 2, vec![255; 16]).unwrap());
        assert_eq!(cache.len(), 1);
        assert!(!cache.is_empty());
        let metrics = cache.metrics();
        assert_eq!(metrics.max_bytes, 1024);
        cache.release_all();
        assert_eq!(cache.current_bytes(), 0);
        assert!(cache.is_empty());
    }
}
