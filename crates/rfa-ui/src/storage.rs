//! Real direct-filesystem storage for the Slint UI (Android all-files access).
//!
//! The WP-9 demo seeds an in-memory tree. When the user grants
//! `MANAGE_EXTERNAL_STORAGE`, the Android shell calls
//! [`crate::store::AppState::enable_real_storage`] with the primary shared
//! storage path and this module lists real directories into [`FsNode`]s.
//!
//! Node IDs are `root:internal` for the storage root and `real:<absolute path>`
//! for every entry below it. Paths are always required to stay inside the
//! configured root; the UI never constructs IDs from user text.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::model::{BackendKind, FsNode, NodeKind, ROOT_INTERNAL_ID};

/// Prefix for real filesystem node IDs.
pub const REAL_PREFIX: &str = "real:";

/// Maximum bytes read into a text preview when opening a real file.
pub const TEXT_PREVIEW_CAP: u64 = 128 * 1024;

fn zeroed_node(
    id: String,
    name: String,
    parent_id: Option<String>,
    kind: NodeKind,
    size: u64,
    modified_at: i64,
    hidden: bool,
) -> FsNode {
    FsNode {
        id,
        name,
        parent_id,
        kind,
        backend: BackendKind::Local,
        size,
        modified_at,
        hidden,
        mime: None,
        content: None,
        image_url: None,
        dimensions: None,
        duration_sec: None,
        archive_format: None,
        archive_entries: None,
        trashed_from_parent_id: None,
        trashed_from_path: None,
        trashed_at: None,
        remote_id: None,
    }
}

/// Virtual root node shown in the browser ("Internal storage").
pub fn root_node() -> FsNode {
    zeroed_node(
        ROOT_INTERNAL_ID.to_string(),
        "Internal storage".to_string(),
        None,
        NodeKind::Dir,
        0,
        0,
        false,
    )
}

/// ID for an absolute path inside the storage root.
pub fn id_for_path(path: &Path) -> String {
    format!("{REAL_PREFIX}{}", path.to_string_lossy())
}

/// Absolute path encoded by a real node ID (not validated against a root here).
pub fn path_for_id(id: &str) -> Option<PathBuf> {
    id.strip_prefix(REAL_PREFIX).map(PathBuf::from)
}

/// Whether the ID refers to the real-storage tree (root or a real node).
pub fn is_real_id(id: &str) -> bool {
    id == ROOT_INTERNAL_ID || id.starts_with(REAL_PREFIX)
}

/// Resolve a location ID to a directory path, enforcing containment in `root`.
pub fn dir_path_for_location(location_id: &str, root: &Path) -> Option<PathBuf> {
    if location_id == ROOT_INTERNAL_ID {
        return Some(root.to_path_buf());
    }
    let path = path_for_id(location_id)?;
    path_inside_root(&path, root).then_some(path)
}

fn path_inside_root(path: &Path, root: &Path) -> bool {
    path == root || path.starts_with(root)
}

fn entry_modified(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64)
}

/// List `dir` and convert its direct entries into [`FsNode`]s whose parent is
/// `location_id`. Unreadable entries are skipped; an unreadable directory
/// returns a user-facing error string.
pub fn list_dir(root: &Path, dir: &Path, location_id: &str) -> Result<Vec<FsNode>, String> {
    if !path_inside_root(dir, root) {
        return Err("Path is outside the storage root".to_string());
    }
    let read = fs::read_dir(dir).map_err(|e| format!("Cannot read folder: {e}"))?;
    let mut out = Vec::new();
    for entry in read.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.is_empty() {
            continue;
        }
        let kind = if meta.is_dir() {
            NodeKind::Dir
        } else {
            NodeKind::File
        };
        let hidden = name.starts_with('.');
        out.push(zeroed_node(
            id_for_path(&path),
            name,
            Some(location_id.to_string()),
            kind,
            if meta.is_file() { meta.len() } else { 0 },
            entry_modified(&meta),
            hidden,
        ));
    }
    Ok(out)
}

/// Load (or refresh) the children of `location_id` inside `nodes`.
///
/// Previously listed real descendants of the directory are removed first so
/// re-entering a folder reflects filesystem changes; ancestors stay cached so
/// breadcrumbs can still resolve their names.
pub fn load_children(
    nodes: &mut Vec<FsNode>,
    root: &Path,
    location_id: &str,
) -> Result<(), String> {
    let Some(dir) = dir_path_for_location(location_id, root) else {
        return Ok(());
    };
    let fresh = list_dir(root, &dir, location_id)?;

    if location_id == ROOT_INTERNAL_ID {
        // Replace every previously loaded real entry.
        nodes.retain(|n| !is_real_id(&n.id));
        if !nodes.iter().any(|n| n.id == ROOT_INTERNAL_ID) {
            nodes.insert(0, root_node());
        }
    } else {
        // Remove old real entries at or below this directory, keeping the
        // directory node itself.
        nodes.retain(|n| {
            if n.id == location_id {
                return true;
            }
            match path_for_id(&n.id) {
                Some(p) => !(p == dir || p.starts_with(&dir)),
                None => true,
            }
        });
        if !nodes.iter().any(|n| n.id == location_id) {
            nodes.push(zeroed_node(
                location_id.to_string(),
                dir.file_name().map_or_else(
                    || dir.to_string_lossy().into_owned(),
                    |s| s.to_string_lossy().into_owned(),
                ),
                Some(ROOT_INTERNAL_ID.to_string()),
                NodeKind::Dir,
                0,
                0,
                false,
            ));
        }
    }
    nodes.extend(fresh);
    Ok(())
}

/// Read a bounded UTF-8 text preview for a real file. Returns `None` for
/// binary data, directories, missing/unreadable files, or non-real IDs.
pub fn read_text_preview(node_id: &str, max_bytes: u64) -> Option<String> {
    let path = path_for_id(node_id)?;
    let file = File::open(path).ok()?;
    let mut buf = Vec::new();
    file.take(max_bytes).read_to_end(&mut buf).ok()?;
    if buf.is_empty() {
        return Some(String::new());
    }
    // Reject binary-looking files (NUL bytes or invalid UTF-8).
    if buf.contains(&0) {
        return None;
    }
    String::from_utf8(buf).ok()
}

/// Validate a single filename entered by the user.
pub fn validate_name(name: &str) -> Result<&str, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Name cannot be empty".to_string());
    }
    if trimmed == "." || trimmed == ".." {
        return Err("Name is reserved".to_string());
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains('\0') {
        return Err("Name contains an invalid character".to_string());
    }
    if trimmed.chars().count() > 200 {
        return Err("Name is too long".to_string());
    }
    Ok(trimmed)
}

/// Create a folder in the real directory identified by `parent_id`.
pub fn create_folder(root: &Path, parent_id: &str, name: &str) -> Result<PathBuf, String> {
    let name = validate_name(name)?;
    let parent = dir_path_for_location(parent_id, root)
        .ok_or_else(|| "Cannot create a folder here".to_string())?;
    let target = parent.join(name);
    if target.exists() {
        return Err(format!("A file or folder named \"{name}\" already exists"));
    }
    fs::create_dir(&target).map_err(|e| format!("Cannot create folder: {e}"))?;
    Ok(target)
}

/// Rename a real file/folder. Returns the old parent directory so the caller
/// can reload it.
pub fn rename_path(root: &Path, node_id: &str, new_name: &str) -> Result<PathBuf, String> {
    let new_name = validate_name(new_name)?;
    let path = path_for_id(node_id).ok_or_else(|| "Cannot rename this item".to_string())?;
    if !path_inside_root(&path, root) || path == root {
        return Err("Cannot rename this item".to_string());
    }
    let parent = path
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "Cannot rename this item".to_string())?;
    let target = parent.join(new_name);
    if target == path {
        return Ok(parent);
    }
    if target.exists() {
        return Err(format!(
            "A file or folder named \"{new_name}\" already exists"
        ));
    }
    fs::rename(&path, &target).map_err(|e| format!("Cannot rename: {e}"))?;
    Ok(parent)
}

/// Human-readable absolute path for a real location ID (for "copy path").
pub fn display_path(root: &Path, location_id: &str) -> Option<String> {
    dir_path_for_location(location_id, root).map(|p| p.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rustyfiles-storage-test-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn lists_real_children_and_reloads_refreshes() {
        let root = temp_root("list");
        fs::create_dir(root.join("Docs")).unwrap();
        fs::write(root.join("notes.txt"), b"hello").unwrap();
        fs::write(root.join(".hidden"), b"x").unwrap();

        let mut nodes = vec![root_node()];
        load_children(&mut nodes, &root, ROOT_INTERNAL_ID).unwrap();
        let names: Vec<&str> = nodes
            .iter()
            .filter(|n| n.parent_id.as_deref() == Some(ROOT_INTERNAL_ID))
            .map(|n| n.name.as_str())
            .collect();
        assert!(names.contains(&"Docs"));
        assert!(names.contains(&"notes.txt"));
        assert!(names.contains(&".hidden"));
        let docs = nodes.iter().find(|n| n.name == "Docs").unwrap().clone();
        assert_eq!(docs.kind, NodeKind::Dir);

        // Entering the folder loads its children; adding a file is reflected on reload.
        fs::write(root.join("Docs").join("a.md"), b"# a").unwrap();
        load_children(&mut nodes, &root, &docs.id).unwrap();
        assert!(
            nodes
                .iter()
                .any(|n| n.parent_id.as_deref() == Some(docs.id.as_str()) && n.name == "a.md")
        );
        fs::write(root.join("new.txt"), b"new").unwrap();
        load_children(&mut nodes, &root, ROOT_INTERNAL_ID).unwrap();
        assert!(nodes.iter().any(|n| n.name == "new.txt"));
        assert!(
            !nodes
                .iter()
                .any(|n| n.parent_id.as_deref() == Some(docs.id.as_str()))
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn text_preview_reads_utf8_and_rejects_binary() {
        let root = temp_root("preview");
        let text = root.join("hello.txt");
        fs::write(&text, b"hello world").unwrap();
        let bin = root.join("blob.bin");
        let mut f = File::create(&bin).unwrap();
        f.write_all(&[0u8, 1, 2, 3]).unwrap();

        assert_eq!(
            read_text_preview(&id_for_path(&text), TEXT_PREVIEW_CAP).as_deref(),
            Some("hello world")
        );
        assert_eq!(
            read_text_preview(&id_for_path(&bin), TEXT_PREVIEW_CAP),
            None
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn create_and_rename_real_entries() {
        let root = temp_root("mutate");
        let created = create_folder(&root, ROOT_INTERNAL_ID, "New Folder").unwrap();
        assert!(created.is_dir());
        let id = id_for_path(&created);
        assert!(create_folder(&root, ROOT_INTERNAL_ID, "New Folder").is_err());
        rename_path(&root, &id, "Renamed").unwrap();
        assert!(root.join("Renamed").is_dir());
        assert!(!root.join("New Folder").exists());
        assert!(create_folder(&root, ROOT_INTERNAL_ID, "../escape").is_err());
        assert!(create_folder(&root, ROOT_INTERNAL_ID, "  ").is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_paths_outside_root() {
        let root = temp_root("escape");
        assert!(dir_path_for_location("real:/etc", &root).is_none());
        assert!(list_dir(&root, Path::new("/"), ROOT_INTERNAL_ID).is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
