//! Trash implementation with per-volume trash folders and restore metadata.

use crate::error::{OpError, OpResult, TrashError};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

/// Trash entry metadata for restore capability.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrashEntry {
    pub id: String,
    pub original_path: PathBuf,
    pub trash_path: PathBuf,
    pub deleted_at: u64, // milliseconds since epoch
    pub size: u64,
    pub is_dir: bool,
    pub mime: Option<String>,
}

/// Trash info file stored alongside each trashed item.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrashInfo {
    pub entry: TrashEntry,
    /// For directories, maps child names to their trash IDs.
    pub children: HashMap<String, String>,
}

/// Manages a per-volume trash folder.
#[derive(Clone)]
pub struct Trash {
    root: PathBuf,
    max_entries: usize,
    /// Cached number of `.trashinfo` entries, shared by clones and invalidated
    /// by restore/delete/empty.
    cached_count: Arc<Mutex<Option<usize>>>,
}

impl Trash {
    /// Creates a new trash manager for the given volume root.
    /// The trash folder will be at `<volume_root>/.Trash-<uid>/` on Linux/Android
    /// or `<volume_root>/$Recycle.Bin/` on Windows.
    pub fn new(volume_root: &Path) -> OpResult<Self> {
        let trash_root = Self::find_or_create_trash_root(volume_root)?;
        Ok(Self {
            root: trash_root,
            max_entries: 10000, // Configurable limit
            cached_count: Arc::new(Mutex::new(None)),
        })
    }

    /// Creates a trash manager with a custom root (for testing).
    pub fn with_root(root: PathBuf, max_entries: usize) -> OpResult<Self> {
        if !root.exists() {
            fs::create_dir_all(&root).map_err(|e| OpError::Io {
                code: e.raw_os_error().unwrap_or(-1),
                context: format!("create trash root {}", root.display()),
            })?;
        }
        Ok(Self {
            root,
            max_entries,
            cached_count: Arc::new(Mutex::new(None)),
        })
    }

    fn count_entries(&self) -> OpResult<usize> {
        let mut count = 0usize;
        let read_dir = fs::read_dir(&self.root).map_err(|e| OpError::Io {
            code: e.raw_os_error().unwrap_or(-1),
            context: format!("read trash root {}", self.root.display()),
        })?;
        for entry in read_dir {
            let entry = entry.map_err(|e| OpError::Io {
                code: e.raw_os_error().unwrap_or(-1),
                context: "read trash entry".into(),
            })?;
            if entry.path().extension().and_then(OsStr::to_str) == Some("trashinfo") {
                count += 1;
            }
        }
        Ok(count)
    }

    fn invalidate_count(&self) {
        *self.cached_count.lock().unwrap() = None;
    }

    fn find_or_create_trash_root(volume_root: &Path) -> OpResult<PathBuf> {
        #[cfg(unix)]
        {
            // Get UID from the volume root's metadata (owner of the filesystem).
            // Fallback to a deterministic value if metadata is unavailable.
            use std::os::unix::fs::MetadataExt;
            let uid = fs::metadata(volume_root).map_or(1000, |m| m.uid());
            let trash_name = format!(".Trash-{}", uid);
            let trash_root = volume_root.join(&trash_name);
            if !trash_root.exists() {
                fs::create_dir_all(&trash_root).map_err(|e| OpError::Io {
                    code: e.raw_os_error().unwrap_or(-1),
                    context: format!("create trash root {}", trash_root.display()),
                })?;
                // Set sticky bit so only owner can delete entries
                #[cfg(unix)]
                {
                    let mut perms = fs::metadata(&trash_root)?.permissions();
                    perms.set_mode(0o1700);
                    fs::set_permissions(&trash_root, perms).ok();
                }
            }
            Ok(trash_root)
        }
        #[cfg(windows)]
        {
            let trash_root = volume_root.join("$Recycle.Bin");
            if !trash_root.exists() {
                fs::create_dir_all(&trash_root).map_err(|e| OpError::Io {
                    code: e.raw_os_error().unwrap_or(-1),
                    context: format!("create trash root {}", trash_root.display()),
                })?;
            }
            Ok(trash_root)
        }
    }

    /// Moves a file or directory to trash.
    pub fn trash(&self, path: &Path, mime: Option<String>) -> OpResult<TrashEntry> {
        if !path.exists() {
            return Err(OpError::SourceNotFound(path.display().to_string()));
        }

        let metadata = fs::metadata(path).map_err(|e| OpError::Io {
            code: e.raw_os_error().unwrap_or(-1),
            context: format!("stat {}", path.display()),
        })?;

        let is_dir = metadata.is_dir();
        let size = if is_dir { 0 } else { metadata.len() };

        // Check trash capacity (cached count avoids rescanning every .trashinfo).
        // The guard is held until the entry is committed so concurrent `trash`
        // calls cannot overshoot `max_entries`.
        let mut cached = self.cached_count.lock().unwrap();
        let current_count = match *cached {
            Some(count) => count,
            None => {
                let count = self.count_entries()?;
                *cached = Some(count);
                count
            }
        };
        if current_count >= self.max_entries {
            return Err(OpError::Trash(TrashError::TrashFull {
                max: self.max_entries,
            }));
        }

        let id = Uuid::new_v4().to_string();
        let deleted_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        let trash_path = self.root.join(&id);
        let info_path = self.root.join(format!("{}.trashinfo", id));

        // Move to trash
        fs::rename(path, &trash_path).map_err(|e| OpError::Io {
            code: e.raw_os_error().unwrap_or(-1),
            context: format!("move to trash {}", path.display()),
        })?;

        let entry = TrashEntry {
            id: id.clone(),
            original_path: path.to_path_buf(),
            trash_path: trash_path.clone(),
            deleted_at,
            size,
            is_dir,
            mime,
        };

        let info = TrashInfo {
            entry: entry.clone(),
            children: HashMap::new(),
        };

        // Write trashinfo to a temp file and rename it into place so readers
        // never observe a half-written metadata file.
        let info_json = serde_json::to_vec_pretty(&info)
            .map_err(|e| OpError::Trash(TrashError::InvalidMetadata(e.to_string())))?;
        let tmp_info_path = self.root.join(format!("{}.trashinfo.tmp", id));
        if let Err(error) = fs::write(&tmp_info_path, &info_json) {
            let _ = fs::remove_file(&tmp_info_path);
            let _ = fs::rename(&trash_path, path);
            return Err(OpError::Io {
                code: error.raw_os_error().unwrap_or(-1),
                context: format!("write trashinfo {}", tmp_info_path.display()),
            });
        }
        if let Err(error) = fs::rename(&tmp_info_path, &info_path) {
            let _ = fs::remove_file(&tmp_info_path);
            let _ = fs::rename(&trash_path, path);
            return Err(OpError::Io {
                code: error.raw_os_error().unwrap_or(-1),
                context: format!("commit trashinfo {}", info_path.display()),
            });
        }

        *cached = Some(current_count + 1);

        Ok(entry)
    }

    /// Restores a trashed item to its original location.
    pub fn restore(&self, id: &str) -> OpResult<PathBuf> {
        let info_path = self.root.join(format!("{}.trashinfo", id));
        if !info_path.exists() {
            return Err(OpError::Trash(TrashError::EntryNotFound { id: id.into() }));
        }

        let info_data = fs::read(&info_path).map_err(|e| OpError::Io {
            code: e.raw_os_error().unwrap_or(-1),
            context: format!("read trashinfo {}", info_path.display()),
        })?;
        let info: TrashInfo = serde_json::from_slice(&info_data)
            .map_err(|e| OpError::Trash(TrashError::InvalidMetadata(e.to_string())))?;

        let trash_path = self.root.join(id);
        if !trash_path.exists() {
            return Err(OpError::Trash(TrashError::EntryNotFound { id: id.into() }));
        }

        let original_path = &info.entry.original_path;

        // Handle conflicts at restore destination
        if original_path.exists() {
            // Generate unique name
            let restored_path = crate::conflict::generate_unique_name(original_path);
            fs::rename(&trash_path, &restored_path).map_err(|e| OpError::Io {
                code: e.raw_os_error().unwrap_or(-1),
                context: format!("restore to {}", restored_path.display()),
            })?;
            // Remove trashinfo
            fs::remove_file(&info_path).ok();
            self.invalidate_count();
            return Ok(restored_path);
        }

        // Ensure parent directory exists
        if let Some(parent) = original_path.parent() {
            fs::create_dir_all(parent).map_err(|e| OpError::Io {
                code: e.raw_os_error().unwrap_or(-1),
                context: format!("create parent {}", parent.display()),
            })?;
        }

        fs::rename(&trash_path, original_path).map_err(|e| OpError::Io {
            code: e.raw_os_error().unwrap_or(-1),
            context: format!("restore to {}", original_path.display()),
        })?;

        // Remove trashinfo
        fs::remove_file(&info_path).ok();
        self.invalidate_count();

        Ok(original_path.clone())
    }

    /// Permanently deletes a trashed item.
    pub fn delete_permanently(&self, id: &str) -> OpResult<()> {
        let trash_path = self.root.join(id);
        let info_path = self.root.join(format!("{}.trashinfo", id));

        if trash_path.exists() {
            let meta = fs::metadata(&trash_path).map_err(|e| OpError::Io {
                code: e.raw_os_error().unwrap_or(-1),
                context: format!("stat trash {}", trash_path.display()),
            })?;
            if meta.is_dir() {
                fs::remove_dir_all(&trash_path).map_err(|e| OpError::Io {
                    code: e.raw_os_error().unwrap_or(-1),
                    context: format!("remove_dir_all {}", trash_path.display()),
                })?;
            } else {
                fs::remove_file(&trash_path).map_err(|e| OpError::Io {
                    code: e.raw_os_error().unwrap_or(-1),
                    context: format!("remove_file {}", trash_path.display()),
                })?;
            }
        }

        if info_path.exists() {
            fs::remove_file(&info_path).ok();
        }
        self.invalidate_count();

        Ok(())
    }

    /// Lists all trash entries.
    pub fn list_entries(&self) -> OpResult<Vec<TrashEntry>> {
        let mut entries = Vec::new();
        let read_dir = fs::read_dir(&self.root).map_err(|e| OpError::Io {
            code: e.raw_os_error().unwrap_or(-1),
            context: format!("read trash root {}", self.root.display()),
        })?;

        for entry in read_dir {
            let entry = entry.map_err(|e| OpError::Io {
                code: e.raw_os_error().unwrap_or(-1),
                context: "read trash entry".into(),
            })?;
            let path = entry.path();
            if path.extension().and_then(OsStr::to_str) == Some("trashinfo") {
                let data = fs::read(&path).map_err(|e| OpError::Io {
                    code: e.raw_os_error().unwrap_or(-1),
                    context: format!("read {}", path.display()),
                })?;
                if let Ok(info) = serde_json::from_slice::<TrashInfo>(&data) {
                    entries.push(info.entry);
                }
            }
        }

        // Sort by deletion time (newest first)
        entries.sort_by_key(|e| std::cmp::Reverse(e.deleted_at));
        Ok(entries)
    }

    /// Empties the trash (permanently deletes all entries).
    pub fn empty(&self) -> OpResult<usize> {
        let entries = self.list_entries()?;
        let count = entries.len();
        for entry in entries {
            self.delete_permanently(&entry.id).ok();
        }
        self.invalidate_count();
        Ok(count)
    }

    /// Gets the total size of trash in bytes.
    pub fn total_size(&self) -> OpResult<u64> {
        let entries = self.list_entries()?;
        Ok(entries.iter().map(|e| e.size).sum())
    }

    /// Returns the trash root path.
    pub fn root(&self) -> &Path {
        &self.root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn test_trash_file() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("test.txt");
        fs::write(&file, b"hello").unwrap();

        let trash = Trash::with_root(dir.path().join(".trash"), 100).unwrap();
        let entry = trash.trash(&file, Some("text/plain".into())).unwrap();

        assert!(!file.exists());
        assert!(entry.trash_path.exists());
        assert_eq!(entry.original_path, file);
        assert_eq!(entry.size, 5);
        assert!(!entry.is_dir);

        let info_path = trash.root().join(format!("{}.trashinfo", entry.id));
        assert!(info_path.exists());
    }

    #[test]
    fn test_trash_directory() {
        let dir = tempdir().unwrap();
        let subdir = dir.path().join("subdir");
        fs::create_dir(&subdir).unwrap();
        fs::write(subdir.join("file.txt"), b"content").unwrap();

        let trash = Trash::with_root(dir.path().join(".trash"), 100).unwrap();
        let entry = trash.trash(&subdir, None).unwrap();

        assert!(!subdir.exists());
        assert!(entry.trash_path.exists());
        assert!(entry.is_dir);
        assert_eq!(entry.size, 0);
    }

    #[test]
    fn test_restore_file() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("test.txt");
        fs::write(&file, b"hello").unwrap();

        let trash = Trash::with_root(dir.path().join(".trash"), 100).unwrap();
        let entry = trash.trash(&file, Some("text/plain".into())).unwrap();

        let restored = trash.restore(&entry.id).unwrap();
        assert_eq!(restored, file);
        assert!(file.exists());
        assert_eq!(fs::read_to_string(&file).unwrap(), "hello");
    }

    #[test]
    fn test_restore_with_conflict() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("test.txt");
        fs::write(&file, b"original").unwrap();

        let trash = Trash::with_root(dir.path().join(".trash"), 100).unwrap();
        let entry = trash.trash(&file, Some("text/plain".into())).unwrap();

        // Create a new file at the original location
        fs::write(&file, b"new content").unwrap();

        let restored = trash.restore(&entry.id).unwrap();
        assert_ne!(restored, file);
        assert!(
            restored
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .contains(" (2)")
        );
        assert!(file.exists());
        assert_eq!(fs::read_to_string(&file).unwrap(), "new content");
        assert_eq!(fs::read_to_string(&restored).unwrap(), "original");
    }

    #[test]
    fn test_delete_permanently() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("test.txt");
        fs::write(&file, b"hello").unwrap();

        let trash = Trash::with_root(dir.path().join(".trash"), 100).unwrap();
        let entry = trash.trash(&file, Some("text/plain".into())).unwrap();

        trash.delete_permanently(&entry.id).unwrap();
        assert!(!entry.trash_path.exists());
        let info_path = trash.root().join(format!("{}.trashinfo", entry.id));
        assert!(!info_path.exists());
    }

    #[test]
    fn test_empty_trash() {
        let dir = tempdir().unwrap();
        let file1 = dir.path().join("test1.txt");
        let file2 = dir.path().join("test2.txt");
        fs::write(&file1, b"hello1").unwrap();
        fs::write(&file2, b"hello2").unwrap();

        let trash = Trash::with_root(dir.path().join(".trash"), 100).unwrap();
        trash.trash(&file1, None).unwrap();
        trash.trash(&file2, None).unwrap();

        let count = trash.empty().unwrap();
        assert_eq!(count, 2);
        assert_eq!(trash.list_entries().unwrap().len(), 0);
    }

    #[test]
    fn test_trash_full() {
        let dir = tempdir().unwrap();
        let trash = Trash::with_root(dir.path().join(".trash"), 2).unwrap();

        for i in 0..2 {
            let file = dir.path().join(format!("test{}.txt", i));
            fs::write(&file, b"x").unwrap();
            trash.trash(&file, None).unwrap();
        }

        let file = dir.path().join("test3.txt");
        fs::write(&file, b"x").unwrap();
        let result = trash.trash(&file, None);
        assert!(matches!(
            result,
            Err(OpError::Trash(TrashError::TrashFull { .. }))
        ));
    }
}
