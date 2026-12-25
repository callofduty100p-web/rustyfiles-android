//! Benchmark tests for rfa-thumb — run with `cargo test -p rfa-thumb --release --test bench -- --nocapture`

use rfa_api::{Bitmap, CancelToken, MediaBridge, Platform};
use rfa_mock::fakes::FakePlatform;
use rfa_thumb::{
    DecodeConfig, DiskCache, DiskCacheConfig, FakeMediaBridgeExt, LowMemoryRegistry, MemCache,
    MemCacheConfig, PlaceholderKind, ThumbnailService, ThumbnailServiceConfig, decode_image,
    generate_placeholder,
};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tempfile::tempdir;

fn make_jpeg_1x1() -> Vec<u8> {
    let img = image::ImageBuffer::from_fn(1, 1, |_, _| image::Rgb([255u8, 0, 0]));
    let mut buf = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 90);
    img.write_with_encoder(encoder).unwrap();
    buf
}

fn make_jpeg_256x256() -> Vec<u8> {
    let img = image::ImageBuffer::from_fn(256, 256, |x, y| {
        let r = (x as u8).wrapping_mul(2);
        let g = (y as u8).wrapping_mul(2);
        let b = ((x + y) as u8).wrapping_mul(2);
        image::Rgb([r, g, b])
    });
    let mut buf = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 90);
    img.write_with_encoder(encoder).unwrap();
    buf
}

fn make_png_1x1() -> Vec<u8> {
    let img = image::ImageBuffer::from_fn(1, 1, |_, _| image::Rgba([255u8, 0, 0, 255]));
    let mut buf = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut buf);
    img.write_with_encoder(encoder).unwrap();
    buf
}

fn make_png_256x256() -> Vec<u8> {
    let img = image::ImageBuffer::from_fn(256, 256, |x, y| {
        let r = (x as u8).wrapping_mul(2);
        let g = (y as u8).wrapping_mul(2);
        let b = ((x + y) as u8).wrapping_mul(2);
        image::Rgba([r, g, b, 255])
    });
    let mut buf = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut buf);
    img.write_with_encoder(encoder).unwrap();
    buf
}

fn median_ms(times: &[Duration]) -> f64 {
    let mut sorted = times.to_vec();
    sorted.sort();
    let mid = sorted.len() / 2;
    sorted[mid].as_secs_f64() * 1000.0
}

fn run_benchmark<F>(name: &str, iterations: usize, f: F)
where
    F: Fn() -> Duration,
{
    let mut times = Vec::with_capacity(iterations);
    // Warmup
    for _ in 0..3 {
        let _ = f();
    }
    for _ in 0..iterations {
        times.push(f());
    }
    let median = median_ms(&times);
    let min = times.iter().min().unwrap().as_secs_f64() * 1000.0;
    let max = times.iter().max().unwrap().as_secs_f64() * 1000.0;
    println!(
        "{}: median={:.3} ms, min={:.3} ms, max={:.3} ms (n={})",
        name, median, min, max, iterations
    );
}

#[test]
fn bench_decode() {
    let jpeg_1x1 = make_jpeg_1x1();
    let jpeg_256 = make_jpeg_256x256();
    let png_1x1 = make_png_1x1();
    let png_256 = make_png_256x256();
    let config = DecodeConfig::default();

    println!("\n=== Decode benchmarks (iterations=50) ===");
    run_benchmark("decode JPEG 1x1", 50, || {
        let start = Instant::now();
        let _ = decode_image(&jpeg_1x1, config).unwrap();
        start.elapsed()
    });
    run_benchmark("decode JPEG 256x256", 50, || {
        let start = Instant::now();
        let _ = decode_image(&jpeg_256, config).unwrap();
        start.elapsed()
    });
    run_benchmark("decode PNG 1x1", 50, || {
        let start = Instant::now();
        let _ = decode_image(&png_1x1, config).unwrap();
        start.elapsed()
    });
    run_benchmark("decode PNG 256x256", 50, || {
        let start = Instant::now();
        let _ = decode_image(&png_256, config).unwrap();
        start.elapsed()
    });
}

#[test]
fn bench_memory_cache() {
    let cache = MemCache::new(MemCacheConfig {
        max_bytes: 24 * 1024 * 1024,
    });
    let key = rfa_thumb::ThumbRequestKey::new("bench.jpg", 1000, 100, 256);
    let bitmap = Bitmap::new_rgba8(256, 256, vec![128; 256 * 256 * 4]).unwrap();

    println!("\n=== Memory cache benchmarks (iterations=10000) ===");
    run_benchmark("mem cache insert", 10000, || {
        let start = Instant::now();
        cache.insert(key.clone(), bitmap.clone());
        start.elapsed()
    });
    // Fill cache for hit benchmark
    for i in 0..100 {
        let k = rfa_thumb::ThumbRequestKey::new(format!("key{}", i), 1000, 100, 256);
        cache.insert(k, bitmap.clone());
    }
    run_benchmark("mem cache hit", 10000, || {
        let start = Instant::now();
        let _ = cache.get(&key);
        start.elapsed()
    });
    run_benchmark("mem cache miss", 10000, || {
        let start = Instant::now();
        let _ = cache.get(&rfa_thumb::ThumbRequestKey::new("miss.jpg", 1000, 100, 256));
        start.elapsed()
    });
}

#[test]
fn bench_disk_cache() {
    let dir = tempdir().unwrap();
    let cache = DiskCache::new(DiskCacheConfig {
        root_dir: dir.path().to_path_buf(),
        max_bytes: 100 * 1024 * 1024,
    })
    .unwrap();
    let key = rfa_thumb::ThumbRequestKey::new("bench.jpg", 1000, 100, 256);
    let bitmap = Bitmap::new_rgba8(256, 256, vec![128; 256 * 256 * 4]).unwrap();

    println!("\n=== Disk cache benchmarks (iterations=100) ===");
    run_benchmark("disk cache insert (atomic write)", 100, || {
        let start = Instant::now();
        cache.insert(&key, &bitmap).unwrap();
        start.elapsed()
    });
    // Warm up for hit
    cache.insert(&key, &bitmap).unwrap();
    run_benchmark("disk cache hit", 100, || {
        let start = Instant::now();
        let _ = cache.get(&key);
        start.elapsed()
    });
    // Test 1000 entries load (rebuild index from disk)
    let dir2 = tempdir().unwrap();
    let cache2 = DiskCache::new(DiskCacheConfig {
        root_dir: dir2.path().to_path_buf(),
        max_bytes: 100 * 1024 * 1024,
    })
    .unwrap();
    for i in 0..1000 {
        let k = rfa_thumb::ThumbRequestKey::new(format!("key{}", i), 1000, 100, 256);
        cache2.insert(&k, &bitmap).unwrap();
    }
    run_benchmark("disk cache load 1000 entries (rebuild index)", 5, || {
        let dir3 = tempdir().unwrap();
        // Copy files from dir2 to dir3 for rebuild test
        for entry in std::fs::read_dir(dir2.path()).unwrap() {
            let entry = entry.unwrap();
            std::fs::copy(entry.path(), dir3.path().join(entry.file_name())).unwrap();
        }
        let start = Instant::now();
        let _ = DiskCache::new(DiskCacheConfig {
            root_dir: dir3.path().to_path_buf(),
            max_bytes: 100 * 1024 * 1024,
        })
        .unwrap();
        start.elapsed()
    });
}

#[test]
fn bench_low_memory() {
    let platform = FakePlatform::new();
    let registry = Arc::new(LowMemoryRegistry::new());
    let cache = MemCache::new(MemCacheConfig {
        max_bytes: 24 * 1024 * 1024,
    });
    let bitmap = Bitmap::new_rgba8(256, 256, vec![128; 256 * 256 * 4]).unwrap();
    // Fill cache to ~24 MiB
    for i in 0..400 {
        let k = rfa_thumb::ThumbRequestKey::new(format!("key{}", i), 1000, 100, 256);
        cache.insert(k, bitmap.clone());
    }
    registry.register(move || {
        cache.release_all();
    });
    platform.on_low_memory(Box::new(move || {
        registry.release_all();
    }));

    println!("\n=== Low-memory release benchmark (iterations=100) ===");
    run_benchmark(
        "Platform::trigger_low_memory (registry + 24MiB cache)",
        100,
        || {
            let start = Instant::now();
            platform.trigger_low_memory();
            start.elapsed()
        },
    );
}

#[test]
fn bench_placeholder() {
    println!("\n=== Placeholder generation (iterations=1000) ===");
    run_benchmark("generate placeholder (Image)", 1000, || {
        let start = Instant::now();
        let _ = generate_placeholder(PlaceholderKind::Image, 256);
        start.elapsed()
    });
    run_benchmark("generate placeholder (Video)", 1000, || {
        let start = Instant::now();
        let _ = generate_placeholder(PlaceholderKind::Video, 256);
        start.elapsed()
    });
}

#[test]
fn bench_media_bridge() {
    let bridge = Arc::new(FakeMediaBridgeExt::new()) as Arc<dyn MediaBridge>;
    println!("\n=== MediaBridge fake thumbnail (iterations=1000) ===");
    run_benchmark("MediaBridge::thumbnail (fake)", 1000, || {
        let start = Instant::now();
        let _ = bridge.thumbnail("test://video.mp4", 256);
        start.elapsed()
    });
}

#[test]
fn bench_thumbnail_service() {
    let dir = tempdir().unwrap();
    let platform = FakePlatform::new();
    let config = ThumbnailServiceConfig {
        cache_dir: dir.path().to_path_buf(),
        worker_threads: 1,
        ..Default::default()
    };
    let service = ThumbnailService::new(config, &platform).unwrap();
    let bridge = Arc::new(FakeMediaBridgeExt::new());
    let mut service = service;
    service.set_media_bridge(bridge as Arc<dyn MediaBridge>);

    println!("\n=== ThumbnailService end-to-end (iterations=20) ===");
    run_benchmark("ThumbnailService request (synthetic, cached)", 20, || {
        let start = Instant::now();
        let key = rfa_thumb::ThumbRequestKey::new("svc.jpg", 1000, 100, 256);
        let rx = service.request_thumbnail(
            key.clone(),
            rfa_thumb::ThumbSource::Synthetic { seed: 42 },
            rfa_thumb::Priority::Normal,
            CancelToken::new(),
        );
        let _ = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        start.elapsed()
    });
}
