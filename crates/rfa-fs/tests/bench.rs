//! Host benchmark: `DirectFs` listing at 1k, 10k and 100k files, with and
//! without the lazy metadata pass.
//!
//! Run with:
//! `cargo test --release -p rfa-fs --test bench -- --ignored --nocapture`

mod common;

use std::fs::File;
use std::io::Write;
use std::time::Instant;

use common::{RecordingSink, TempDir, direct_location};
use rfa_api::{BackendId, CancelToken, FsBackend};
use rfa_fs::DirectFs;

const BACKEND: BackendId = BackendId(2);

fn populate(dir: &TempDir, count: usize) {
    for i in 0..count {
        let ext = match i % 5 {
            0 => "jpg",
            1 => "txt",
            2 => "png",
            3 => "bin",
            _ => "mp4",
        };
        let path = dir.join(format!("entry-{i:06}.{ext}"));
        let mut file = File::create(path).expect("create benchmark file");
        // Small payload so metadata size is meaningful; 100k * 8 B = 800 KB.
        if i % 10 == 0 {
            file.write_all(b"12345678").unwrap();
        }
    }
}

fn measure(count: usize, metadata: bool) -> (f64, usize, usize) {
    let dir = TempDir::new(&format!("bench-{count}-{metadata}"));
    populate(&dir, count);
    let backend = DirectFs::new(BACKEND).with_metadata(metadata);
    let location = direct_location(dir.path(), BACKEND);
    let mut sink = RecordingSink::default();
    let token = CancelToken::new();

    let start = Instant::now();
    backend.list(&location, &mut sink, &token).unwrap();
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(sink.entries.len(), count);
    if metadata {
        assert_eq!(sink.metadata.len(), count);
    } else {
        assert_eq!(sink.metadata.len(), 0);
    }
    (elapsed_ms, sink.entries.len(), sink.metadata.len())
}

#[test]
#[ignore = "host benchmark; run in release with --ignored --nocapture"]
fn bench_list_1k_10k_100k_with_and_without_metadata() {
    println!("DirectFs host benchmark (release, Windows host; temp dir on local disk)");
    println!("files | metadata=off (ms) | metadata=on (ms)");
    for count in [1_000usize, 10_000, 100_000] {
        let (without, _, _) = measure(count, false);
        let (with, _, _) = measure(count, true);
        println!("{count:>6} | {without:>18.2} | {with:>17.2}");
    }
}
