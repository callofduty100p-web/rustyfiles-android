//! WP-1 S3 storage spike.
//!
//! Subcommands:
//!   gen <dir> <count>          create `<count>` small fixture files in `<dir>`
//!   bench <dir> [runs]         time read_dir with and without per-entry stat
//!   cp-range <src> <dst>       Linux/Android only: exercise copy_file_range(2)
//!   watch <dir> <ms>           Linux/Android only: print inotify events for <ms>
//!
//! Host (Windows) numbers printed by `bench` are **host** measurements, not
//! Android shared-storage or SD-card numbers. `cp-range` and `watch` must be run
//! on a device to mean anything; without one they are compile-checked only.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;
#[cfg(target_os = "linux")]
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("gen") if args.len() == 3 => cmd_gen(&args[1], args[2].parse().expect("count")),
        Some("bench") if args.len() >= 2 => {
            let runs = args.get(2).map(|s| s.parse().expect("runs")).unwrap_or(5);
            cmd_bench(&args[1], runs)
        }
        Some("cp-range") if args.len() == 3 => cmd_cp_range(&args[1], &args[2]),
        Some("watch") if args.len() == 3 => {
            cmd_watch(&args[1], args[2].parse().expect("milliseconds"))
        }
        _ => {
            eprintln!(
                "usage: s3-storage gen <dir> <count> | bench <dir> [runs] | cp-range <src> <dst> | watch <dir> <ms>"
            );
            2
        }
    };
    std::process::exit(code);
}

fn fixture_name(i: usize) -> String {
    let exts = ["jpg", "txt", "pdf", "mp4", "zip", "rs", "png", "docx"];
    let kind = ["IMG_2026", "Report", "Notes", "Clip", "Archive", "Source", "Screenshot", "Draft"]
        [i % 8];
    format!("{kind}_{i:06}.{}", exts[i % exts.len()])
}

fn cmd_gen(dir: &str, count: usize) -> i32 {
    let dir = Path::new(dir);
    if let Err(e) = fs::create_dir_all(dir) {
        eprintln!("create_dir_all failed: {e}");
        return 1;
    }
    let started = Instant::now();
    for i in 0..count {
        let path = dir.join(fixture_name(i));
        match File::create(&path).and_then(|mut f| f.write_all(b"fixture\n")) {
            Ok(()) => {}
            Err(e) => {
                eprintln!("creating {} failed: {e}", path.display());
                return 1;
            }
        }
    }
    println!(
        "gen: {} files in {} in {:.2} s",
        count,
        dir.display(),
        started.elapsed().as_secs_f64()
    );
    0
}

struct BenchResult {
    names_only_ms: Vec<f64>,
    with_stat_ms: Vec<f64>,
    entries: usize,
}

fn measure_dir(dir: &Path, runs: usize) -> std::io::Result<BenchResult> {
    let mut names_only_ms = Vec::with_capacity(runs);
    let mut with_stat_ms = Vec::with_capacity(runs);
    let mut entries = 0usize;

    for _ in 0..runs {
        // Pass 1: names + dirent type only (no per-entry stat).
        let started = Instant::now();
        let mut count = 0usize;
        let mut dirs = 0usize;
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                dirs += 1;
            }
            count += 1;
        }
        names_only_ms.push(started.elapsed().as_secs_f64() * 1000.0);
        entries = count;
        let _ = dirs;

        // Pass 2: read_dir + stat (metadata) on every entry.
        let started = Instant::now();
        let mut count = 0usize;
        let mut bytes = 0u64;
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let meta = entry.metadata()?;
            bytes = bytes.wrapping_add(meta.len());
            count += 1;
        }
        with_stat_ms.push(started.elapsed().as_secs_f64() * 1000.0);
        assert_eq!(count, entries);
        let _ = bytes;
    }
    Ok(BenchResult {
        names_only_ms,
        with_stat_ms,
        entries,
    })
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

fn cmd_bench(dir: &str, runs: usize) -> i32 {
    let dir = PathBuf::from(dir);
    // One warm-up pass so the directory cache state is documented (warm-cache numbers).
    let warm = match measure_dir(&dir, 1) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("bench failed for {}: {e}", dir.display());
            return 1;
        }
    };
    let mut res = match measure_dir(&dir, runs.max(1)) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("bench failed for {}: {e}", dir.display());
            return 1;
        }
    };
    let names = median(&mut res.names_only_ms);
    let with_stat = median(&mut res.with_stat_ms);
    let per_entry_us = with_stat * 1000.0 / res.entries.max(1) as f64;
    println!(
        "bench host={} dir={} entries={} runs={} warmup_names_ms={:.2} names_only_median_ms={:.2} with_stat_median_ms={:.2} stat_median_us_per_entry={:.2} names_only_all_ms={:?} with_stat_all_ms={:?}",
        std::env::consts::OS,
        dir.display(),
        res.entries,
        runs.max(1),
        warm.names_only_ms[0],
        names,
        with_stat,
        per_entry_us,
        res.names_only_ms.iter().map(|v| (v * 100.0).round() / 100.0).collect::<Vec<_>>(),
        res.with_stat_ms.iter().map(|v| (v * 100.0).round() / 100.0).collect::<Vec<_>>(),
    );
    0
}

#[cfg(target_os = "linux")]
fn cmd_cp_range(src: &str, dst: &str) -> i32 {
    use std::os::fd::AsRawFd;

    let mut input = match File::open(src) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("open src failed: {e}");
            return 1;
        }
    };
    let mut output = match File::create(dst) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("create dst failed: {e}");
            return 1;
        }
    };
    let len = match input.metadata() {
        Ok(m) => m.len() as usize,
        Err(e) => {
            eprintln!("stat src failed: {e}");
            return 1;
        }
    };
    let mut off_in: libc::loff_t = 0;
    let mut off_out: libc::loff_t = 0;
    let mut done = 0usize;
    while done < len {
        let want = (len - done).min(1 << 20);
        // SAFETY: both raw fds are valid open file descriptors for the duration of
        // the call; off_in/off_out point to live loff_t values, matching copy_file_range(2).
        let n = unsafe {
            libc::copy_file_range(
                input.as_raw_fd(),
                &mut off_in,
                output.as_raw_fd(),
                &mut off_out,
                want,
                0,
            )
        };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            eprintln!("copy_file_range failed after {done} bytes: {err} (raw_os_error={:?})", err.raw_os_error());
            return 1;
        }
        if n == 0 {
            break;
        }
        done += n as usize;
    }
    let _ = output.flush();
    println!("copy_file_range: copied {done} of {len} bytes");
    0
}

#[cfg(not(target_os = "linux"))]
fn cmd_cp_range(_src: &str, _dst: &str) -> i32 {
    eprintln!("cp-range: copy_file_range(2) is Linux/Android only; host is {} (not tested here)", std::env::consts::OS);
    2
}

#[cfg(target_os = "linux")]
fn cmd_watch(dir: &str, ms: u64) -> i32 {
    use std::ffi::CString;
    use std::os::fd::FromRawFd;
    use std::os::unix::ffi::OsStrExt;

    let path = match CString::new(std::ffi::OsStr::new(dir).as_bytes()) {
        Ok(p) => p,
        Err(_) => {
            eprintln!("path contains NUL");
            return 1;
        }
    };
    // SAFETY: inotify_init1 takes only flags; it returns a new fd or -1.
    let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    if fd < 0 {
        eprintln!("inotify_init1 failed: {}", std::io::Error::last_os_error());
        return 1;
    }
    // SAFETY: fd was just returned by inotify_init1 and is owned here.
    let file = unsafe { File::from_raw_fd(fd) };
    let mask = libc::IN_CREATE
        | libc::IN_DELETE
        | libc::IN_MODIFY
        | libc::IN_MOVED_FROM
        | libc::IN_MOVED_TO
        | libc::IN_CLOSE_WRITE
        | libc::IN_ATTRIB;
    // SAFETY: path is a valid NUL-terminated C string; fd is a live inotify fd.
    let wd = unsafe { libc::inotify_add_watch(fd, path.as_ptr(), mask) };
    if wd < 0 {
        eprintln!("inotify_add_watch failed: {}", std::io::Error::last_os_error());
        return 1;
    }
    println!("watch: watching {dir} (wd={wd}) for {ms} ms");
    let deadline = Instant::now() + Duration::from_millis(ms);
    let mut events = 0usize;
    let mut buf = [0u8; 4096];
    let mut file = file;
    while Instant::now() < deadline {
        // SAFETY: buf is a valid writable buffer; file owns a live inotify fd.
        let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
        if n > 0 {
            events += 1;
            println!("watch: event batch {n} bytes");
        } else {
            std::thread::sleep(Duration::from_millis(25));
        }
        let _ = &mut file;
    }
    println!("watch: done, {events} event batches in {ms} ms");
    0
}

#[cfg(not(target_os = "linux"))]
fn cmd_watch(_dir: &str, _ms: u64) -> i32 {
    eprintln!("watch: inotify(7) is Linux/Android only; host is {} (not tested here)", std::env::consts::OS);
    2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_dir_and_stat_agree_on_small_fixture() {
        let dir = std::env::temp_dir().join(format!("s3-storage-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(cmd_gen(dir.to_str().unwrap(), 25), 0);
        let res = measure_dir(&dir, 2).unwrap();
        assert_eq!(res.entries, 25);
        assert_eq!(res.names_only_ms.len(), 2);
        assert_eq!(res.with_stat_ms.len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }
}
