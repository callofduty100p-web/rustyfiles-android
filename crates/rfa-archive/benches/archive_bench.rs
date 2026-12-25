// Benchmarks for rfa-archive crate.
// Run with: cargo bench -p rfa-archive

use criterion::{Criterion, black_box, criterion_group, criterion_main};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use rfa_archive::{
    ArchiveLimits, CompressOptions, Format, Options, Progress, check_password, compress,
    compress_with, convert, extract_with, list, list_with, needs_password, open_entry_with_limits,
};

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

fn generated_dir() -> PathBuf {
    data_dir().join("generated")
}

fn progress_noop(_: Progress) {}
fn cancel_never() -> bool {
    false
}

fn setup_large_source(dir: &PathBuf, file_count: usize, file_size: usize) {
    fs::create_dir_all(dir).unwrap();
    let data: Vec<u8> = (0..file_size).map(|i| (i % 256) as u8).collect();
    for i in 0..file_count {
        fs::write(dir.join(format!("file{:05}.dat", i)), &data).unwrap();
    }
    fs::create_dir_all(dir.join("subdir")).unwrap();
    for i in 0..100 {
        fs::write(dir.join(format!("subdir/file{:05}.dat", i)), &data).unwrap();
    }
}

fn bench_list(c: &mut Criterion) {
    let mut group = c.benchmark_group("list");

    let archives = [
        ("zip", generated_dir().join("test.zip")),
        ("7z", generated_dir().join("test.7z")),
        ("tar.zst", generated_dir().join("test.tar.zst")),
        ("tar.gz", generated_dir().join("test.tar.gz")),
    ];

    for (name, path) in archives {
        if !path.exists() {
            continue;
        }
        group.bench_function(name, |b| {
            b.iter(|| list(black_box(&path)).unwrap());
        });
    }
    group.finish();
}

fn bench_list_password(c: &mut Criterion) {
    let mut group = c.benchmark_group("list_password");

    let archives = [
        ("zip_aes", generated_dir().join("test_aes.zip")),
        ("7z_aes", generated_dir().join("test_aes.7z")),
    ];

    for (name, path) in archives {
        if !path.exists() {
            continue;
        }
        let opts = Options {
            password: Some("testpassword".into()),
            ..Default::default()
        };
        group.bench_function(name, |b| {
            b.iter(|| list_with(black_box(&path), black_box(&opts)).unwrap());
        });
    }
    group.finish();
}

fn bench_extract(c: &mut Criterion) {
    let mut group = c.benchmark_group("extract");
    group.measurement_time(Duration::from_secs(10));

    let archives = [
        ("zip", generated_dir().join("test.zip"), None),
        ("7z", generated_dir().join("test.7z"), None),
        ("tar.zst", generated_dir().join("test.tar.zst"), None),
        ("tar.gz", generated_dir().join("test.tar.gz"), None),
        (
            "zip_aes",
            generated_dir().join("test_aes.zip"),
            Some("testpassword"),
        ),
        (
            "7z_aes",
            generated_dir().join("test_aes.7z"),
            Some("testpassword"),
        ),
    ];

    for (name, path, password) in archives {
        if !path.exists() {
            continue;
        }
        group.bench_function(name, |b| {
            b.iter(|| {
                let dest = std::env::temp_dir().join(format!(
                    "bench_extract_{}_{}",
                    name,
                    std::process::id()
                ));
                let _ = fs::remove_dir_all(&dest);
                fs::create_dir_all(&dest).unwrap();
                let opts = password
                    .map(|p| Options {
                        password: Some(p.into()),
                        ..Default::default()
                    })
                    .unwrap_or_default();
                extract_with(
                    black_box(&path),
                    black_box(&dest),
                    black_box(&opts),
                    &mut progress_noop,
                    &cancel_never,
                )
                .unwrap();
                let _ = fs::remove_dir_all(&dest);
            });
        });
    }
    group.finish();
}

fn bench_open_entry(c: &mut Criterion) {
    let mut group = c.benchmark_group("open_entry");

    let archives = [
        (
            "zip_small",
            generated_dir().join("test.zip"),
            "src/plain.txt",
        ),
        (
            "zip_large",
            generated_dir().join("test.zip"),
            "src/large.bin",
        ),
        ("7z_small", generated_dir().join("test.7z"), "src/plain.txt"),
        ("7z_large", generated_dir().join("test.7z"), "src/large.bin"),
        (
            "tar.zst_small",
            generated_dir().join("test.tar.zst"),
            "src/plain.txt",
        ),
    ];

    let limits = ArchiveLimits::default();
    for (name, path, entry) in archives {
        if !path.exists() {
            continue;
        }
        group.bench_function(name, |b| {
            b.iter(|| {
                let mut reader = open_entry_with_limits(
                    black_box(&path),
                    black_box(entry),
                    &Options::default(),
                    black_box(&limits),
                )
                .unwrap();
                let mut data = Vec::new();
                reader.read_to_end(&mut data).unwrap();
                black_box(data);
            });
        });
    }
    group.finish();
}

fn bench_create(c: &mut Criterion) {
    let mut group = c.benchmark_group("create");
    group.measurement_time(Duration::from_secs(15));
    group.sample_size(10);

    let sizes = [
        ("100_files_1KB", 100, 1024),
        ("1000_files_1KB", 1000, 1024),
        ("100_files_100KB", 100, 100 * 1024),
    ];

    for (name, file_count, file_size) in sizes {
        let src =
            std::env::temp_dir().join(format!("bench_create_src_{}_{}", name, std::process::id()));
        setup_large_source(&src, file_count, file_size);

        for format in [Format::Zip, Format::SevenZ, Format::TarZst] {
            let bench_name = format!("{}_{}", format.extension(), name);
            group.bench_function(bench_name, |b| {
                b.iter(|| {
                    let dest = std::env::temp_dir().join(format!(
                        "bench_create_dest_{}_{}.{}",
                        name,
                        format.extension(),
                        std::process::id()
                    ));
                    let _ = fs::remove_file(&dest);
                    compress(
                        black_box(std::slice::from_ref(&src)),
                        black_box(&dest),
                        black_box(format),
                        6,
                        &mut progress_noop,
                        &cancel_never,
                    )
                    .unwrap();
                    let _ = fs::remove_file(&dest);
                });
            });
        }

        let _ = fs::remove_dir_all(&src);
    }
    group.finish();
}

fn bench_create_password(c: &mut Criterion) {
    let mut group = c.benchmark_group("create_password");
    group.measurement_time(Duration::from_secs(15));
    group.sample_size(10);

    let src = std::env::temp_dir().join(format!("bench_create_pw_src_{}", std::process::id()));
    setup_large_source(&src, 100, 1024);

    let opts = CompressOptions {
        password: Some("benchmarkpassword".into()),
        ..Default::default()
    };

    for format in [Format::Zip, Format::SevenZ] {
        group.bench_function(format!("{}_aes_100_files_1KB", format.extension()), |b| {
            b.iter(|| {
                let dest = std::env::temp_dir().join(format!(
                    "bench_create_pw_dest_{}.{}",
                    format.extension(),
                    std::process::id()
                ));
                let _ = fs::remove_file(&dest);
                compress_with(
                    black_box(std::slice::from_ref(&src)),
                    black_box(&dest),
                    black_box(format),
                    6,
                    black_box(&opts),
                    &mut progress_noop,
                    &cancel_never,
                )
                .unwrap();
                let _ = fs::remove_file(&dest);
            });
        });
    }

    let _ = fs::remove_dir_all(&src);
    group.finish();
}

fn bench_convert(c: &mut Criterion) {
    let mut group = c.benchmark_group("convert");
    group.measurement_time(Duration::from_secs(15));
    group.sample_size(10);

    let conversions = [
        (
            "zip_to_7z",
            generated_dir().join("test.zip"),
            Format::SevenZ,
        ),
        ("7z_to_zip", generated_dir().join("test.7z"), Format::Zip),
        (
            "zip_to_tar_zst",
            generated_dir().join("test.zip"),
            Format::TarZst,
        ),
        (
            "tar_gz_to_zip",
            generated_dir().join("test.tar.gz"),
            Format::Zip,
        ),
        (
            "tar_gz_to_7z",
            generated_dir().join("test.tar.gz"),
            Format::SevenZ,
        ),
    ];

    for (name, src, format) in conversions {
        if !src.exists() {
            continue;
        }
        group.bench_function(name, |b| {
            b.iter(|| {
                let dest = std::env::temp_dir().join(format!(
                    "bench_convert_{}_{}.{}",
                    name,
                    format.extension(),
                    std::process::id()
                ));
                let _ = fs::remove_file(&dest);
                convert(
                    black_box(&src),
                    black_box(format),
                    5,
                    &mut progress_noop,
                    &cancel_never,
                )
                .unwrap();
                let _ = fs::remove_file(&dest);
            });
        });
    }
    group.finish();
}

fn bench_needs_password(c: &mut Criterion) {
    let mut group = c.benchmark_group("needs_password");

    let archives = [
        ("zip_aes", generated_dir().join("test_aes.zip")),
        ("7z_aes", generated_dir().join("test_aes.7z")),
        ("zip_plain", generated_dir().join("test.zip")),
        ("7z_plain", generated_dir().join("test.7z")),
    ];

    for (name, path) in archives {
        if !path.exists() {
            continue;
        }
        group.bench_function(name, |b| {
            b.iter(|| needs_password(black_box(&path)).unwrap());
        });
    }
    group.finish();
}

fn bench_check_password(c: &mut Criterion) {
    let mut group = c.benchmark_group("check_password");

    let archives = [
        ("zip_aes", generated_dir().join("test_aes.zip")),
        ("7z_aes", generated_dir().join("test_aes.7z")),
    ];

    for (name, path) in archives {
        if !path.exists() {
            continue;
        }
        let opts = Options {
            password: Some("testpassword".into()),
            ..Default::default()
        };
        group.bench_function(name, |b| {
            b.iter(|| check_password(black_box(&path), black_box(&opts)).unwrap());
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_list,
    bench_list_password,
    bench_extract,
    bench_open_entry,
    bench_create,
    bench_create_password,
    bench_convert,
    bench_needs_password,
    bench_check_password
);

criterion_main!(benches);
