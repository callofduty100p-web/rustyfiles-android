//! Capacity statistics for a mounted volume.
//!
//! `statvfs` is the primary source on Unix (Linux, Android); a `df -P -k`
//! fallback is available for platforms or sandboxes where `statvfs` is
//! unavailable. The text parser is pure and unit-tested on every host.

use std::path::Path;

use rfa_api::FsError;

/// Byte capacity of a mounted filesystem, as reported by the OS.
///
/// Android's `StatFs` definition is used: `total = blocks * block_size`,
/// `available = bavail * block_size` (space usable by unprivileged apps) and
/// `free = bfree * block_size` (including root-reserved blocks). `used` is
/// derived as `total - free` so the three numbers are always consistent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VolumeStats {
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub available_bytes: u64,
    pub block_size: u64,
}

impl VolumeStats {
    pub fn used_bytes(&self) -> u64 {
        self.total_bytes.saturating_sub(self.free_bytes)
    }
}

/// Converts raw POSIX `statvfs` counters to bytes, saturating on overflow.
pub fn volume_stats_from_blocks(
    blocks: u64,
    bfree: u64,
    bavail: u64,
    block_size: u64,
) -> VolumeStats {
    let total_bytes = blocks.saturating_mul(block_size);
    let free_bytes = bfree.min(blocks).saturating_mul(block_size);
    let available_bytes = bavail.min(bfree).min(blocks).saturating_mul(block_size);
    VolumeStats {
        total_bytes,
        free_bytes,
        available_bytes,
        block_size,
    }
}

/// Parses one line of `df -P -k` output with the numeric columns in
/// `1024-byte` blocks. The filesystem name may contain spaces, so columns are
/// read from the right: `... blocks used available capacity mountpoint`.
pub fn parse_dfn_line(line: &str) -> Option<VolumeStats> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    if fields.len() < 6 {
        return None;
    }
    let n = fields.len();
    let blocks: u64 = fields[n - 5].parse().ok()?;
    let used: u64 = fields[n - 4].parse().ok()?;
    let available: u64 = fields[n - 3].parse().ok()?;
    let capacity = fields[n - 2].strip_suffix('%')?.parse::<u8>().ok()?;
    if capacity > 100 {
        return None;
    }
    // `df -P -k` reports 1024-byte blocks: scale to bytes, keeping `used`
    // exact rather than deriving it from blocks.
    let block_size = 1024u64;
    let total_bytes = blocks.saturating_mul(block_size);
    let free_bytes = total_bytes.saturating_sub(used.saturating_mul(block_size));
    let available_bytes = available.saturating_mul(block_size);
    Some(VolumeStats {
        total_bytes,
        free_bytes,
        available_bytes,
        block_size,
    })
}

/// Capacity of the filesystem containing `path`.
///
/// On Unix this calls `statvfs(3)` (available on Android's bionic libc).
#[cfg(unix)]
pub fn volume_stats(path: &Path) -> Result<VolumeStats, FsError> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let c_path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| FsError::Other("path contains NUL; cannot statvfs".into()))?;
    let mut out = std::mem::MaybeUninit::<libc::statvfs>::zeroed();
    // SAFETY: `c_path` is a valid NUL-terminated C string borrowed for the call
    // and `out` is a writable, correctly sized `statvfs` buffer. `statvfs`
    // only writes to `out` on success (return value 0).
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), out.as_mut_ptr()) };
    if rc != 0 {
        let err = std::io::Error::last_os_error();
        return Err(rfa_api::FsError::from(err));
    }
    // SAFETY: `statvfs` returned 0, so `out` has been initialized.
    let stats = unsafe { out.assume_init() };
    // On 64-bit Unix these fields are already u64; on 32-bit they are u32.
    #[allow(clippy::unnecessary_cast)]
    let (blocks, bfree, bavail, frsize) = (
        stats.f_blocks as u64,
        stats.f_bfree as u64,
        stats.f_bavail as u64,
        stats.f_frsize as u64,
    );
    Ok(volume_stats_from_blocks(
        blocks,
        bfree,
        bavail,
        frsize.max(1),
    ))
}

/// Non-Unix fallback: runs `df -P -k` and parses the last line.
#[cfg(not(unix))]
pub fn volume_stats(path: &Path) -> Result<VolumeStats, FsError> {
    let output = std::process::Command::new("df")
        .arg("-P")
        .arg("-k")
        .arg(path)
        .output()
        .map_err(|e| FsError::Other(format!("df failed to start: {e}").into()))?;
    if !output.status.success() {
        return Err(FsError::Other("df returned an error".into()));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .skip(1)
        .rev()
        .find_map(parse_dfn_line)
        .ok_or_else(|| FsError::Other("could not parse df output".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_counters_convert_to_bytes_and_used() {
        // Redmi Note 8 Pro sample: ~110 GiB total, 41 GiB used, 68 GiB avail.
        let stats = volume_stats_from_blocks(28_800_000, 17_000_000, 16_000_000, 4096);
        assert_eq!(stats.total_bytes, 28_800_000 * 4096);
        assert_eq!(stats.used_bytes(), (28_800_000 - 17_000_000) * 4096);
        assert_eq!(stats.available_bytes, 16_000_000 * 4096);
        assert!(stats.available_bytes <= stats.free_bytes);
    }

    #[test]
    fn block_counters_saturate_on_hostile_values() {
        let stats = volume_stats_from_blocks(u64::MAX, u64::MAX, u64::MAX, 4096);
        assert_eq!(stats.total_bytes, u64::MAX);
        assert_eq!(stats.free_bytes, u64::MAX);
        assert_eq!(stats.available_bytes, u64::MAX);
        assert_eq!(stats.used_bytes(), 0);
        let stats = volume_stats_from_blocks(100, 120, 130, 4096);
        assert_eq!(stats.free_bytes, 100 * 4096);
        assert_eq!(stats.available_bytes, 100 * 4096);
    }

    #[test]
    fn parses_standard_and_space_containing_df_lines() {
        let line = "/dev/block/dm-5 28723200 10512384 18210816 37% /storage/emulated/0";
        let stats = parse_dfn_line(line).unwrap();
        assert_eq!(stats.total_bytes, 28_723_200 * 1024);
        assert_eq!(stats.free_bytes, (28_723_200u64 - 10_512_384) * 1024);
        assert_eq!(stats.available_bytes, 18_210_816 * 1024);

        // Filesystem names may contain spaces; numeric columns are read from the right.
        let spaced = "/dev/fuse with spaces 2000 500 1500 25% /storage/emulated/0";
        let stats = parse_dfn_line(spaced).unwrap();
        assert_eq!(stats.total_bytes, 2000 * 1024);
        assert_eq!(stats.available_bytes, 1500 * 1024);

        assert!(parse_dfn_line("Filesystem 1K-blocks Used Available Capacity Mounted").is_none());
        assert!(parse_dfn_line("short line").is_none());
        assert!(parse_dfn_line("/dev/x 10 2 8 bad% /mnt").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn volume_stats_reports_real_filesystem_for_temp_dir() {
        let dir = std::env::temp_dir();
        let stats = volume_stats(&dir).expect("statvfs on temp dir");
        assert!(stats.total_bytes > 0);
        assert!(stats.used_bytes() <= stats.total_bytes);
        assert!(stats.available_bytes <= stats.total_bytes);
        assert!(stats.block_size >= 1);
    }

    #[cfg(unix)]
    #[test]
    fn volume_stats_maps_missing_path_to_error() {
        let missing = std::env::temp_dir().join("rfa-volume-stats-does-not-exist-xyz");
        assert!(volume_stats(&missing).is_err());
    }
}
