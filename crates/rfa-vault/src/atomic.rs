//! Atomic file helpers shared by the vault and backup engines.
//!
//! New content is always written to a uniquely named temporary file in the
//! destination directory, flushed with `sync_all`, and only then moved into
//! place. The original file is never opened for truncation, so an interrupted
//! write or a failed flush leaves the previous contents untouched.
//!
//! Temp files names are random and carry no user file name for vault metadata.

use crate::crypto::random_hex;
use crate::error::VaultError;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// Removes a temporary file on drop unless disarmed after a successful commit.
pub(crate) struct TempGuard {
    path: PathBuf,
    armed: bool,
}

impl TempGuard {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn parent_dir(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

/// Creates a new uniquely named temporary file next to `dest`.
///
/// `tag` is a short ASCII marker (never contains user file names for vault data).
/// The returned guard deletes the file on drop unless disarmed or committed.
pub(crate) fn create_temp_file(dest: &Path, tag: &str) -> Result<(File, TempGuard), VaultError> {
    let parent = parent_dir(dest);
    let suffix = random_hex(8)?;
    let name = format!(".rfa-{tag}-{suffix}.tmp");
    let path = parent.join(name);
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    Ok((file, TempGuard::new(path)))
}

/// Best-effort fsync of a directory entry after a rename/link.
///
/// Some Android volumes (FUSE, SD cards, FAT) reject fsync on directories, so a
/// failure here cannot be treated as a failed commit. The file contents
/// themselves are always fsynced before the rename.
pub(crate) fn sync_parent_dir(path: &Path) {
    let dir = parent_dir(path);
    if let Ok(handle) = File::open(dir) {
        let _ = handle.sync_all();
    }
}

/// Atomically replaces `dest` with `bytes` (temp file + fsync + rename).
pub(crate) fn write_atomic(dest: &Path, bytes: &[u8]) -> Result<(), VaultError> {
    write_atomic_with_hook(dest, bytes, |_| Ok(()))
}

/// Same as [`write_atomic`], with a test hook run after the temp file is synced
/// and before the rename. If the hook fails, `dest` is untouched and the temp
/// file is removed.
pub(crate) fn write_atomic_with_hook<F>(
    dest: &Path,
    bytes: &[u8],
    hook: F,
) -> Result<(), VaultError>
where
    F: FnOnce(&Path) -> Result<(), VaultError>,
{
    let (mut file, mut guard) = create_temp_file(dest, "atomic")?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    hook(guard.path())?;
    fs::rename(guard.path(), dest)?;
    guard.disarm();
    sync_parent_dir(dest);
    Ok(())
}

/// Commits a synced temporary file to `dest` without overwriting an existing file.
///
/// Uses `hard_link` first because it fails atomically with `AlreadyExists` on
/// POSIX filesystems. Some Android storage backends (FUSE/FAT) do not support
/// hard links; for those the code falls back to an existence check followed by
/// `rename`, which has a small TOCTOU window that is documented in the report.
pub(crate) fn commit_new_file(temp: &Path, dest: &Path) -> Result<(), VaultError> {
    match fs::hard_link(temp, dest) {
        Ok(()) => {
            sync_parent_dir(dest);
            // The TempGuard at the call site removes the extra link.
            Ok(())
        }
        Err(err) if err.kind() == ErrorKind::AlreadyExists => {
            Err(VaultError::DestinationExists(dest.to_path_buf()))
        }
        Err(_) => {
            if dest.exists() {
                return Err(VaultError::DestinationExists(dest.to_path_buf()));
            }
            fs::rename(temp, dest)?;
            sync_parent_dir(dest);
            Ok(())
        }
    }
}

/// Atomically replaces `dest` with an already-synced temporary file.
pub(crate) fn replace_file_atomic(temp: &Path, dest: &Path) -> Result<(), VaultError> {
    fs::rename(temp, dest)?;
    sync_parent_dir(dest);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn read_to_string(path: &Path) -> String {
        let mut out = String::new();
        File::open(path)
            .expect("open")
            .read_to_string(&mut out)
            .expect("read");
        out
    }

    fn count_temp_files(dir: &Path) -> usize {
        fs::read_dir(dir)
            .expect("read_dir")
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp"))
            .count()
    }

    #[test]
    fn atomic_write_replaces_and_leaves_no_temp_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let dest = dir.path().join("state.dat");
        write_atomic(&dest, b"first").expect("write first");
        assert_eq!(read_to_string(&dest), "first");
        write_atomic(&dest, b"second").expect("write second");
        assert_eq!(read_to_string(&dest), "second");
        assert_eq!(count_temp_files(dir.path()), 0);
    }

    #[test]
    fn atomic_write_failure_keeps_original_and_cleans_temp() {
        let dir = tempfile::tempdir().expect("tempdir");
        let dest = dir.path().join("state.dat");
        write_atomic(&dest, b"original").expect("write original");

        let result = write_atomic_with_hook(&dest, b"replacement", |_temp| {
            Err(VaultError::CorruptData(
                "injected failure before rename".into(),
            ))
        });
        assert!(matches!(result, Err(VaultError::CorruptData(_))));
        assert_eq!(read_to_string(&dest), "original");
        assert_eq!(count_temp_files(dir.path()), 0);
    }

    #[test]
    fn commit_new_file_refuses_to_overwrite() {
        let dir = tempfile::tempdir().expect("tempdir");
        let dest = dir.path().join("out.bin");
        fs::write(&dest, b"existing").expect("seed");

        let (mut file, mut guard) = create_temp_file(&dest, "extract").expect("temp");
        file.write_all(b"new").expect("write temp");
        file.sync_all().expect("sync");
        drop(file);

        let err = commit_new_file(guard.path(), &dest).expect_err("must not overwrite");
        assert!(matches!(err, VaultError::DestinationExists(_)));
        assert_eq!(read_to_string(&dest), "existing");
        drop(guard);

        let (mut file, mut guard) = create_temp_file(&dest, "extract").expect("temp");
        file.write_all(b"fresh").expect("write temp");
        file.sync_all().expect("sync");
        drop(file);
        let other = dir.path().join("fresh.bin");
        commit_new_file(guard.path(), &other).expect("commit new");
        assert_eq!(read_to_string(&other), "fresh");
        guard.disarm();
        let _ = fs::remove_file(guard.path());
        assert_eq!(count_temp_files(dir.path()), 0);
    }
}
