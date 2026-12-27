//! Real-storage mode for the UI store (Android shared storage / host opt-in).
//!
//! The UI model (`FsNode`) is kept, but real nodes are created only from
//! `rfa-app` listings on the worker thread. Demo mutations are never applied to
//! real nodes: `is_mutating_action` gates them with an explicit snackbar.
//! Real mode is read-only in this build; browsing, real volume stats and text
//! previews are active.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rfa_app::{RealEntry, StorageStats};

use crate::model::*;
use crate::ops;
use crate::store::{AppState, SnackbarState};

/// Stable UI node ID for a real path under `root`.
pub fn path_id(root: &Path, path: &Path) -> String {
    if path == root {
        return ROOT_INTERNAL_ID.to_string();
    }
    match path.strip_prefix(root) {
        Ok(relative) => format!("real:{}", relative.to_string_lossy().replace('\\', "/")),
        Err(_) => format!("real:{}", path.to_string_lossy()),
    }
}

/// The synthetic root node representing shared storage.
pub fn root_node() -> FsNode {
    FsNode {
        id: ROOT_INTERNAL_ID.to_string(),
        name: "Internal storage".to_string(),
        parent_id: None,
        kind: NodeKind::Dir,
        backend: BackendKind::Local,
        size: 0,
        modified_at: 0,
        hidden: false,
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

fn node_from_entry(root: &Path, parent_id: &str, entry: &RealEntry) -> (FsNode, String) {
    let id = path_id(root, &entry.path);
    let node = FsNode {
        id: id.clone(),
        name: entry.name.clone(),
        parent_id: Some(parent_id.to_string()),
        kind: if entry.is_dir {
            NodeKind::Dir
        } else {
            NodeKind::File
        },
        backend: BackendKind::Local,
        size: if entry.is_dir { 0 } else { entry.size },
        modified_at: entry.modified_ms,
        hidden: entry.hidden,
        mime: entry.mime.clone(),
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
    };
    (node, id)
}

impl AppState {
    /// Builds a real-storage state rooted at `root`. When `granted` is false the
    /// state waits behind the storage-permission gate and performs no I/O.
    pub fn real(root: PathBuf, granted: bool) -> Self {
        let mut state = Self::seeded();
        state.real_root = Some(root.clone());
        state.real_paths = HashMap::new();
        state.nodes.clear();
        state.permission_needed = !granted;
        state.storage_stats = None;
        state.pending_list_ids.clear();
        state.pending_preview_ids.clear();
        state.pending_stats = false;
        state.real_search = crate::search::RealSearchState::default();

        // No seeded demo content or fake jobs/peers/remotes in real mode.
        state.pinned_ids.clear();
        state.jobs.clear();
        state.undo_stack.clear();
        state.redo_stack.clear();
        state.peers.clear();
        state.incoming_transfers.clear();
        state.ferry_queued_ids.clear();
        state.remotes.clear();
        state.selected_peer_id = None;
        state.pairing_peer_id = None;
        state.trash_selected_ids.clear();
        state.search_query.clear();
        state.focused_node_id = None;
        state.preview = crate::store::PreviewState::default();

        let tab = TabState {
            id: "tab:primary".to_string(),
            label: "Internal storage".to_string(),
            location_id: ROOT_INTERNAL_ID.to_string(),
            archive_sub_path: String::new(),
        };
        state.active_tab_id = tab.id.clone();
        state.tabs = vec![tab];
        state.primary_pane = ops::make_pane(ROOT_INTERNAL_ID);
        state.primary_pane.history = vec![(ROOT_INTERNAL_ID.to_string(), String::new())];
        state.secondary_pane = ops::make_pane(ROOT_INTERNAL_ID);
        state.secondary_pane.history = vec![(ROOT_INTERNAL_ID.to_string(), String::new())];
        state.dual_pane = false;
        state.active_pane = 0;
        state.route = AppRoute::Home;

        state
            .real_paths
            .insert(ROOT_INTERNAL_ID.to_string(), root.clone());
        state.nodes.push(root_node());

        if granted {
            state.pending_list_ids.push(ROOT_INTERNAL_ID.to_string());
            state.pending_stats = true;
        }
        state
    }

    /// State waiting for the Android "All files access" permission.
    pub fn permission_needed(root: PathBuf) -> Self {
        Self::real(root, false)
    }

    pub fn is_real(&self) -> bool {
        self.real_root.is_some()
    }

    /// Permission was granted: leave the gate and request root listing + stats.
    pub fn grant_real_access(&mut self) {
        if !self.is_real() || !self.permission_needed {
            return;
        }
        self.permission_needed = false;
        self.pending_list_ids.push(ROOT_INTERNAL_ID.to_string());
        self.pending_stats = true;
        // If the Search screen was opened behind the gate with a query, start
        // its debounced real search now that access is granted.
        self.schedule_real_search_if_needed();
    }

    pub fn set_storage_stats(&mut self, stats: StorageStats) {
        self.storage_stats = Some(stats);
    }

    /// Actions that would modify real files or demo state. In real mode they
    /// are rejected with a notice instead of running the in-memory demo ops.
    pub fn is_mutating_action(name: &str) -> bool {
        matches!(
            name,
            "browser-new-folder"
                | "sel-copy"
                | "sel-move"
                | "sel-rename"
                | "sel-compress"
                | "sel-trash"
                | "sel-restore"
                | "sel-delete-forever"
                | "sel-extract"
                | "node-compress"
                | "node-trash"
                | "node-restore"
                | "node-delete-forever"
                | "node-extract"
                | "trash-empty"
                | "trash-restore-selected"
                | "trash-delete-selected"
                | "prompt-confirm"
                | "bulk-confirm"
                | "picker-confirm"
                | "conflict-confirm"
                | "compress-confirm"
                | "browser-extract"
                | "preview-extract"
                | "undo"
                | "redo"
                | "snackbar-action"
        )
    }

    pub fn real_path_of(&self, id: &str) -> Option<PathBuf> {
        self.real_paths.get(id).cloned()
    }

    /// Slash path for a node: real absolute path in real mode, demo slash path
    /// otherwise.
    pub fn display_path_of(&self, id: Option<&str>) -> String {
        if let Some(root) = &self.real_root {
            match id {
                Some(id) => self
                    .real_paths
                    .get(id)
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| root.display().to_string()),
                None => root.display().to_string(),
            }
        } else {
            ops::get_slash_path(&self.nodes, id)
        }
    }

    /// Applies a completed real directory listing to the node cache, replacing
    /// any stale children of `dir_id`.
    pub fn apply_real_listing(&mut self, dir_id: &str, entries: &[RealEntry], truncated: bool) {
        let Some(root) = self.real_root.clone() else {
            return;
        };
        let Some(dir_path) = self.real_paths.get(dir_id).cloned() else {
            return;
        };
        let mut new_nodes = Vec::with_capacity(entries.len());
        let mut new_paths = Vec::with_capacity(entries.len());
        for entry in entries {
            if entry.path == dir_path {
                continue;
            }
            let (node, id) = node_from_entry(&root, dir_id, entry);
            new_paths.push((id, entry.path.clone()));
            new_nodes.push(node);
        }
        self.nodes
            .retain(|n| n.parent_id.as_deref() != Some(dir_id));
        self.nodes.extend(new_nodes);
        for (id, path) in new_paths {
            self.real_paths.insert(id, path);
        }
        if truncated {
            self.snackbar = SnackbarState {
                visible: true,
                message: "Showing the first 5000 items in this folder.".into(),
                action_label: String::new(),
                undoable: false,
            };
        }
        self.prune_real_cache();
    }

    /// Applies a completed worker search on the Search screen: stores the
    /// result (including `truncated`/`cancelled` metadata), registers each
    /// entry as a real node/path so it can be opened or previewed, and prunes
    /// nodes left over from an earlier search. Returns `false` when the result
    /// does not belong to the current Search screen state and was ignored.
    pub fn apply_real_search(&mut self, result: rfa_app::RealSearch) -> bool {
        let Some(root) = self.real_root.clone() else {
            return false;
        };
        if self.route != AppRoute::Search || self.permission_needed {
            return false;
        }
        if self.search_query.trim().is_empty() || result.query != self.search_query.trim() {
            return false;
        }

        let mut new_paths = Vec::with_capacity(result.entries.len());
        let mut new_nodes = Vec::with_capacity(result.entries.len());
        let mut seen_ids: HashSet<String> = HashSet::with_capacity(result.entries.len());
        for entry in &result.entries {
            let id = path_id(&root, &entry.path);
            if id == ROOT_INTERNAL_ID || entry.path == root || !seen_ids.insert(id.clone()) {
                continue;
            }
            let parent_id = entry
                .path
                .parent()
                .map(|parent| path_id(&root, parent))
                .filter(|parent| parent != &id)
                .unwrap_or_else(|| ROOT_INTERNAL_ID.to_string());
            let (node, id) = node_from_entry(&root, &parent_id, entry);
            new_nodes.push(node);
            new_paths.push((id, entry.path.clone()));
        }

        // Store the result before pruning so `prune_real_cache` keeps the new
        // result nodes while the Search screen is visible.
        self.real_search.result = Some(result);
        for (id, path) in new_paths {
            self.real_paths.insert(id, path);
        }
        for node in new_nodes {
            if let Some(existing) = self.nodes.iter_mut().find(|n| n.id == node.id) {
                // Refresh metadata but keep cached preview content/state.
                existing.name = node.name;
                existing.parent_id = node.parent_id;
                existing.kind = node.kind;
                existing.size = node.size;
                existing.modified_at = node.modified_at;
                existing.hidden = node.hidden;
                existing.mime = node.mime;
            } else {
                self.nodes.push(node);
            }
        }
        self.prune_real_cache();
        true
    }

    /// Keeps only the root, active pane locations (+ ancestors) and their direct
    /// children in memory, bounding UI heap use when browsing large trees.
    pub fn prune_real_cache(&mut self) {
        if self.real_root.is_none() {
            return;
        }
        let mut keep_parents: HashSet<String> = HashSet::new();
        let mut keep_nodes: HashSet<String> = HashSet::new();
        keep_parents.insert(ROOT_INTERNAL_ID.to_string());
        keep_nodes.insert(ROOT_INTERNAL_ID.to_string());
        for pane in [&self.primary_pane, &self.secondary_pane] {
            let mut cursor = Some(pane.location_id.clone());
            let mut guard = 0;
            while let Some(id) = cursor {
                guard += 1;
                if guard > 128 {
                    break;
                }
                keep_nodes.insert(id.clone());
                keep_parents.insert(id.clone());
                if id == ROOT_INTERNAL_ID {
                    break;
                }
                cursor = self
                    .nodes
                    .iter()
                    .find(|n| n.id == id)
                    .and_then(|n| n.parent_id.clone());
            }
        }
        // Ancestors of the focused/preview node (usually already covered).
        for id in [
            self.focused_node_id.as_deref(),
            self.preview.node_id.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            keep_nodes.insert(id.to_string());
        }
        // Search results stay available while the Search screen is visible so
        // they can be opened/previewed; they are dropped once the search is
        // cleared or the user leaves Search (the result is cleared first).
        if self.route == AppRoute::Search
            && let Some(result) = &self.real_search.result
            && let Some(root) = &self.real_root
        {
            for entry in &result.entries {
                keep_nodes.insert(path_id(root, &entry.path));
            }
        }
        self.nodes.retain(|n| {
            n.id == ROOT_INTERNAL_ID
                || keep_nodes.contains(&n.id)
                || n.parent_id
                    .as_deref()
                    .is_some_and(|parent| keep_parents.contains(parent))
        });
        const MAX_CACHED_NODES: usize = 20_000;
        if self.nodes.len() > MAX_CACHED_NODES {
            let mut prioritized: Vec<FsNode> = Vec::with_capacity(MAX_CACHED_NODES);
            let mut rest: Vec<FsNode> = Vec::new();
            for node in self.nodes.drain(..) {
                if node.id == ROOT_INTERNAL_ID || keep_nodes.contains(&node.id) {
                    prioritized.push(node);
                } else {
                    rest.push(node);
                }
            }
            let remaining = MAX_CACHED_NODES.saturating_sub(prioritized.len());
            prioritized.extend(rest.into_iter().take(remaining));
            self.nodes = prioritized;
        }
        let alive: HashSet<String> = self.nodes.iter().map(|n| n.id.clone()).collect();
        self.real_paths.retain(|id, _| alive.contains(id));
        if let Some(root) = self.real_root.clone() {
            self.real_paths.insert(ROOT_INTERNAL_ID.to_string(), root);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, path: &str, is_dir: bool, size: u64) -> RealEntry {
        RealEntry {
            name: name.to_string(),
            path: PathBuf::from(path),
            is_dir,
            size,
            modified_ms: 1_700_000_000_000,
            mime: None,
            hidden: name.starts_with('.'),
        }
    }

    #[test]
    fn real_state_uses_absolute_ids_and_prunes_inactive_folders() {
        let root = PathBuf::from("/storage/emulated/0");
        let mut state = AppState::real(root.clone(), true);
        assert!(state.is_real());
        assert_eq!(state.nodes.len(), 1);
        assert!(state.jobs.is_empty());
        assert!(state.pinned_ids.is_empty());

        let entries = vec![
            entry("Download", "/storage/emulated/0/Download", true, 0),
            entry("notes.txt", "/storage/emulated/0/notes.txt", false, 12),
        ];
        state.apply_real_listing(ROOT_INTERNAL_ID, &entries, false);
        let download_id = path_id(&root, Path::new("/storage/emulated/0/Download"));
        assert!(state.nodes.iter().any(|n| n.id == download_id));
        assert_eq!(
            state.display_path_of(Some(&download_id)),
            "/storage/emulated/0/Download"
        );

        // Navigate into Download and load a child, then navigate elsewhere:
        // the old children are pruned when no pane references them.
        state.dispatch("navigate", "browser", &download_id, false);
        let entries = vec![entry(
            "file.pdf",
            "/storage/emulated/0/Download/file.pdf",
            false,
            99,
        )];
        state.apply_real_listing(&download_id, &entries, false);
        let file_id = path_id(&root, Path::new("/storage/emulated/0/Download/file.pdf"));
        assert!(state.nodes.iter().any(|n| n.id == file_id));

        state.dispatch("navigate", "browser", ROOT_INTERNAL_ID, false);
        state.prune_real_cache();
        // Root children stay (root is an active pane); Download's child is pruned.
        assert!(!state.nodes.iter().any(|n| n.id == file_id));
        assert!(!state.real_paths.contains_key(&file_id));
        assert!(state.nodes.iter().any(|n| n.id == download_id));
    }

    #[test]
    fn mutating_actions_are_blocked_in_real_mode() {
        let mut state = AppState::real(PathBuf::from("/storage/emulated/0"), true);
        state.pending_list_ids.clear();
        state.pending_stats = false;
        let before = state.nodes.clone();
        state.dispatch("browser-new-folder", "", "", false);
        assert_eq!(state.nodes, before);
        assert!(state.snackbar.visible);
        assert!(state.snackbar.message.contains("Read-only"));
        state.dispatch("prompt-confirm", "", "", false);
        assert_eq!(state.nodes, before);

        // Read-only navigation still works and queues a listing request.
        state.dispatch("navigate", "browser", ROOT_INTERNAL_ID, false);
        assert_eq!(state.route, AppRoute::Browser);
        assert!(
            state
                .pending_list_ids
                .contains(&ROOT_INTERNAL_ID.to_string())
        );
    }

    #[test]
    fn permission_gate_queues_nothing_until_granted() {
        let mut state = AppState::permission_needed(PathBuf::from("/storage/emulated/0"));
        assert!(state.permission_needed);
        assert!(state.pending_list_ids.is_empty());
        assert!(!state.pending_stats);
        state.grant_real_access();
        assert!(!state.permission_needed);
        assert!(
            state
                .pending_list_ids
                .contains(&ROOT_INTERNAL_ID.to_string())
        );
        assert!(state.pending_stats);
        // Idempotent second grant must not duplicate requests.
        state.grant_real_access();
        assert_eq!(state.pending_list_ids.len(), 1);
    }
}
