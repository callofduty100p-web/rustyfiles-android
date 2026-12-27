#![forbid(unsafe_code)]
//! Thumbnails and byte-bounded caches for RustyFiles Android.
//!
//! This crate provides:
//! - Image decoding at reduced size with bounded pixel/memory caps and EXIF orientation handling
//! - Byte-bounded LRU memory cache (proposed 24 MB bitmap budget)
//! - Byte-bounded LRU disk cache with integrity checks and atomic writes
//! - Worker pool (2-3 low-priority threads) with priority, cancellation, and request coalescing
//! - MediaBridge hook for video thumbnails, audio covers, and APK icons
//! - Failure placeholders
//! - Low-memory cache release hook (< 50 ms target)

mod cache_disk;
mod cache_mem;
mod decode;
mod lock;
mod low_memory;
mod media_bridge;
mod metrics;
mod placeholder;
mod request;
mod worker;

pub use cache_disk::{DiskCache, DiskCacheConfig, DiskCacheEntry, DiskCacheMetrics};
pub use cache_mem::{MemCache, MemCacheConfig, MemCacheEntry, MemCacheMetrics, ThumbRequestKey};
pub use decode::{
    DecodeConfig, DecodeError, DecodedThumbnail, decode_image, decode_image_from_path,
};
pub use low_memory::{LowMemoryRegistry, ReleasableCache, register_low_memory_handler};
pub use media_bridge::{
    FakeMediaBridgeExt, MediaBridgeExt, MediaThumbnailSource, scale_bitmap_if_needed,
    validate_bitmap,
};
pub use metrics::CacheMetrics;
pub use placeholder::{PlaceholderKind, generate_placeholder};
pub use request::{
    CacheLevel, InFlightRequest, Priority, RequestQueue, ThumbRequest, ThumbResponse, ThumbSource,
};
pub use worker::{WorkerPool, WorkerPoolConfig};

use rfa_api::{Bitmap, CancelToken, MediaBridge, Platform};
use std::sync::Arc;

/// High-level thumbnail service combining memory cache, disk cache, worker pool, and MediaBridge.
pub struct ThumbnailService {
    mem_cache: Arc<MemCache>,
    disk_cache: Arc<DiskCache>,
    worker_pool: WorkerPool,
    media_bridge: Option<Arc<dyn MediaBridge>>,
    low_memory_registry: Arc<LowMemoryRegistry>,
}

/// Configuration for the thumbnail service.
#[derive(Clone, Debug)]
pub struct ThumbnailServiceConfig {
    /// Maximum pixel dimensions for decoded thumbnails (e.g., 256x256).
    pub max_thumb_px: u32,
    /// Memory cache byte budget (default: 24 MiB).
    pub mem_cache_bytes: usize,
    /// Disk cache byte budget (default: 100 MiB).
    pub disk_cache_bytes: usize,
    /// Number of worker threads (2-3, default: 2).
    pub worker_threads: usize,
    /// Disk cache directory.
    pub cache_dir: std::path::PathBuf,
}

impl Default for ThumbnailServiceConfig {
    fn default() -> Self {
        Self {
            max_thumb_px: 256,
            mem_cache_bytes: 24 * 1024 * 1024,
            disk_cache_bytes: 100 * 1024 * 1024,
            worker_threads: 2,
            cache_dir: std::path::PathBuf::from("thumb_cache"),
        }
    }
}

impl ThumbnailService {
    /// Creates a new thumbnail service with the given configuration and platform.
    ///
    /// The `Err` variant (`ThumbServiceError`) can carry `WorkerPoolError`, which
    /// carries a `ThumbRequest` — clippy flags `result_large_err`. Boxing would
    /// change the public error enum, so this lint is intentionally allowed.
    #[allow(clippy::result_large_err)]
    pub fn new(
        config: ThumbnailServiceConfig,
        platform: &dyn Platform,
    ) -> Result<Self, ThumbServiceError> {
        let mem_cache = Arc::new(MemCache::new(MemCacheConfig {
            max_bytes: config.mem_cache_bytes,
        }));
        let disk_cache = Arc::new(DiskCache::new(DiskCacheConfig {
            max_bytes: config.disk_cache_bytes,
            root_dir: config.cache_dir.clone(),
        })?);
        let low_memory_registry = Arc::new(LowMemoryRegistry::new());
        let worker_pool = WorkerPool::new(WorkerPoolConfig {
            thread_count: config.worker_threads,
            max_thumb_px: config.max_thumb_px,
            mem_cache: Arc::clone(&mem_cache),
            disk_cache: Arc::clone(&disk_cache),
            low_memory_registry: Arc::clone(&low_memory_registry),
            media_bridge: None,
        });

        // Register low-memory handler
        let mem_cache_clone = Arc::clone(&mem_cache);
        let disk_cache_clone = Arc::clone(&disk_cache);
        let low_memory_registry_clone = Arc::clone(&low_memory_registry);
        platform.on_low_memory(Box::new(move || {
            low_memory_registry_clone.release_all();
            // Memory cache release is instant; disk cache metadata release is also fast.
            // The 50 ms target is for the full release including disk metadata.
            mem_cache_clone.release_all();
            disk_cache_clone.release_metadata();
        }));

        let worker_pool = worker_pool?;
        Ok(Self {
            mem_cache,
            disk_cache,
            worker_pool,
            media_bridge: None,
            low_memory_registry,
        })
    }

    /// Sets the MediaBridge for video/audio/APK thumbnails.
    pub fn set_media_bridge(&mut self, bridge: Arc<dyn MediaBridge>) {
        self.media_bridge = Some(Arc::clone(&bridge));
        self.worker_pool.set_media_bridge(bridge);
    }

    /// Requests a thumbnail for the given source.
    ///
    /// Returns a receiver for the thumbnail response. The request is prioritized
    /// and may be coalesced with in-flight requests for the same key.
    pub fn request_thumbnail(
        &self,
        key: ThumbRequestKey,
        source: ThumbSource,
        priority: Priority,
        cancel: CancelToken,
    ) -> crossbeam_channel::Receiver<ThumbResponse> {
        let (tx, rx) = crossbeam_channel::bounded(1);
        let request = ThumbRequest {
            key,
            source,
            priority,
            cancel,
            response_tx: tx,
        };
        self.worker_pool.submit(request);
        rx
    }

    /// Gets a thumbnail from the memory cache synchronously (for immediate hits).
    pub fn get_mem_cached(&self, key: &ThumbRequestKey) -> Option<Bitmap> {
        self.mem_cache.get(key).map(|e| e.bitmap.clone())
    }

    /// Returns memory cache metrics.
    pub fn mem_metrics(&self) -> MemCacheMetrics {
        self.mem_cache.metrics()
    }

    /// Returns disk cache metrics.
    pub fn disk_metrics(&self) -> DiskCacheMetrics {
        self.disk_cache.metrics()
    }

    /// Returns combined cache metrics.
    pub fn metrics(&self) -> CacheMetrics {
        CacheMetrics {
            mem: self.mem_metrics(),
            disk: self.disk_metrics(),
        }
    }

    /// Releases all caches (called on low-memory event).
    pub fn release_all(&self) {
        self.low_memory_registry.release_all();
        self.mem_cache.release_all();
        self.disk_cache.release_metadata();
    }

    /// Shuts down the worker pool.
    pub fn shutdown(self) {
        self.worker_pool.shutdown();
    }
}

/// Error type for thumbnail service initialization.
#[derive(Debug, thiserror::Error)]
pub enum ThumbServiceError {
    #[error("Disk cache initialization failed: {0}")]
    DiskCache(#[from] cache_disk::DiskCacheError),
    #[error("Worker pool initialization failed: {0}")]
    WorkerPool(#[from] worker::WorkerPoolError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media_bridge::FakeMediaBridgeExt;
    use rfa_api::{CancelToken, MediaBridge, Platform};
    use rfa_mock::fakes::FakePlatform;
    use std::sync::Arc;
    use tempfile::tempdir;

    #[test]
    fn thumbnail_service_creation_and_basic_request() {
        let dir = tempdir().unwrap();
        let platform = FakePlatform::new();
        let config = ThumbnailServiceConfig {
            cache_dir: dir.path().to_path_buf(),
            worker_threads: 1,
            ..Default::default()
        };
        let service = ThumbnailService::new(config, &platform).unwrap();

        // Test with a fake media bridge
        let media_bridge = Arc::new(FakeMediaBridgeExt::new());
        let mut service = service;
        service.set_media_bridge(Arc::clone(&media_bridge) as Arc<dyn MediaBridge>);

        let key = ThumbRequestKey::new("test://image.jpg", 1000, 100, 256);
        let rx = service.request_thumbnail(
            key.clone(),
            ThumbSource::MediaBridge {
                uri: "test://image.jpg".into(),
            },
            Priority::Normal,
            CancelToken::new(),
        );

        let response = rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap();
        assert!(response.bitmap.is_some());
        let bitmap = response.bitmap.unwrap();
        assert_eq!(bitmap.width(), 2);
        assert_eq!(bitmap.height(), 2);
    }

    #[test]
    fn low_memory_release_works() {
        let dir = tempdir().unwrap();
        let platform = FakePlatform::new();
        let config = ThumbnailServiceConfig {
            cache_dir: dir.path().to_path_buf(),
            worker_threads: 1,
            ..Default::default()
        };
        let service = ThumbnailService::new(config, &platform).unwrap();

        // Register a callback and verify it's called
        let callback_called = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cb = callback_called.clone();
        platform.on_low_memory(Box::new(move || {
            cb.store(true, std::sync::atomic::Ordering::SeqCst);
        }));

        platform.trigger_low_memory();
        assert!(callback_called.load(std::sync::atomic::Ordering::SeqCst));

        // Service release_all should also work
        service.release_all();
        assert_eq!(service.mem_metrics().current_bytes, 0);
    }
}
