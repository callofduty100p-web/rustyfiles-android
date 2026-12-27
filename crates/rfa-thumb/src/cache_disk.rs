//! Byte-bounded LRU disk cache with integrity checks and atomic writes.

use rfa_api::Bitmap;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;
use xxhash_rust::xxh3::xxh3_64;

use crate::cache_mem::ThumbRequestKey;
use crate::lock::lock_unpoisoned;

/// Converts a `Duration` to milliseconds since the epoch, saturating at
/// `u64::MAX` instead of wrapping/truncating for extreme clocks.
fn duration_millis(duration: std::time::Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// Converts an absolute time to milliseconds since `UNIX_EPOCH`. A clock set
/// before 1970 (pre-epoch / reverse `duration_since`) yields `0` rather than
/// panicking.
fn unix_millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(duration_millis)
        .unwrap_or(0)
}

/// Current wall-clock time in milliseconds since `UNIX_EPOCH`, panic-free for
/// pre-epoch or out-of-range clocks.
fn now_unix_ms() -> u64 {
    unix_millis(SystemTime::now())
}

/// Configuration for the disk cache.
#[derive(Clone, Debug)]
pub struct DiskCacheConfig {
    /// Maximum total bytes for all cached entries (including metadata).
    pub max_bytes: usize,
    /// Root directory for cache files.
    pub root_dir: PathBuf,
}

impl Default for DiskCacheConfig {
    fn default() -> Self {
        Self {
            max_bytes: 100 * 1024 * 1024, // 100 MiB default
            root_dir: PathBuf::from("thumb_cache"),
        }
    }
}

/// On-disk cache entry format.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiskCacheEntry {
    /// Key hash for verification.
    pub key_hash: u64,
    /// Source modification time for invalidation.
    pub mtime_ms: i64,
    /// Source file size for invalidation.
    pub size: u64,
    /// Target max dimension.
    pub max_dimension: u32,
    /// Encoded bitmap data (PNG for compact storage).
    pub encoded_data: Vec<u8>,
    /// Bitmap width.
    pub width: u32,
    /// Bitmap height.
    pub height: u32,
    /// Creation timestamp (for LRU ordering).
    pub created_ms: u64,
    /// Last access timestamp (for LRU ordering).
    pub last_access_ms: u64,
    /// Checksum of encoded_data (xxh3).
    pub checksum: u64,
}

impl DiskCacheEntry {
    /// Creates a new entry from a bitmap and key.
    pub fn new(key: &ThumbRequestKey, bitmap: &Bitmap) -> Result<Self, DiskCacheError> {
        let encoded = encode_bitmap_png(bitmap)?;
        let now = now_unix_ms();
        let key_hash = compute_key_hash(key);
        let checksum = xxh3_64(&encoded);

        Ok(Self {
            key_hash,
            mtime_ms: key.mtime_ms,
            size: key.size,
            max_dimension: key.max_dimension,
            encoded_data: encoded,
            width: bitmap.width(),
            height: bitmap.height(),
            created_ms: now,
            last_access_ms: now,
            checksum,
        })
    }

    /// Verifies the entry integrity.
    pub fn verify(&self) -> bool {
        let computed = xxh3_64(&self.encoded_data);
        computed == self.checksum
    }

    /// Decodes the bitmap from encoded data.
    pub fn decode_bitmap(&self) -> Result<Bitmap, DiskCacheError> {
        if !self.verify() {
            return Err(DiskCacheError::ChecksumMismatch);
        }
        decode_bitmap_png(&self.encoded_data, self.width, self.height)
    }

    /// Updates the last access time.
    pub fn touch(&mut self) {
        self.last_access_ms = now_unix_ms();
    }

    /// Returns the total size of this entry on disk (approximate).
    pub fn disk_size(&self) -> usize {
        // bincode serialized size + file system overhead estimate
        self.encoded_data.len() + 256 // metadata overhead
    }
}

/// Disk cache metrics.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct DiskCacheMetrics {
    pub current_bytes: usize,
    pub max_bytes: usize,
    pub entry_count: usize,
    pub hit_count: u64,
    pub miss_count: u64,
    pub eviction_count: u64,
    pub corruption_count: u64,
    pub total_requests: u64,
}

impl DiskCacheMetrics {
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

/// Errors for disk cache operations.
#[derive(Debug, Error)]
pub enum DiskCacheError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    Serde(#[from] bincode::Error),
    #[error("PNG encode/decode error: {0}")]
    Png(image::ImageError),
    #[error("PNG encode/decode error: {0}")]
    PngFormat(String),
    #[error("Checksum mismatch - entry corrupted")]
    ChecksumMismatch,
    #[error("Entry not found")]
    NotFound,
    #[error("Cache directory not found")]
    CacheDirNotFound,
    #[error("Atomic write failed: {0}")]
    AtomicWrite(String),
}

impl From<image::ImageError> for DiskCacheError {
    fn from(err: image::ImageError) -> Self {
        DiskCacheError::Png(err)
    }
}

/// Byte-bounded LRU disk cache.
#[derive(Debug)]
pub struct DiskCache {
    config: DiskCacheConfig,
    index: Mutex<DiskCacheIndex>,
    metrics: Mutex<DiskCacheMetrics>,
    /// `false` for a degraded, disk-I/O-free cache created as a fallback when
    /// the cache directory is unavailable.
    enabled: bool,
}

/// In-memory index of disk cache entries.
#[derive(Default, Debug)]
struct DiskCacheIndex {
    entries: std::collections::HashMap<u64, IndexEntry>,
    total_bytes: usize,
    max_bytes: usize,
    access_clock: u64,
}

#[derive(Clone, Debug)]
struct IndexEntry {
    key_hash: u64,
    file_name: String,
    disk_size: usize,
    last_access_ms: u64,
    mtime_ms: i64,
    size: u64,
    max_dimension: u32,
}

impl DiskCache {
    /// Creates a new disk cache, loading the index from disk.
    pub fn new(config: DiskCacheConfig) -> Result<Self, DiskCacheError> {
        std::fs::create_dir_all(&config.root_dir)?;

        let mut index = DiskCacheIndex {
            entries: std::collections::HashMap::new(),
            total_bytes: 0,
            max_bytes: config.max_bytes,
            access_clock: 0,
        };

        // Load existing index
        index.load(&config.root_dir)?;

        let metrics = DiskCacheMetrics {
            max_bytes: config.max_bytes,
            current_bytes: index.total_bytes,
            entry_count: index.entries.len(),
            ..Default::default()
        };

        Ok(Self {
            config,
            index: Mutex::new(index),
            metrics: Mutex::new(metrics),
            enabled: true,
        })
    }

    /// Creates a degraded disk cache that performs no filesystem I/O: every
    /// lookup misses, inserts/removals are no-ops returning `Ok(())`, and
    /// metrics still report an empty cache. Used by
    /// [`crate::WorkerPoolConfig::default`] when the default cache directory
    /// cannot be opened, so construction never panics; callers can detect the
    /// degraded state with [`DiskCache::is_disabled`].
    pub fn disabled(config: DiskCacheConfig) -> Self {
        let index = DiskCacheIndex {
            entries: std::collections::HashMap::new(),
            total_bytes: 0,
            max_bytes: config.max_bytes,
            access_clock: 0,
        };
        let metrics = DiskCacheMetrics {
            max_bytes: config.max_bytes,
            ..Default::default()
        };
        Self {
            config,
            index: Mutex::new(index),
            metrics: Mutex::new(metrics),
            enabled: false,
        }
    }

    /// Returns `false` when this cache was constructed with
    /// [`DiskCache::disabled`] and therefore stores nothing on disk.
    pub fn is_disabled(&self) -> bool {
        !self.enabled
    }

    /// Gets a cached entry, updating LRU and metrics.
    pub fn get(&self, key: &ThumbRequestKey) -> Option<DiskCacheEntry> {
        if !self.enabled {
            let mut metrics = lock_unpoisoned(&self.metrics);
            metrics.total_requests += 1;
            metrics.miss_count += 1;
            return None;
        }
        let key_hash = compute_key_hash(key);
        let mut index = lock_unpoisoned(&self.index);
        let mut metrics = lock_unpoisoned(&self.metrics);

        metrics.total_requests += 1;

        // Check if entry exists
        let Some(entry) = index.entries.get(&key_hash) else {
            metrics.miss_count += 1;
            return None;
        };

        // Verify mtime and size match (invalidate if changed)
        if entry.mtime_ms != key.mtime_ms
            || entry.size != key.size
            || entry.max_dimension != key.max_dimension
        {
            metrics.miss_count += 1;
            return None;
        }

        let file_name = entry.file_name.clone();
        let disk_size = entry.disk_size;

        // Read entry from disk
        let file_path = self.config.root_dir.join(&file_name);
        let mut file = match std::fs::File::open(&file_path) {
            Ok(f) => f,
            Err(_) => {
                // File missing, remove from index
                index.entries.remove(&key_hash);
                index.total_bytes = index.total_bytes.saturating_sub(disk_size);
                metrics.miss_count += 1;
                return None;
            }
        };

        let mut data = Vec::new();
        if file.read_to_end(&mut data).is_err() {
            metrics.miss_count += 1;
            return None;
        }

        let cache_entry: DiskCacheEntry = match bincode::deserialize(&data) {
            Ok(entry) => entry,
            Err(_) => {
                metrics.corruption_count += 1;
                metrics.miss_count += 1;
                return None;
            }
        };

        if !cache_entry.verify() {
            metrics.corruption_count += 1;
            metrics.miss_count += 1;
            return None;
        }

        // Update LRU with a strictly increasing timestamp so entries inserted or
        // touched within the same millisecond still have a deterministic order.
        let now = now_unix_ms();
        let access_time = index.next_access_time(now);
        if let Some(entry_mut) = index.entries.get_mut(&key_hash) {
            entry_mut.last_access_ms = access_time;
        }

        metrics.hit_count += 1;
        Some(cache_entry)
    }

    /// Inserts an entry, evicting LRU entries if necessary.
    pub fn insert(&self, key: &ThumbRequestKey, bitmap: &Bitmap) -> Result<(), DiskCacheError> {
        if !self.enabled {
            return Ok(());
        }
        let entry = DiskCacheEntry::new(key, bitmap)?;
        let entry_size = entry.disk_size();

        if entry_size > self.config.max_bytes {
            return Ok(()); // Too large for cache, skip
        }

        let key_hash = compute_key_hash(key);
        let file_name = format!("{:016x}.thumb", key_hash);
        let file_path = self.config.root_dir.join(&file_name);

        // Serialize entry
        let data = bincode::serialize(&entry)?;

        // Atomic write: write to temp file, then rename
        let temp_path = self.config.root_dir.join(format!("{}.tmp", file_name));
        {
            let mut temp_file = std::fs::File::create(&temp_path)?;
            temp_file.write_all(&data)?;
            temp_file.flush()?;
            temp_file.sync_all()?;
        }
        std::fs::rename(&temp_path, &file_path)?;

        // Update index
        let mut index = lock_unpoisoned(&self.index);
        let mut metrics = lock_unpoisoned(&self.metrics);

        let access_time = index.next_access_time(entry.last_access_ms);

        // Evict LRU entries if needed
        while index.total_bytes.saturating_add(entry_size) > index.max_bytes {
            if let Some((_, oldest)) = index
                .entries
                .iter()
                .min_by_key(|(_, e)| e.last_access_ms)
                .map(|(k, v)| (*k, v.clone()))
            {
                Self::evict_entry(&mut index, &self.config.root_dir, &oldest)?;
                metrics.eviction_count += 1;
            } else {
                break;
            }
        }

        // Add new entry
        let index_entry = IndexEntry {
            key_hash,
            file_name,
            disk_size: entry_size,
            last_access_ms: access_time,
            mtime_ms: key.mtime_ms,
            size: key.size,
            max_dimension: key.max_dimension,
        };
        if let Some(previous) = index.entries.insert(key_hash, index_entry) {
            index.total_bytes = index.total_bytes.saturating_sub(previous.disk_size);
        }
        index.total_bytes = index.total_bytes.saturating_add(entry_size);

        metrics.current_bytes = index.total_bytes;
        metrics.entry_count = index.entries.len();

        Ok(())
    }

    /// Evicts a single entry from the index and disk.
    fn evict_entry(
        index: &mut DiskCacheIndex,
        root_dir: &Path,
        entry: &IndexEntry,
    ) -> Result<(), DiskCacheError> {
        let file_path = root_dir.join(&entry.file_name);
        if file_path.exists() {
            std::fs::remove_file(&file_path)?;
        }
        index.entries.remove(&entry.key_hash);
        index.total_bytes = index.total_bytes.saturating_sub(entry.disk_size);
        Ok(())
    }

    /// Removes an entry by key.
    pub fn remove(&self, key: &ThumbRequestKey) -> Result<(), DiskCacheError> {
        if !self.enabled {
            return Ok(());
        }
        let key_hash = compute_key_hash(key);
        let mut index = lock_unpoisoned(&self.index);
        let mut metrics = lock_unpoisoned(&self.metrics);

        if let Some(entry) = index.entries.remove(&key_hash) {
            let file_path = self.config.root_dir.join(&entry.file_name);
            if file_path.exists() {
                std::fs::remove_file(&file_path)?;
            }
            index.total_bytes = index.total_bytes.saturating_sub(entry.disk_size);
            metrics.current_bytes = index.total_bytes;
            metrics.entry_count = index.entries.len();
        }
        Ok(())
    }

    /// Releases metadata (clears index) but keeps files for faster recovery.
    /// Called on low-memory event - we drop the in-memory index to free memory.
    pub fn release_metadata(&self) {
        let mut index = lock_unpoisoned(&self.index);
        let mut metrics = lock_unpoisoned(&self.metrics);

        index.entries.clear();
        index.total_bytes = 0;
        metrics.current_bytes = 0;
        metrics.entry_count = 0;
    }

    /// Rebuilds the index from disk (called after release_metadata or on startup).
    pub fn rebuild_index(&self) -> Result<(), DiskCacheError> {
        if !self.enabled {
            return Ok(());
        }
        let mut index = lock_unpoisoned(&self.index);
        index.load(&self.config.root_dir)?;

        let mut metrics = lock_unpoisoned(&self.metrics);
        metrics.current_bytes = index.total_bytes;
        metrics.entry_count = index.entries.len();
        Ok(())
    }

    /// Returns current metrics.
    pub fn metrics(&self) -> DiskCacheMetrics {
        // Lock index before metrics everywhere to avoid lock-order inversion.
        let index = lock_unpoisoned(&self.index);
        let metrics = lock_unpoisoned(&self.metrics);
        DiskCacheMetrics {
            current_bytes: index.total_bytes,
            ..*metrics
        }
    }

    /// Returns the current byte usage.
    pub fn current_bytes(&self) -> usize {
        lock_unpoisoned(&self.index).total_bytes
    }

    /// Returns the number of entries.
    pub fn len(&self) -> usize {
        lock_unpoisoned(&self.index).entries.len()
    }

    /// Returns true if the cache is empty.
    pub fn is_empty(&self) -> bool {
        lock_unpoisoned(&self.index).entries.is_empty()
    }
}

impl DiskCacheIndex {
    fn next_access_time(&mut self, now_ms: u64) -> u64 {
        let next = now_ms.max(self.access_clock.saturating_add(1));
        self.access_clock = next;
        next
    }

    fn load(&mut self, root_dir: &Path) -> Result<(), DiskCacheError> {
        self.entries.clear();
        self.total_bytes = 0;
        self.access_clock = 0;

        for entry in std::fs::read_dir(root_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("thumb")
                && let Some(file_name) = path.file_name().and_then(|s| s.to_str())
                // Parse key_hash from filename
                && let Some(hash_str) = file_name.strip_suffix(".thumb")
                && let Ok(key_hash) = u64::from_str_radix(hash_str, 16)
            {
                // Read and verify entry
                let mut file = std::fs::File::open(&path)?;
                let mut data = Vec::new();
                if file.read_to_end(&mut data).is_ok()
                    && let Ok(cache_entry) = bincode::deserialize::<DiskCacheEntry>(&data)
                    && cache_entry.verify()
                    && cache_entry.key_hash == key_hash
                {
                    let disk_size = cache_entry.disk_size();
                    let index_entry = IndexEntry {
                        key_hash,
                        file_name: file_name.to_string(),
                        disk_size,
                        last_access_ms: cache_entry.last_access_ms,
                        mtime_ms: cache_entry.mtime_ms,
                        size: cache_entry.size,
                        max_dimension: cache_entry.max_dimension,
                    };
                    self.access_clock = self.access_clock.max(index_entry.last_access_ms);
                    self.entries.insert(key_hash, index_entry);
                    self.total_bytes += disk_size;
                }
            }
        }
        Ok(())
    }
}

/// Computes a hash for the cache key.
fn compute_key_hash(key: &ThumbRequestKey) -> u64 {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

/// Encodes a bitmap as PNG for compact disk storage.
fn encode_bitmap_png(bitmap: &Bitmap) -> Result<Vec<u8>, DiskCacheError> {
    let rgba = match bitmap.data() {
        rfa_api::BitmapData::Rgba8(bytes) => bytes.clone(),
        rfa_api::BitmapData::Encoded(_) => {
            // If already encoded, we could store as-is, but for consistency re-encode as PNG
            return Err(DiskCacheError::PngFormat(
                "Encoded bitmap not supported for disk cache".into(),
            ));
        }
    };

    let width = bitmap.width();
    let height = bitmap.height();
    let img = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(width, height, rgba)
        .ok_or_else(|| DiskCacheError::PngFormat("Invalid dimensions".into()))?;

    let mut png_data = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut png_data);
    img.write_with_encoder(encoder)?;
    Ok(png_data)
}

/// Decodes a PNG back to a Bitmap.
fn decode_bitmap_png(png_data: &[u8], width: u32, height: u32) -> Result<Bitmap, DiskCacheError> {
    let decoder = image::codecs::png::PngDecoder::new(std::io::Cursor::new(png_data))?;
    let dynamic = image::DynamicImage::from_decoder(decoder)?;
    let rgba = dynamic.to_rgba8();
    let pixels = rgba.into_raw();
    Bitmap::new_rgba8(width, height, pixels)
        .ok_or_else(|| DiskCacheError::PngFormat("Failed to create bitmap".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_api::Bitmap;
    use tempfile::tempdir;

    #[test]
    fn disk_cache_basic_insert_and_get() {
        let dir = tempdir().unwrap();
        let config = DiskCacheConfig {
            root_dir: dir.path().to_path_buf(),
            max_bytes: 1024 * 1024,
        };
        let cache = DiskCache::new(config).unwrap();

        let key = ThumbRequestKey::new("test.jpg", 1000, 100, 256);
        let bitmap = Bitmap::new_rgba8(4, 4, vec![255; 64]).unwrap();

        cache.insert(&key, &bitmap).unwrap();
        let entry = cache.get(&key).unwrap();
        assert_eq!(entry.width, 4);
        assert_eq!(entry.height, 4);
        let decoded = entry.decode_bitmap().unwrap();
        assert_eq!(decoded.width(), 4);
        assert_eq!(decoded.height(), 4);
    }

    #[test]
    fn disk_cache_persists_across_instances() {
        let dir = tempdir().unwrap();
        let config = DiskCacheConfig {
            root_dir: dir.path().to_path_buf(),
            max_bytes: 1024 * 1024,
        };
        let key = ThumbRequestKey::new("persist.jpg", 1000, 100, 256);
        let bitmap = Bitmap::new_rgba8(4, 4, vec![128; 64]).unwrap();

        {
            let cache = DiskCache::new(config.clone()).unwrap();
            cache.insert(&key, &bitmap).unwrap();
        }

        // New instance should load from disk
        let cache2 = DiskCache::new(config).unwrap();
        let entry = cache2.get(&key).unwrap();
        assert_eq!(entry.width, 4);
        assert_eq!(entry.height, 4);
    }

    #[test]
    fn disk_cache_lru_eviction() {
        let dir = tempdir().unwrap();
        let config = DiskCacheConfig {
            root_dir: dir.path().to_path_buf(),
            max_bytes: 1000, // Small budget to force eviction
        };
        let cache = DiskCache::new(config).unwrap();

        let key1 = ThumbRequestKey::new("a.jpg", 1000, 100, 256);
        let key2 = ThumbRequestKey::new("b.jpg", 1000, 100, 256);
        let key3 = ThumbRequestKey::new("c.jpg", 1000, 100, 256);
        let bmp = Bitmap::new_rgba8(8, 8, vec![255; 256]).unwrap(); // Larger bitmap

        cache.insert(&key1, &bmp).unwrap();
        cache.insert(&key2, &bmp).unwrap();
        cache.insert(&key3, &bmp).unwrap();

        // First entry should be evicted
        assert!(cache.get(&key1).is_none(), "key1 should be evicted");
        assert!(cache.get(&key2).is_some(), "key2 should still be cached");
        assert!(cache.get(&key3).is_some(), "key3 should still be cached");
    }

    #[test]
    fn disk_cache_invalidates_on_mtime_change() {
        let dir = tempdir().unwrap();
        let config = DiskCacheConfig {
            root_dir: dir.path().to_path_buf(),
            max_bytes: 1024 * 1024,
        };
        let cache = DiskCache::new(config).unwrap();

        let key = ThumbRequestKey::new("test.jpg", 1000, 100, 256);
        let bitmap = Bitmap::new_rgba8(4, 4, vec![255; 64]).unwrap();
        cache.insert(&key, &bitmap).unwrap();

        // Same key, different mtime - should miss
        let key_changed = ThumbRequestKey::new("test.jpg", 2000, 100, 256);
        assert!(cache.get(&key_changed).is_none());

        // Original key should still work
        assert!(cache.get(&key).is_some());
    }

    #[test]
    fn disk_cache_invalidates_on_size_change() {
        let dir = tempdir().unwrap();
        let config = DiskCacheConfig {
            root_dir: dir.path().to_path_buf(),
            max_bytes: 1024 * 1024,
        };
        let cache = DiskCache::new(config).unwrap();

        let key = ThumbRequestKey::new("test.jpg", 1000, 100, 256);
        let bitmap = Bitmap::new_rgba8(4, 4, vec![255; 64]).unwrap();
        cache.insert(&key, &bitmap).unwrap();

        let key_changed = ThumbRequestKey::new("test.jpg", 1000, 200, 256);
        assert!(cache.get(&key_changed).is_none());
    }

    #[test]
    fn disk_cache_invalidates_on_dimension_change() {
        let dir = tempdir().unwrap();
        let config = DiskCacheConfig {
            root_dir: dir.path().to_path_buf(),
            max_bytes: 1024 * 1024,
        };
        let cache = DiskCache::new(config).unwrap();

        let key = ThumbRequestKey::new("test.jpg", 1000, 100, 256);
        let bitmap = Bitmap::new_rgba8(4, 4, vec![255; 64]).unwrap();
        cache.insert(&key, &bitmap).unwrap();

        let key_changed = ThumbRequestKey::new("test.jpg", 1000, 100, 512);
        assert!(cache.get(&key_changed).is_none());
    }

    #[test]
    fn disk_cache_release_metadata() {
        let dir = tempdir().unwrap();
        let config = DiskCacheConfig {
            root_dir: dir.path().to_path_buf(),
            max_bytes: 1024 * 1024,
        };
        let cache = DiskCache::new(config).unwrap();

        let key = ThumbRequestKey::new("test.jpg", 1000, 100, 256);
        let bitmap = Bitmap::new_rgba8(4, 4, vec![255; 64]).unwrap();
        cache.insert(&key, &bitmap).unwrap();

        assert_eq!(cache.len(), 1);
        assert!(cache.current_bytes() > 0);

        cache.release_metadata();
        assert_eq!(cache.len(), 0);
        assert_eq!(cache.current_bytes(), 0);

        // Files should still exist on disk
        let files: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert!(!files.is_empty());

        // Rebuild should restore index
        cache.rebuild_index().unwrap();
        assert_eq!(cache.len(), 1);
        assert!(cache.get(&key).is_some());
    }

    #[test]
    fn disk_cache_corruption_detection() {
        let dir = tempdir().unwrap();
        let config = DiskCacheConfig {
            root_dir: dir.path().to_path_buf(),
            max_bytes: 1024 * 1024,
        };
        let cache = DiskCache::new(config.clone()).unwrap();

        let key = ThumbRequestKey::new("test.jpg", 1000, 100, 256);
        let bitmap = Bitmap::new_rgba8(4, 4, vec![255; 64]).unwrap();
        cache.insert(&key, &bitmap).unwrap();

        // Corrupt the file
        let files: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("thumb"))
            .collect();
        assert_eq!(files.len(), 1);
        std::fs::write(files[0].path(), b"corrupted data").unwrap();

        // New instance should not load corrupted entry (it's skipped during load)
        let cache2 = DiskCache::new(config).unwrap();
        assert!(cache2.get(&key).is_none());
        // Corrupted files are not added to index during load, so get returns miss, not corruption
        // The corruption would be detected if the file was in index but failed to deserialize on get
        assert_eq!(cache2.metrics().miss_count, 1);
    }

    #[test]
    fn disk_cache_atomic_write() {
        let dir = tempdir().unwrap();
        let config = DiskCacheConfig {
            root_dir: dir.path().to_path_buf(),
            max_bytes: 1024 * 1024,
        };
        let cache = DiskCache::new(config).unwrap();

        let key = ThumbRequestKey::new("atomic.jpg", 1000, 100, 256);
        let bitmap = Bitmap::new_rgba8(4, 4, vec![255; 64]).unwrap();
        cache.insert(&key, &bitmap).unwrap();

        // Verify no .tmp files remain
        let tmp_files: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("tmp"))
            .collect();
        assert_eq!(tmp_files.len(), 0);
    }

    fn poison_mutex<T>(mutex: &Mutex<T>) {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = mutex.lock().unwrap();
            panic!("intentional test poison");
        }));
    }

    #[test]
    fn unix_millis_handles_pre_epoch_and_extreme_clocks() {
        use std::time::{Duration, UNIX_EPOCH};
        assert_eq!(unix_millis(UNIX_EPOCH - Duration::from_secs(1)), 0);
        assert_eq!(unix_millis(UNIX_EPOCH + Duration::from_millis(1234)), 1234);
        assert_eq!(duration_millis(Duration::from_secs(u64::MAX)), u64::MAX);
    }

    #[test]
    fn disk_cache_failure_degrades_to_disabled_cache() {
        let dir = tempdir().unwrap();
        let blocker = dir.path().join("not_a_directory");
        std::fs::write(&blocker, b"blocker").unwrap();
        let config = DiskCacheConfig {
            root_dir: blocker.join("thumb_cache"),
            max_bytes: 4096,
        };
        assert!(DiskCache::new(config.clone()).is_err());

        let cache = DiskCache::disabled(config);
        assert!(cache.is_disabled());
        let key = ThumbRequestKey::new("fallback.jpg", 1000, 100, 256);
        let bitmap = Bitmap::new_rgba8(4, 4, vec![255; 64]).unwrap();
        assert!(cache.insert(&key, &bitmap).is_ok());
        assert!(cache.get(&key).is_none());
        assert!(cache.remove(&key).is_ok());
        assert!(cache.rebuild_index().is_ok());
        cache.release_metadata();
        assert!(cache.is_empty());
        assert_eq!(cache.current_bytes(), 0);
        let metrics = cache.metrics();
        assert_eq!(metrics.max_bytes, 4096);
        assert_eq!(metrics.current_bytes, 0);
        assert_eq!(metrics.miss_count, 1);
        assert!(!blocker.join("thumb_cache").exists());
    }

    #[test]
    fn disk_cache_recovers_from_poisoned_locks() {
        let dir = tempdir().unwrap();
        let config = DiskCacheConfig {
            root_dir: dir.path().to_path_buf(),
            max_bytes: 1024 * 1024,
        };
        let cache = DiskCache::new(config).unwrap();
        let key = ThumbRequestKey::new("poison.jpg", 1000, 100, 256);
        let bitmap = Bitmap::new_rgba8(4, 4, vec![255; 64]).unwrap();
        cache.insert(&key, &bitmap).unwrap();

        poison_mutex(&cache.index);
        poison_mutex(&cache.metrics);
        {
            let mut index = lock_unpoisoned(&cache.index);
            index.total_bytes = 0;
        }

        let _ = cache.metrics();
        assert_eq!(cache.current_bytes(), 0);
        assert_eq!(cache.len(), 1);
        assert!(!cache.is_empty());
        assert!(cache.get(&key).is_some());
        assert!(cache.remove(&key).is_ok());
        cache.insert(&key, &bitmap).unwrap();
        cache.release_metadata();
        assert!(cache.is_empty());
        cache.rebuild_index().unwrap();
        assert_eq!(cache.len(), 1);
        assert!(cache.get(&key).is_some());
    }
}
