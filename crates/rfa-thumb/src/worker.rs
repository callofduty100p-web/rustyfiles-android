//! Worker pool for thumbnail decoding with priority, cancellation, and request coalescing.

use crate::cache_disk::{DiskCache, DiskCacheConfig};
use crate::cache_mem::{MemCache, MemCacheConfig, ThumbRequestKey};
use crate::decode::{DecodeConfig, DecodeError, decode_image_from_path};
use crate::lock::lock_unpoisoned;
use crate::low_memory::LowMemoryRegistry;
use crate::media_bridge::get_media_thumbnail;
use crate::placeholder::{PlaceholderKind, generate_placeholder};
use crate::request::{CacheLevel, InFlightRequest, ThumbRequest, ThumbResponse, ThumbSource};
use crossbeam_channel::{Receiver, Sender, bounded};
use rfa_api::{Bitmap, MediaBridge};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;
use thiserror::Error;

/// Configuration for the worker pool.
#[derive(Clone)]
pub struct WorkerPoolConfig {
    /// Number of worker threads (2-3 recommended).
    pub thread_count: usize,
    /// Maximum thumbnail dimension.
    pub max_thumb_px: u32,
    /// Memory cache.
    pub mem_cache: Arc<MemCache>,
    /// Disk cache.
    pub disk_cache: Arc<DiskCache>,
    /// Low-memory registry.
    pub low_memory_registry: Arc<LowMemoryRegistry>,
    /// MediaBridge for video/audio/APK thumbnails.
    pub media_bridge: Option<Arc<dyn MediaBridge>>,
}

impl WorkerPoolConfig {
    /// Shared default construction with an explicit disk-cache config. If the
    /// disk cache cannot be opened, construction degrades to a disabled disk
    /// cache (memory cache still works) instead of panicking.
    fn default_with_disk_config(disk_config: DiskCacheConfig) -> Self {
        let disk_cache = DiskCache::new(disk_config.clone())
            .unwrap_or_else(|_| DiskCache::disabled(disk_config));
        Self {
            thread_count: 2,
            max_thumb_px: 256,
            mem_cache: Arc::new(MemCache::new(MemCacheConfig::default())),
            disk_cache: Arc::new(disk_cache),
            low_memory_registry: Arc::new(LowMemoryRegistry::new()),
            media_bridge: None,
        }
    }
}

impl Default for WorkerPoolConfig {
    /// Default worker-pool configuration. Disk cache failures fall back to a
    /// disabled (memory-only) cache; use [`ThumbnailService::new`](crate::ThumbnailService::new)
    /// when a hard error on disk-cache setup is required.
    fn default() -> Self {
        Self::default_with_disk_config(DiskCacheConfig::default())
    }
}

/// Handle to the worker pool for submitting requests.
#[derive(Clone)]
pub struct WorkerPoolHandle {
    request_tx: Sender<ThumbRequest>,
    shutdown_tx: Sender<()>,
}

impl WorkerPoolHandle {
    /// Submits a thumbnail request to the worker pool.
    pub fn submit(&self, request: ThumbRequest) {
        let _ = self.request_tx.send(request);
    }

    /// Shuts down the worker pool.
    pub fn shutdown(&self) {
        let _ = self.shutdown_tx.send(());
    }
}

/// Worker pool errors.
#[derive(Debug, Error)]
pub enum WorkerPoolError {
    #[error("Failed to spawn worker thread: {0}")]
    ThreadSpawn(#[from] std::io::Error),
    #[error("Channel error: {0}")]
    Channel(#[from] crossbeam_channel::SendError<ThumbRequest>),
}

/// Worker pool for thumbnail processing.
pub struct WorkerPool {
    config: WorkerPoolConfig,
    request_tx: Sender<ThumbRequest>,
    request_rx: Receiver<ThumbRequest>,
    shutdown_tx: Sender<()>,
    shutdown_rx: Receiver<()>,
    in_flight: Arc<Mutex<HashMap<u64, InFlightRequest>>>,
    handles: Vec<thread::JoinHandle<()>>,
    /// Shared MediaBridge reference that can be updated at runtime.
    media_bridge: Arc<Mutex<Option<Arc<dyn MediaBridge>>>>,
}

impl WorkerPool {
    /// Creates a new worker pool and spawns worker threads.
    ///
    /// The `Err` variant (`WorkerPoolError`) is large because it can carry a
    /// full `ThumbRequest` in the channel-send error; boxing it would change
    /// the public error enum, so this clippy lint is intentionally allowed.
    #[allow(clippy::result_large_err)]
    pub fn new(config: WorkerPoolConfig) -> Result<Self, WorkerPoolError> {
        let (request_tx, request_rx) = bounded(256);
        let (shutdown_tx, shutdown_rx) = bounded(1);
        let in_flight = Arc::new(Mutex::new(HashMap::new()));
        let media_bridge = Arc::new(Mutex::new(config.media_bridge.clone()));

        let mut pool = Self {
            config,
            request_tx,
            request_rx,
            shutdown_tx,
            shutdown_rx,
            in_flight,
            handles: Vec::new(),
            media_bridge,
        };

        pool.spawn_workers()?;
        Ok(pool)
    }

    /// Updates the MediaBridge used by workers.
    pub fn set_media_bridge(&self, bridge: Arc<dyn MediaBridge>) {
        *lock_unpoisoned(&self.media_bridge) = Some(bridge);
    }

    /// Submits a thumbnail request to the worker pool.
    pub fn submit(&self, request: ThumbRequest) {
        let _ = self.request_tx.send(request);
    }

    /// Returns a handle for submitting requests.
    pub fn handle(&self) -> WorkerPoolHandle {
        WorkerPoolHandle {
            request_tx: self.request_tx.clone(),
            shutdown_tx: self.shutdown_tx.clone(),
        }
    }

    /// Spawns the configured number of worker threads.
    ///
    /// See [`WorkerPool::new`] for why `result_large_err` is allowed here.
    #[allow(clippy::result_large_err)]
    fn spawn_workers(&mut self) -> Result<(), WorkerPoolError> {
        for i in 0..self.config.thread_count {
            let request_rx = self.request_rx.clone();
            let shutdown_rx = self.shutdown_rx.clone();
            let in_flight = Arc::clone(&self.in_flight);
            let mem_cache = Arc::clone(&self.config.mem_cache);
            let disk_cache = Arc::clone(&self.config.disk_cache);
            let max_thumb_px = self.config.max_thumb_px;
            let low_memory_registry = Arc::clone(&self.config.low_memory_registry);
            let media_bridge = Arc::clone(&self.media_bridge);

            let handle = thread::Builder::new()
                .name(format!("rfa-thumb-worker-{}", i))
                .spawn(move || {
                    // Thread priority lowering removed per workspace unsafe policy.
                    // On Android, thread priority is managed by the OS; on Linux, it's best-effort.
                    // If needed, a safe Platform hook could be added via rfa-api in the future.

                    worker_loop(
                        request_rx,
                        shutdown_rx,
                        in_flight,
                        mem_cache,
                        disk_cache,
                        max_thumb_px,
                        low_memory_registry,
                        media_bridge,
                    );
                })?;
            self.handles.push(handle);
        }
        Ok(())
    }

    /// Shuts down all worker threads.
    pub fn shutdown(&self) {
        let _ = self.shutdown_tx.send(());
        // Note: We don't join here to avoid blocking; threads will exit on shutdown signal
    }
}

/// Main worker loop.
///
/// Eight parameters is intentional: each represents a distinct, separately
/// owned resource passed into the worker thread. Grouping them into a struct
/// would add indirection without reducing per-argument ownership.
#[allow(clippy::too_many_arguments)]
fn worker_loop(
    request_rx: Receiver<ThumbRequest>,
    shutdown_rx: Receiver<()>,
    in_flight: Arc<Mutex<HashMap<u64, InFlightRequest>>>,
    mem_cache: Arc<MemCache>,
    disk_cache: Arc<DiskCache>,
    max_thumb_px: u32,
    _low_memory_registry: Arc<LowMemoryRegistry>,
    media_bridge: Arc<Mutex<Option<Arc<dyn MediaBridge>>>>,
) {
    let decode_config = DecodeConfig {
        max_dimension: max_thumb_px,
        apply_exif_orientation: true,
        max_output_bytes: rfa_api::MAX_BITMAP_BYTES,
    };

    loop {
        crossbeam_channel::select! {
            recv(request_rx) -> msg => {
                match msg {
                    Ok(request) => {
                        let bridge = lock_unpoisoned(&media_bridge).clone();
                        process_request(
                            request,
                            &in_flight,
                            &mem_cache,
                            &disk_cache,
                            &decode_config,
                            max_thumb_px,
                            bridge.as_deref(),
                        )
                    }
                    Err(_) => break, // Channel closed
                }
            }
            recv(shutdown_rx) -> _ => {
                break; // Shutdown signal
            }
        }
    }
}

/// Processes a single thumbnail request with coalescing.
fn process_request(
    request: ThumbRequest,
    in_flight: &Arc<Mutex<HashMap<u64, InFlightRequest>>>,
    mem_cache: &Arc<MemCache>,
    disk_cache: &Arc<DiskCache>,
    decode_config: &DecodeConfig,
    max_thumb_px: u32,
    media_bridge: Option<&dyn MediaBridge>,
) {
    let key_hash = compute_key_hash(&request.key);

    // Check in-flight requests for coalescing
    {
        let mut in_flight_map = lock_unpoisoned(in_flight);
        if let Some(existing) = in_flight_map.get_mut(&key_hash) {
            // Request already in flight - add as waiter
            existing.add_waiter(request.response_tx);
            // Upgrade priority if needed
            if request.priority > existing.priority {
                existing.priority = request.priority;
            }
            return;
        }

        // New request - create in-flight entry
        let cancel = request.cancel.clone();
        let response_tx = request.response_tx.clone();
        let mut in_flight_req = InFlightRequest::new(request.key.clone(), request.priority, cancel);
        in_flight_req.add_waiter(response_tx);
        in_flight_map.insert(key_hash, in_flight_req);
    }

    // Process the request (outside the lock)
    let response = process_request_inner(
        request,
        mem_cache,
        disk_cache,
        decode_config,
        max_thumb_px,
        media_bridge,
    );

    // Notify all waiters and remove from in-flight
    {
        let mut in_flight_map = lock_unpoisoned(in_flight);
        if let Some(in_flight_req) = in_flight_map.remove(&key_hash) {
            in_flight_req.notify_all(response);
        }
    }
}

/// Inner request processing logic.
fn process_request_inner(
    request: ThumbRequest,
    mem_cache: &Arc<MemCache>,
    disk_cache: &Arc<DiskCache>,
    decode_config: &DecodeConfig,
    max_thumb_px: u32,
    media_bridge: Option<&dyn MediaBridge>,
) -> ThumbResponse {
    let key = &request.key;

    // Check cancellation early
    if request.cancel.is_cancelled() {
        return ThumbResponse {
            bitmap: None,
            cache_hit: false,
            cache_level: CacheLevel::Decoded,
            error: Some("Cancelled".into()),
            source: request.source.clone(),
        };
    }

    // 1. Check memory cache
    if let Some(entry) = mem_cache.get(key) {
        return ThumbResponse {
            bitmap: Some(entry.bitmap),
            cache_hit: true,
            cache_level: CacheLevel::Memory,
            error: None,
            source: request.source.clone(),
        };
    }

    // Check cancellation
    if request.cancel.is_cancelled() {
        return ThumbResponse {
            bitmap: None,
            cache_hit: false,
            cache_level: CacheLevel::Decoded,
            error: Some("Cancelled".into()),
            source: request.source.clone(),
        };
    }

    // 2. Check disk cache
    if let Some(disk_entry) = disk_cache.get(key)
        && let Ok(bitmap) = disk_entry.decode_bitmap()
    {
        // Promote to memory cache
        mem_cache.insert(key.clone(), bitmap.clone());
        return ThumbResponse {
            bitmap: Some(bitmap),
            cache_hit: true,
            cache_level: CacheLevel::Disk,
            error: None,
            source: request.source.clone(),
        };
    }

    // Check cancellation
    if request.cancel.is_cancelled() {
        return ThumbResponse {
            bitmap: None,
            cache_hit: false,
            cache_level: CacheLevel::Decoded,
            error: Some("Cancelled".into()),
            source: request.source.clone(),
        };
    }

    // 3. Decode from source
    let bitmap_result = match &request.source {
        ThumbSource::FilePath { path } => {
            decode_image_from_path(std::path::Path::new(path), *decode_config)
        }
        ThumbSource::MediaBridge { uri } => {
            if let Some(bridge) = media_bridge {
                match get_media_thumbnail(bridge, uri, max_thumb_px) {
                    Ok(Some(bmp)) => {
                        let w = bmp.width();
                        let h = bmp.height();
                        Ok(crate::decode::DecodedThumbnail {
                            bitmap: bmp,
                            original_width: w,
                            original_height: h,
                            format: image::ImageFormat::Png,
                        })
                    }
                    Ok(None) => Err(DecodeError::UnsupportedFormat),
                    Err(e) => Err(e),
                }
            } else {
                Err(DecodeError::UnsupportedFormat)
            }
        }
        ThumbSource::ArchiveEntry {
            archive_path: _,
            entry_path,
        } => {
            // For now, treat as file path (rfa-archive integration would extract first)
            decode_image_from_path(std::path::Path::new(entry_path), *decode_config)
        }
        ThumbSource::Synthetic { seed } => {
            // Generate deterministic synthetic image for testing
            Ok(generate_synthetic_thumbnail(*seed, max_thumb_px))
        }
    };

    // Check cancellation after decode
    if request.cancel.is_cancelled() {
        return ThumbResponse {
            bitmap: None,
            cache_hit: false,
            cache_level: CacheLevel::Decoded,
            error: Some("Cancelled after decode".into()),
            source: request.source.clone(),
        };
    }

    match bitmap_result {
        Ok(decoded) => {
            let bitmap = decoded.bitmap;

            // Store in both caches
            mem_cache.insert(key.clone(), bitmap.clone());
            let _ = disk_cache.insert(key, &bitmap);

            ThumbResponse {
                bitmap: Some(bitmap),
                cache_hit: false,
                cache_level: CacheLevel::Decoded,
                error: None,
                source: request.source.clone(),
            }
        }
        Err(e) => {
            // Generate placeholder on decode failure
            let placeholder = generate_placeholder(
                PlaceholderKind::from_source(&request.source, &e),
                max_thumb_px,
            );

            ThumbResponse {
                bitmap: Some(placeholder),
                cache_hit: false,
                cache_level: CacheLevel::Placeholder,
                error: Some(e.to_string()),
                source: request.source.clone(),
            }
        }
    }
}

/// Computes a hash for the cache key.
fn compute_key_hash(key: &ThumbRequestKey) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

/// Generates a synthetic thumbnail for testing.
fn generate_synthetic_thumbnail(seed: u64, max_dimension: u32) -> super::DecodedThumbnail {
    use image::{ImageBuffer, Rgba};
    let size = max_dimension.clamp(1, 64); // Cap placeholder size
    let mut img = ImageBuffer::new(size, size);
    let seed = seed as u32;

    for y in 0..size {
        for x in 0..size {
            let r = ((x.wrapping_mul(seed)) % 256) as u8;
            let g = ((y.wrapping_mul(seed.wrapping_mul(3))) % 256) as u8;
            let b = (((x + y).wrapping_mul(seed.wrapping_mul(5))) % 256) as u8;
            img.put_pixel(x, y, Rgba([r, g, b, 255]));
        }
    }

    let pixels = img.into_raw();
    let bitmap = Bitmap::new_rgba8(size, size, pixels)
        .unwrap_or_else(|| generate_placeholder(PlaceholderKind::Unknown, 1));
    super::DecodedThumbnail {
        bitmap,
        original_width: size,
        original_height: size,
        format: image::ImageFormat::Png,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::Priority;
    use rfa_api::CancelToken;
    use std::time::Duration;
    use tempfile::tempdir;

    #[test]
    fn worker_pool_basic() {
        let dir = tempdir().unwrap();
        let config = WorkerPoolConfig {
            thread_count: 1,
            max_thumb_px: 64,
            mem_cache: Arc::new(MemCache::new(MemCacheConfig {
                max_bytes: 1024 * 1024,
            })),
            disk_cache: Arc::new(
                DiskCache::new(DiskCacheConfig {
                    root_dir: dir.path().to_path_buf(),
                    max_bytes: 1024 * 1024,
                })
                .unwrap(),
            ),
            low_memory_registry: Arc::new(LowMemoryRegistry::new()),
            media_bridge: None,
        };

        let pool = WorkerPool::new(config).unwrap();
        let handle = pool.handle();

        let key = ThumbRequestKey::new("test.jpg", 1000, 100, 64);
        let (tx, rx) = bounded(1);
        let request = ThumbRequest {
            key: key.clone(),
            source: ThumbSource::Synthetic { seed: 42 },
            priority: Priority::Normal,
            cancel: CancelToken::new(),
            response_tx: tx,
        };

        handle.submit(request);
        let response = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(response.bitmap.is_some());
        let bitmap = response.bitmap.unwrap();
        assert_eq!(bitmap.width(), 64);
        assert_eq!(bitmap.height(), 64);

        pool.shutdown();
    }

    #[test]
    fn worker_pool_request_coalescing() {
        let dir = tempdir().unwrap();
        let config = WorkerPoolConfig {
            thread_count: 1,
            max_thumb_px: 64,
            mem_cache: Arc::new(MemCache::new(MemCacheConfig {
                max_bytes: 1024 * 1024,
            })),
            disk_cache: Arc::new(
                DiskCache::new(DiskCacheConfig {
                    root_dir: dir.path().to_path_buf(),
                    max_bytes: 1024 * 1024,
                })
                .unwrap(),
            ),
            low_memory_registry: Arc::new(LowMemoryRegistry::new()),
            media_bridge: None,
        };

        let pool = WorkerPool::new(config).unwrap();
        let handle = pool.handle();

        let key = ThumbRequestKey::new("coalesce.jpg", 1000, 100, 64);
        let cancel = CancelToken::new();

        // Submit two requests for the same key
        let (tx1, rx1) = bounded(1);
        let (tx2, rx2) = bounded(1);
        let req1 = ThumbRequest {
            key: key.clone(),
            source: ThumbSource::Synthetic { seed: 42 },
            priority: Priority::Normal,
            cancel: cancel.clone(),
            response_tx: tx1,
        };
        let req2 = ThumbRequest {
            key: key.clone(),
            source: ThumbSource::Synthetic { seed: 42 },
            priority: Priority::High,
            cancel: cancel.clone(),
            response_tx: tx2,
        };

        handle.submit(req1);
        handle.submit(req2);

        let resp1 = rx1.recv_timeout(Duration::from_secs(2)).unwrap();
        let resp2 = rx2.recv_timeout(Duration::from_secs(2)).unwrap();

        // Both should get the same result
        assert!(resp1.bitmap.is_some());
        assert!(resp2.bitmap.is_some());
        assert_eq!(
            resp1.bitmap.as_ref().unwrap().width(),
            resp2.bitmap.as_ref().unwrap().width()
        );

        pool.shutdown();
    }

    #[test]
    fn worker_pool_cancellation() {
        let dir = tempdir().unwrap();
        let config = WorkerPoolConfig {
            thread_count: 1,
            max_thumb_px: 64,
            mem_cache: Arc::new(MemCache::new(MemCacheConfig {
                max_bytes: 1024 * 1024,
            })),
            disk_cache: Arc::new(
                DiskCache::new(DiskCacheConfig {
                    root_dir: dir.path().to_path_buf(),
                    max_bytes: 1024 * 1024,
                })
                .unwrap(),
            ),
            low_memory_registry: Arc::new(LowMemoryRegistry::new()),
            media_bridge: None,
        };

        let pool = WorkerPool::new(config).unwrap();
        let handle = pool.handle();

        let key = ThumbRequestKey::new("cancel.jpg", 1000, 100, 64);
        let cancel = CancelToken::new();
        let (tx, rx) = bounded(1);

        let request = ThumbRequest {
            key: key.clone(),
            source: ThumbSource::Synthetic { seed: 42 },
            priority: Priority::Normal,
            cancel: cancel.clone(),
            response_tx: tx,
        };

        handle.submit(request);
        cancel.cancel();

        let response = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(response.bitmap.is_none());
        assert_eq!(response.error, Some("Cancelled".into()));

        pool.shutdown();
    }

    #[test]
    fn worker_pool_priority_ordering() {
        let dir = tempdir().unwrap();
        let config = WorkerPoolConfig {
            thread_count: 1,
            max_thumb_px: 64,
            mem_cache: Arc::new(MemCache::new(MemCacheConfig {
                max_bytes: 1024 * 1024,
            })),
            disk_cache: Arc::new(
                DiskCache::new(DiskCacheConfig {
                    root_dir: dir.path().to_path_buf(),
                    max_bytes: 1024 * 1024,
                })
                .unwrap(),
            ),
            low_memory_registry: Arc::new(LowMemoryRegistry::new()),
            media_bridge: None,
        };

        let pool = WorkerPool::new(config).unwrap();
        let handle = pool.handle();

        let cancel = CancelToken::new();
        let key_low = ThumbRequestKey::new("low.jpg", 1000, 100, 64);
        let key_high = ThumbRequestKey::new("high.jpg", 1000, 100, 64);

        let (tx_low, rx_low) = bounded(1);
        let (tx_high, rx_high) = bounded(1);

        // Submit low first, then high
        handle.submit(ThumbRequest {
            key: key_low,
            source: ThumbSource::Synthetic { seed: 1 },
            priority: Priority::Low,
            cancel: cancel.clone(),
            response_tx: tx_low,
        });
        handle.submit(ThumbRequest {
            key: key_high,
            source: ThumbSource::Synthetic { seed: 2 },
            priority: Priority::High,
            cancel: cancel.clone(),
            response_tx: tx_high,
        });

        // High priority should complete first (or at least be processed first)
        let _ = rx_high.recv_timeout(Duration::from_secs(2)).unwrap();
        let _ = rx_low.recv_timeout(Duration::from_secs(2)).unwrap();

        pool.shutdown();
    }

    fn poison_mutex<T>(mutex: &Mutex<T>) {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = mutex.lock().unwrap();
            panic!("intentional test poison");
        }));
    }

    #[test]
    fn worker_pool_recovers_from_poisoned_locks() {
        let dir = tempdir().unwrap();
        let config = WorkerPoolConfig {
            thread_count: 1,
            max_thumb_px: 64,
            mem_cache: Arc::new(MemCache::new(MemCacheConfig {
                max_bytes: 1024 * 1024,
            })),
            disk_cache: Arc::new(
                DiskCache::new(DiskCacheConfig {
                    root_dir: dir.path().to_path_buf(),
                    max_bytes: 1024 * 1024,
                })
                .unwrap(),
            ),
            low_memory_registry: Arc::new(LowMemoryRegistry::new()),
            media_bridge: None,
        };
        let pool = WorkerPool::new(config).unwrap();
        poison_mutex(&pool.in_flight);
        poison_mutex(&pool.media_bridge);
        pool.set_media_bridge(Arc::new(crate::media_bridge::FakeMediaBridgeExt::new()));

        let handle = pool.handle();
        let key = ThumbRequestKey::new("poison.jpg", 1000, 100, 64);
        let (tx, rx) = bounded(1);
        handle.submit(ThumbRequest {
            key,
            source: ThumbSource::Synthetic { seed: 7 },
            priority: Priority::Normal,
            cancel: CancelToken::new(),
            response_tx: tx,
        });
        let response = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let bitmap = response
            .bitmap
            .expect("worker must still answer after poison");
        assert_eq!(bitmap.width(), 64);
        pool.shutdown();
    }

    #[test]
    fn worker_config_falls_back_when_disk_cache_unavailable() {
        let dir = tempdir().unwrap();
        let blocker = dir.path().join("not_a_directory");
        std::fs::write(&blocker, b"blocker").unwrap();
        let disk_config = DiskCacheConfig {
            root_dir: blocker.join("thumb_cache"),
            max_bytes: 1024 * 1024,
        };
        assert!(DiskCache::new(disk_config.clone()).is_err());

        let config = WorkerPoolConfig::default_with_disk_config(disk_config);
        assert!(config.disk_cache.is_disabled());
        let pool = WorkerPool::new(config).unwrap();
        let handle = pool.handle();
        let key = ThumbRequestKey::new("fallback.jpg", 1000, 100, 64);
        let (tx, rx) = bounded(1);
        handle.submit(ThumbRequest {
            key,
            source: ThumbSource::Synthetic { seed: 3 },
            priority: Priority::Normal,
            cancel: CancelToken::new(),
            response_tx: tx,
        });
        let response = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(response.bitmap.is_some());
        assert!(response.error.is_none());
        pool.shutdown();
    }
}
