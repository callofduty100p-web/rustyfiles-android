//! Conflict resolution for file operations.

pub use crate::error::{ConflictError, ConflictPolicy, OpError, OpResult};
use rfa_api::FsError;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Resolves a conflict for a destination path.
pub fn resolve_conflict(
    dest: &Path,
    policy: ConflictPolicy,
    is_dir: bool,
) -> OpResult<Option<PathBuf>> {
    if !dest.exists() {
        return Ok(Some(dest.to_path_buf()));
    }

    let dest_meta = std::fs::metadata(dest).map_err(|e| OpError::Io {
        code: e.raw_os_error().unwrap_or(-1),
        context: format!("stat {}", dest.display()),
    })?;
    let dest_is_dir = dest_meta.is_dir();

    match (policy, is_dir, dest_is_dir) {
        (ConflictPolicy::Replace, _, _) => {
            // Remove existing and proceed
            if dest_is_dir {
                std::fs::remove_dir_all(dest).map_err(|e| OpError::Io {
                    code: e.raw_os_error().unwrap_or(-1),
                    context: format!("remove_dir_all {}", dest.display()),
                })?;
            } else {
                std::fs::remove_file(dest).map_err(|e| OpError::Io {
                    code: e.raw_os_error().unwrap_or(-1),
                    context: format!("remove_file {}", dest.display()),
                })?;
            }
            Ok(Some(dest.to_path_buf()))
        }
        (ConflictPolicy::Skip, _, _) => {
            Ok(None) // Skip this file
        }
        (ConflictPolicy::KeepBoth, _, _) => Ok(Some(generate_unique_name(dest))),
        (ConflictPolicy::Ask, _, _) => {
            // In automatic mode, treat as skip with error
            if is_dir && !dest_is_dir {
                Err(OpError::Conflict(ConflictError::CannotReplaceFileWithDir {
                    path: dest.to_path_buf(),
                }))
            } else if !is_dir && dest_is_dir {
                Err(OpError::Conflict(ConflictError::CannotReplaceDirWithFile {
                    path: dest.to_path_buf(),
                }))
            } else if dest_is_dir {
                Err(OpError::Conflict(ConflictError::DirectoryExists {
                    path: dest.to_path_buf(),
                }))
            } else {
                Err(OpError::Conflict(ConflictError::FileExists {
                    path: dest.to_path_buf(),
                }))
            }
        }
    }
}

/// Generates a unique name by appending a counter (e.g., "file (2).txt").
pub fn generate_unique_name(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or(Path::new(""));
    let file_name = path.file_name().and_then(OsStr::to_str).unwrap_or("file");
    let stem = path
        .file_stem()
        .and_then(OsStr::to_str)
        .unwrap_or(file_name);
    let extension = path
        .extension()
        .and_then(OsStr::to_str)
        .map(|e| format!(".{}", e))
        .unwrap_or_default();

    for n in 2..10000 {
        let new_name = format!("{} ({}){}", stem, n, extension);
        let new_path = parent.join(new_name);
        if !new_path.exists() {
            return new_path;
        }
    }

    // Fallback: use UUID
    let uuid = uuid::Uuid::new_v4().to_string();
    let new_name = format!("{}_{}{}", stem, uuid, extension);
    parent.join(new_name)
}

/// Batch conflict resolver with "apply to all" support.
pub struct ConflictResolver {
    default_policy: ConflictPolicy,
    apply_to_all: Option<ConflictPolicy>,
}

impl ConflictResolver {
    pub fn new(default_policy: ConflictPolicy) -> Self {
        Self {
            default_policy,
            apply_to_all: None,
        }
    }

    pub fn resolve(&mut self, dest: &Path, is_dir: bool) -> OpResult<Option<PathBuf>> {
        let policy = self.apply_to_all.unwrap_or(self.default_policy);
        let result = resolve_conflict(dest, policy, is_dir)?;

        // If policy was Ask and we got a conflict, we can't auto-resolve
        // The caller should prompt the user and call set_apply_to_all
        Ok(result)
    }

    pub fn set_apply_to_all(&mut self, policy: ConflictPolicy) {
        self.apply_to_all = Some(policy);
    }

    pub fn clear_apply_to_all(&mut self) {
        self.apply_to_all = None;
    }

    pub fn current_policy(&self) -> ConflictPolicy {
        self.apply_to_all.unwrap_or(self.default_policy)
    }
}

/// Validates a single path component.
pub fn validate_name(name: &OsStr) -> Result<(), FsError> {
    if name.is_empty() {
        return Err(FsError::Other("invalid name".into()));
    }
    if name == "." || name == ".." {
        return Err(FsError::Other("invalid name".into()));
    }
    let bytes = os_str_bytes(name);
    for &b in &bytes {
        if b == 0 || b == b'/' {
            return Err(FsError::Other("invalid name".into()));
        }
        #[cfg(windows)]
        if b == b'\\' || b == b':' {
            return Err(FsError::Other("invalid name".into()));
        }
    }
    Ok(())
}

#[cfg(unix)]
fn os_str_bytes(name: &OsStr) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    name.as_bytes().to_vec()
}

#[cfg(not(unix))]
fn os_str_bytes(name: &OsStr) -> Vec<u8> {
    name.to_string_lossy().into_owned().into_bytes()
}

impl std::str::FromStr for ConflictPolicy {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "Replace" => Ok(ConflictPolicy::Replace),
            "Skip" => Ok(ConflictPolicy::Skip),
            "KeepBoth" => Ok(ConflictPolicy::KeepBoth),
            "Ask" => Ok(ConflictPolicy::Ask),
            _ => Err(()),
        }
    }
}

/// Plan type for handling conflicts during batch operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictPlan {
    /// Apply the same policy to every conflict (already done via apply_to_all).
    ApplyToAll,
    /// Compare sources and destinations before deciding.
    Compare,
    /// Merge directories instead of replacing them.
    Merge,
}

impl ConflictPlan {
    /// Returns a human-readable label for the UI.
    pub fn label(self) -> &'static str {
        match self {
            ConflictPlan::ApplyToAll => "Apply to All",
            ConflictPlan::Compare => "Compare",
            ConflictPlan::Merge => "Merge Folders",
        }
    }

    /// Returns whether this plan type supports a default per-item policy.
    pub fn supports_default_policy(self) -> bool {
        matches!(self, ConflictPlan::ApplyToAll | ConflictPlan::Compare)
    }
}

/// Result of comparing two conflicting entries for the Compare plan.
#[derive(Debug, Clone)]
pub struct ConflictComparison {
    pub source_path: std::path::PathBuf,
    pub dest_path: std::path::PathBuf,
    pub source_size: u64,
    pub dest_size: u64,
    pub source_modified_ms: i64,
    pub dest_modified_ms: i64,
    pub source_kind: rfa_api::Kind,
    pub dest_kind: rfa_api::Kind,
}

impl ConflictComparison {
    pub fn newer(&self) -> Option<&std::path::PathBuf> {
        match self.source_modified_ms.cmp(&self.dest_modified_ms) {
            std::cmp::Ordering::Greater => Some(&self.source_path),
            std::cmp::Ordering::Less => Some(&self.dest_path),
            std::cmp::Ordering::Equal => None,
        }
    }

    pub fn larger(&self) -> Option<&std::path::PathBuf> {
        match self.source_size.cmp(&self.dest_size) {
            std::cmp::Ordering::Greater => Some(&self.source_path),
            std::cmp::Ordering::Less => Some(&self.dest_path),
            std::cmp::Ordering::Equal => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn test_generate_unique_name() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("file.txt");
        fs::write(&path, b"content").unwrap();

        let unique = generate_unique_name(&path);
        assert_eq!(unique.file_name().unwrap(), "file (2).txt");
        assert!(!unique.exists());

        fs::write(&unique, b"content2").unwrap();
        let unique2 = generate_unique_name(&path);
        assert_eq!(unique2.file_name().unwrap(), "file (3).txt");
    }

    #[test]
    fn test_resolve_conflict_replace() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("file.txt");
        fs::write(&path, b"old").unwrap();

        let result = resolve_conflict(&path, ConflictPolicy::Replace, false).unwrap();
        assert_eq!(result, Some(path.clone()));
        assert!(!path.exists()); // Old file removed
    }

    #[test]
    fn test_resolve_conflict_skip() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("file.txt");
        fs::write(&path, b"old").unwrap();

        let result = resolve_conflict(&path, ConflictPolicy::Skip, false).unwrap();
        assert_eq!(result, None);
        assert!(path.exists());
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");
    }

    #[test]
    fn test_resolve_conflict_keep_both() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("file.txt");
        fs::write(&path, b"old").unwrap();

        let result = resolve_conflict(&path, ConflictPolicy::KeepBoth, false).unwrap();
        assert!(result.is_some());
        let new_path = result.unwrap();
        assert_ne!(new_path, path);
        assert!(path.exists());
        assert!(!new_path.exists());
    }

    #[test]
    fn test_conflict_resolver_apply_to_all() {
        let dir = tempdir().unwrap();
        let path1 = dir.path().join("file1.txt");
        let path2 = dir.path().join("file2.txt");
        fs::write(&path1, b"old1").unwrap();
        fs::write(&path2, b"old2").unwrap();

        let mut resolver = ConflictResolver::new(ConflictPolicy::Ask);
        resolver.set_apply_to_all(ConflictPolicy::Replace);

        let result1 = resolver.resolve(&path1, false).unwrap();
        assert_eq!(result1, Some(path1.clone()));

        let result2 = resolver.resolve(&path2, false).unwrap();
        assert_eq!(result2, Some(path2.clone()));
    }

    #[test]
    fn test_conflict_plan_labels() {
        assert_eq!(ConflictPlan::ApplyToAll.label(), "Apply to All");
        assert_eq!(ConflictPlan::Compare.label(), "Compare");
        assert_eq!(ConflictPlan::Merge.label(), "Merge Folders");
        assert!(ConflictPlan::ApplyToAll.supports_default_policy());
        assert!(ConflictPlan::Compare.supports_default_policy());
        assert!(!ConflictPlan::Merge.supports_default_policy());
    }

    #[test]
    fn test_conflict_comparison_newer() {
        let comp = ConflictComparison {
            source_path: std::path::PathBuf::from("/src/a.txt"),
            dest_path: std::path::PathBuf::from("/dst/a.txt"),
            source_size: 100,
            dest_size: 200,
            source_modified_ms: 2000,
            dest_modified_ms: 1000,
            source_kind: rfa_api::Kind::File,
            dest_kind: rfa_api::Kind::File,
        };
        assert_eq!(comp.newer(), Some(&std::path::PathBuf::from("/src/a.txt")));
        assert_eq!(comp.larger(), Some(&std::path::PathBuf::from("/dst/a.txt")));

        let comp_equal = ConflictComparison {
            source_modified_ms: 1000,
            dest_modified_ms: 1000,
            ..comp
        };
        assert!(comp_equal.newer().is_none());
    }
}
