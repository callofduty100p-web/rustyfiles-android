//! Folder watcher with debounce and a directory-mtime reopen check.
//!
//! * Linux/Android (`cfg(any(target_os = "linux", target_os = "android"))`):
//!   `inotify` on a dedicated thread, woken by an `eventfd` on drop, bursts
//!   debounced until quiet (or `debounce * 5` at most), and overflow/self
//!   events request a full rescan. inotify can miss changes made by other apps
//!   or on filesystems that do not emit inotify events (FUSE/SAF); therefore
//!   callers also keep a [`DirStamp`] and call [`DirStamp::changed_since`] when
//!   a folder is reopened.
//! * Other hosts (Windows host tests, macOS): a polling fallback diffs the
//!   directory mtime and entry-name set on the same debounce logic. It is a
//!   host/portability fallback; Android uses inotify or the reopen stamp.
//!
//! The watcher always owns its background thread and never blocks the caller
//! beyond thread start-up; dropping [`WatchGuard`] signals and joins it.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rfa_api::FsError;

use crate::error::{map_io, map_io_error};
use crate::util::{system_time_ms, system_time_ns};

const MAX_NAMES: usize = 256;

/// Snapshot of a directory's identity/mtime used to detect missed changes on reopen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DirStamp {
    pub exists: bool,
    pub is_dir: bool,
    pub modified_ms: i64,
    /// Nanosecond mtime for finer comparison than the public millisecond field.
    pub modified_ns: i128,
}

impl DirStamp {
    /// Captures the current directory stamp. A missing path is represented as
    /// `exists: false`, not an error; other errors map to typed `FsError`.
    pub fn capture(path: &Path) -> Result<Self, FsError> {
        match fs::symlink_metadata(path) {
            Ok(meta) => Ok(Self {
                exists: true,
                is_dir: meta.is_dir(),
                modified_ms: meta.modified().map(system_time_ms).unwrap_or(0),
                modified_ns: meta.modified().map(system_time_ns).unwrap_or(0),
            }),
            Err(error) => {
                let mapped = map_io_error(&error);
                if mapped == FsError::NotFound {
                    Ok(Self::missing())
                } else {
                    Err(mapped)
                }
            }
        }
    }

    pub fn missing() -> Self {
        Self::default()
    }

    /// True when the directory at `path` differs from this stamp (mtime, kind,
    /// or existence changed). Used when a folder is reopened to catch inotify
    /// events that were missed while the watcher was not running.
    pub fn changed_since(&self, path: &Path) -> Result<bool, FsError> {
        let now = Self::capture(path)?;
        Ok(now != *self)
    }
}

/// One debounced notification delivered to the watcher callback.
#[derive(Clone, Debug)]
pub struct WatchBatch {
    /// Changed entry names (bounded to `MAX_NAMES`; lossy only if the OS
    /// produces unrepresentable names, exact bytes preserved on Unix).
    pub names: Vec<OsString>,
    /// A full folder rescan is requested (queue overflow, directory moved or
    /// deleted, or too many names in one burst).
    pub rescan: bool,
    /// Directory stamp captured when the batch was emitted.
    pub stamp: DirStamp,
}

/// Handle to a running watcher. Dropping it asks the thread to stop and joins it.
pub struct WatchGuard {
    stop: Stop,
    join: Option<JoinHandle<()>>,
}

impl WatchGuard {
    /// Requests stop without waiting; the thread exits promptly.
    pub fn request_stop(&self) {
        self.stop.signal();
    }
}

impl Drop for WatchGuard {
    fn drop(&mut self) {
        self.stop.signal();
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

struct Stop {
    flag: Arc<AtomicBool>,
    #[cfg(any(target_os = "linux", target_os = "android"))]
    event: Option<Arc<std::os::fd::OwnedFd>>,
}

impl Stop {
    fn new() -> Result<Self, FsError> {
        let flag = Arc::new(AtomicBool::new(false));
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            use std::os::fd::{FromRawFd, OwnedFd};
            // SAFETY: eventfd(2) takes only flags/initial count and returns a
            // new descriptor or -1; no pointers are involved.
            let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
            if fd < 0 {
                return Err(map_io_error(&std::io::Error::last_os_error()));
            }
            // SAFETY: `fd` is a fresh descriptor owned by this function; it is
            // wrapped in `OwnedFd` which closes it exactly once on drop.
            let event = unsafe { OwnedFd::from_raw_fd(fd) };
            Ok(Self {
                flag,
                event: Some(Arc::new(event)),
            })
        }
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        {
            Ok(Self { flag })
        }
    }

    fn clone_for_thread(&self) -> Self {
        Self {
            flag: Arc::clone(&self.flag),
            #[cfg(any(target_os = "linux", target_os = "android"))]
            event: self.event.as_ref().map(Arc::clone),
        }
    }

    fn is_stopped(&self) -> bool {
        self.flag.load(Ordering::Acquire)
    }

    fn signal(&self) {
        self.flag.store(true, Ordering::Release);
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            use std::os::fd::AsRawFd;
            if let Some(event) = &self.event {
                let one: u64 = 1;
                // SAFETY: `event` is a live eventfd descriptor; `&one` is a
                // readable 8-byte value and eventfd write does not take
                // ownership of the descriptor. EAGAIN when the counter is
                // already non-zero is harmless.
                unsafe {
                    libc::write(
                        event.as_raw_fd(),
                        (&one as *const u64).cast::<libc::c_void>(),
                        8,
                    );
                }
            }
        }
    }
}

/// Starts watching `dir` with the platform backend (inotify on Linux/Android,
/// debounced polling fallback on other hosts). The callback runs on the watcher
/// thread; keep it short (for example, send on a bounded channel).
pub fn watch(
    dir: &Path,
    debounce: Duration,
    callback: impl Fn(WatchBatch) + Send + 'static,
) -> Result<WatchGuard, FsError> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        inotify_watch(dir, debounce, callback)
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    {
        let poll = default_poll_interval(debounce);
        watch_with_poll(dir, debounce, poll, callback)
    }
}

/// Polling fallback watcher (always available; Android uses inotify via [`watch`]).
pub fn watch_with_poll(
    dir: &Path,
    debounce: Duration,
    poll_interval: Duration,
    callback: impl Fn(WatchBatch) + Send + 'static,
) -> Result<WatchGuard, FsError> {
    let dir = dir.to_path_buf();
    let initial = initial_snapshot(&dir)?;
    let debounce = debounce.max(Duration::from_millis(10));
    let poll_interval = poll_interval.max(Duration::from_millis(5));
    let stop = Stop::new()?;
    let thread_stop = stop.clone_for_thread();
    let handle = std::thread::Builder::new()
        .name("rfa-watch".into())
        .spawn(move || {
            run_poll(dir, debounce, poll_interval, initial, thread_stop, callback);
        })
        .map_err(|error| FsError::Other(format!("watch thread: {error}").into()))?;
    Ok(WatchGuard {
        stop,
        join: Some(handle),
    })
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn default_poll_interval(debounce: Duration) -> Duration {
    let quarter = debounce / 4;
    if quarter < Duration::from_millis(10) {
        Duration::from_millis(10)
    } else if quarter > Duration::from_millis(250) {
        Duration::from_millis(250)
    } else {
        quarter
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    exists: bool,
    is_dir: bool,
    modified_ns: i128,
    names: Vec<OsString>,
}

fn initial_snapshot(dir: &Path) -> Result<Snapshot, FsError> {
    let meta = map_io(fs::symlink_metadata(dir))?;
    if !meta.is_dir() {
        return Err(FsError::NotADirectory);
    }
    let snapshot = snapshot_from(dir, &meta, true)?;
    Ok(snapshot)
}

fn scan_loose(dir: &Path) -> Result<Snapshot, FsError> {
    match fs::symlink_metadata(dir) {
        Ok(meta) => snapshot_from(dir, &meta, meta.is_dir()),
        Err(error) => {
            let mapped = map_io_error(&error);
            if mapped == FsError::NotFound {
                Ok(Snapshot {
                    exists: false,
                    is_dir: false,
                    modified_ns: 0,
                    names: Vec::new(),
                })
            } else {
                Err(mapped)
            }
        }
    }
}

fn snapshot_from(dir: &Path, meta: &fs::Metadata, read_names: bool) -> Result<Snapshot, FsError> {
    let mut names = Vec::new();
    if read_names {
        match fs::read_dir(dir) {
            Ok(reader) => {
                for entry in reader {
                    let entry = map_io(entry)?;
                    names.push(entry.file_name());
                }
            }
            Err(error) => {
                let mapped = map_io_error(&error);
                if mapped != FsError::NotFound {
                    return Err(mapped);
                }
            }
        }
    }
    names.sort();
    Ok(Snapshot {
        exists: true,
        is_dir: meta.is_dir(),
        modified_ns: meta.modified().map(system_time_ns).unwrap_or(0),
        names,
    })
}

fn run_poll(
    dir: PathBuf,
    debounce: Duration,
    poll_interval: Duration,
    initial: Snapshot,
    stop: Stop,
    callback: impl Fn(WatchBatch),
) {
    let mut previous = initial;
    let mut pending: Vec<OsString> = Vec::new();
    let mut rescan = false;
    let mut first: Option<Instant> = None;
    let mut last_change = Instant::now();

    while !stop.is_stopped() {
        sleep_interruptible(&stop, poll_interval);
        if stop.is_stopped() {
            break;
        }
        if let Ok(current) = scan_loose(&dir)
            && current != previous
        {
            if current.exists != previous.exists || current.is_dir != previous.is_dir {
                rescan = true;
            }
            if current.modified_ns != previous.modified_ns && current.names == previous.names {
                rescan = true;
            }
            for name in &current.names {
                if !previous.names.contains(name) {
                    push_name(&mut pending, &mut rescan, name);
                }
            }
            for name in &previous.names {
                if !current.names.contains(name) {
                    push_name(&mut pending, &mut rescan, name);
                }
            }
            if current.exists != previous.exists {
                // Directory vanished/appeared: names diff already asks for rescan.
                rescan = true;
            }
            previous = current;
            last_change = Instant::now();
            first.get_or_insert(last_change);
        }
        if let Some(start) = first {
            let quiet = last_change.elapsed() >= debounce;
            let cap = start.elapsed() >= debounce.saturating_mul(5);
            if quiet || cap {
                let stamp = DirStamp::capture(&dir).unwrap_or_else(|_| DirStamp::missing());
                callback(WatchBatch {
                    names: std::mem::take(&mut pending),
                    rescan: std::mem::take(&mut rescan),
                    stamp,
                });
                first = None;
            }
        }
    }
}

fn push_name(pending: &mut Vec<OsString>, rescan: &mut bool, name: &OsString) {
    if pending.len() >= MAX_NAMES {
        *rescan = true;
        return;
    }
    if !pending.contains(name) {
        pending.push(name.clone());
    }
}

fn sleep_interruptible(stop: &Stop, duration: Duration) {
    let end = Instant::now() + duration;
    loop {
        if stop.is_stopped() {
            return;
        }
        let now = Instant::now();
        if now >= end {
            return;
        }
        let remaining = end - now;
        std::thread::sleep(remaining.min(Duration::from_millis(10)));
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn inotify_watch(
    dir: &Path,
    debounce: Duration,
    callback: impl Fn(WatchBatch) + Send + 'static,
) -> Result<WatchGuard, FsError> {
    use std::ffi::CString;
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;

    let debounce = debounce.max(Duration::from_millis(10));
    let dir = dir.to_path_buf();
    let c_path =
        CString::new(dir.as_os_str().as_bytes()).map_err(|_| crate::error::invalid_name())?;

    // SAFETY: inotify_init1(2) takes only flag bits and returns a new
    // descriptor or -1; no pointers are passed.
    let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    if fd < 0 {
        return Err(map_io_error(&std::io::Error::last_os_error()));
    }
    // SAFETY: `fd` is a fresh descriptor owned by this function; OwnedFd
    // closes it exactly once when the watcher thread exits.
    let inotify_fd = unsafe { OwnedFd::from_raw_fd(fd) };

    let mask = libc::IN_CREATE
        | libc::IN_DELETE
        | libc::IN_MOVED_FROM
        | libc::IN_MOVED_TO
        | libc::IN_CLOSE_WRITE
        | libc::IN_MODIFY
        | libc::IN_ATTRIB
        | libc::IN_DELETE_SELF
        | libc::IN_MOVE_SELF
        | libc::IN_ONLYDIR;
    // SAFETY: `c_path` is a valid NUL-terminated path string alive for the
    // call and `fd` is a live inotify descriptor; inotify_add_watch(2) only
    // reads them and returns a watch descriptor or -1.
    let watch_descriptor = unsafe { libc::inotify_add_watch(fd, c_path.as_ptr(), mask) };
    if watch_descriptor < 0 {
        return Err(map_io_error(&std::io::Error::last_os_error()));
    }

    let stop = Stop::new()?;
    let thread_stop = stop.clone_for_thread();
    let callback: Box<dyn Fn(WatchBatch) + Send> = Box::new(callback);
    let handle = std::thread::Builder::new()
        .name("rfa-watch".into())
        .spawn(move || {
            run_inotify(&dir, inotify_fd, debounce, thread_stop, callback);
        })
        .map_err(|error| FsError::Other(format!("watch thread: {error}").into()))?;
    Ok(WatchGuard {
        stop,
        join: Some(handle),
    })
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn run_inotify(
    dir: &Path,
    ino: std::os::fd::OwnedFd,
    debounce: Duration,
    stop: Stop,
    callback: Box<dyn Fn(WatchBatch) + Send>,
) {
    use std::os::fd::AsRawFd;
    use std::os::unix::ffi::OsStringExt;

    let mut buffer = vec![0u8; 64 * 1024];
    let header = std::mem::size_of::<libc::inotify_event>();
    let mut names: Vec<OsString> = Vec::new();
    let mut rescan = false;
    let mut first: Option<Instant> = None;
    let mut last = Instant::now();
    let burst_cap = debounce.saturating_mul(5);

    loop {
        let timeout_ms: i32 = match first {
            None => -1,
            Some(start) => {
                let quiet = debounce.saturating_sub(last.elapsed());
                let due = burst_cap.saturating_sub(start.elapsed());
                quiet.min(due).as_millis().min(i32::MAX as u128) as i32
            }
        };
        let mut fds = [
            libc::pollfd {
                fd: ino.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: stop.event_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        // SAFETY: `fds` points to two initialized pollfd entries valid for
        // this call; `poll(2)` writes only their revents fields.
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), 2, timeout_ms) };
        if ready < 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        if fds[1].revents != 0 {
            break;
        }
        if fds[0].revents & libc::POLLIN != 0 {
            // SAFETY: `ino` is live and `buffer` is a writable slice of
            // `buffer.len()` bytes; read(2) writes at most that many bytes.
            let n = unsafe {
                libc::read(
                    fds[0].fd,
                    buffer.as_mut_ptr().cast::<libc::c_void>(),
                    buffer.len(),
                )
            };
            if n > 0 {
                let total = n as usize;
                let mut off = 0usize;
                while off + header <= total {
                    // SAFETY: `off + header <= total` and buffer[..total] was
                    // just initialized by read(2); read_unaligned avoids any
                    // alignment assumption for inotify_event.
                    let event = unsafe {
                        std::ptr::read_unaligned(
                            buffer.as_ptr().add(off).cast::<libc::inotify_event>(),
                        )
                    };
                    let name_start = off + header;
                    let name_len = event.len as usize;
                    if name_start + name_len > total {
                        break;
                    }
                    let raw_name = &buffer[name_start..name_start + name_len];
                    off = name_start + name_len;
                    if event.mask
                        & (libc::IN_Q_OVERFLOW
                            | libc::IN_DELETE_SELF
                            | libc::IN_MOVE_SELF
                            | libc::IN_IGNORED)
                        != 0
                    {
                        rescan = true;
                        continue;
                    }
                    let end = raw_name
                        .iter()
                        .position(|&byte| byte == 0)
                        .unwrap_or(raw_name.len());
                    if end == 0 {
                        continue;
                    }
                    let bytes = &raw_name[..end];
                    if bytes.ends_with(b".rfa-part") {
                        continue;
                    }
                    let name = OsString::from_vec(bytes.to_vec());
                    if names.len() < MAX_NAMES {
                        if !names.contains(&name) {
                            names.push(name);
                        }
                    } else {
                        rescan = true;
                    }
                }
                last = Instant::now();
                first.get_or_insert(last);
            }
        }
        if let Some(start) = first {
            if last.elapsed() >= debounce || start.elapsed() >= burst_cap {
                let stamp = DirStamp::capture(dir).unwrap_or_else(|_| DirStamp::missing());
                callback(WatchBatch {
                    names: std::mem::take(&mut names),
                    rescan: std::mem::take(&mut rescan),
                    stamp,
                });
                first = None;
            }
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
impl Stop {
    fn event_fd(&self) -> std::os::fd::RawFd {
        use std::os::fd::AsRawFd;
        self.event
            .as_ref()
            .map(|event| event.as_raw_fd())
            .unwrap_or(-1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_name_caps_a_batch_and_requests_rescan() {
        let mut pending = Vec::new();
        let mut rescan = false;
        for i in 0..300 {
            push_name(&mut pending, &mut rescan, &OsString::from(format!("n{i}")));
        }
        assert_eq!(pending.len(), MAX_NAMES);
        assert!(rescan);

        let mut pending = Vec::new();
        let mut rescan = false;
        for _ in 0..10 {
            push_name(&mut pending, &mut rescan, &OsString::from("same"));
        }
        assert_eq!(pending.len(), 1);
        assert!(!rescan);
    }
}
