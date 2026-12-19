//! Host-side Rust simulation for S4 (HOST only, not SAF/Binder/JNI cost).
//!
//! Compares the Rust-side per-entry work of scanning 1,000 SAF-style document
//! URI strings versus 1,000 direct path names into a reused batch (no per-row
//! allocation). Real SAF vs direct-path cost is dominated by DocumentsContract
//! IPC on a device and is unverified here.

use std::hint::black_box;
use std::time::Instant;

use s4_bridge::{round_trip_value, saf_display_name_range};

fn main() {
    println!("== S4 host bench (HOST CPU; excludes Binder/DocumentsContract/JNI) ==");
    assert_eq!(round_trip_value(5), 162);

    let names: Vec<String> = (0..1_000)
        .map(|i| format!("Fixture Document {i:04}.pdf"))
        .collect();
    let saf_uris: Vec<String> = names
        .iter()
        .enumerate()
        .map(|(i, n)| {
            format!(
                "content://com.android.externalstorage.documents/tree/primary%3ADocuments/document/primary%3ADocuments%2F{}%2F{}",
                i % 17,
                n.replace(' ', "%20")
            )
        })
        .collect();

    let mut reused_offsets: Vec<(usize, usize)> = Vec::with_capacity(1_000);
    let rounds = 2_000usize;

    let started = Instant::now();
    for _ in 0..rounds {
        reused_offsets.clear();
        for uri in &saf_uris {
            reused_offsets.push(saf_display_name_range(black_box(uri)));
        }
        black_box(&reused_offsets);
    }
    let saf_ns_per_round = started.elapsed().as_nanos() as f64 / rounds as f64;

    let started = Instant::now();
    let mut direct_offsets: Vec<(usize, usize)> = Vec::with_capacity(1_000);
    for _ in 0..rounds {
        direct_offsets.clear();
        for name in &names {
            let len = black_box(name).len();
            direct_offsets.push((len, len));
        }
        black_box(&direct_offsets);
    }
    let direct_ns_per_round = started.elapsed().as_nanos() as f64 / rounds as f64;

    println!(
        "rust-side scan of 1000 entries: saf_uri_scan={:.2} us/1000 ({:.1} ns/entry) direct_names={:.2} us/1000 ({:.1} ns/entry) heap_alloc_per_entry=0 (offsets into reused Vec)",
        saf_ns_per_round / 1000.0,
        saf_ns_per_round / 1000.0,
        direct_ns_per_round / 1000.0,
        direct_ns_per_round / 1000.0
    );
}
