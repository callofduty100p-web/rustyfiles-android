/*!
 * Pure filesystem operations for RustyFiles Android UI (rfa-ui crate).
 * Ports from prototype/src/lib/fsOps.ts — all functions take &[FsNode] and return new Vec<FsNode> plus journal/outcome.
 * NO I/O, NO globals, NO threads, NO unsafe.
 * Edition 2024, #![forbid(unsafe_code)], std + regex (default-features=false) only.
 */

use crate::logic::{get_extension, natural_compare, sanitize_archive_path, split_name_and_ext};
use crate::model::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

// Module-level counter for unique ID generation (used with now_ms)
static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

fn next_id(now_ms: i64, prefix: &str) -> String {
    let counter = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{}:{}:{}", prefix, now_ms, counter)
}

// ============================================================================
// Listing & breadcrumbs
// ============================================================================

/// List children of a directory (ports listChildren).
pub fn list_children(
    nodes: &[FsNode],
    parent_id: &str,
    show_hidden: bool,
    sort_field: SortField,
    sort_dir: SortDir,
) -> Vec<FsNode> {
    let mut items: Vec<FsNode> = nodes
        .iter()
        .filter(|n| {
            n.parent_id.as_deref() == Some(parent_id)
                && n.backend != BackendKind::Trash
                && (show_hidden || (!n.hidden && !n.name.starts_with('.')))
        })
        .cloned()
        .collect();
    sort_nodes(&mut items, sort_field, sort_dir);
    items
}

/// Sort nodes in place (ports sortNodes).
fn sort_nodes(nodes: &mut [FsNode], field: SortField, dir: SortDir) {
    let mult = if dir == SortDir::Asc { 1 } else { -1 };
    nodes.sort_by(|a, b| {
        // Directories always sort before files
        let a_is_dir = if a.kind == NodeKind::Dir { 0 } else { 1 };
        let b_is_dir = if b.kind == NodeKind::Dir { 0 } else { 1 };
        if a_is_dir != b_is_dir {
            let dir_cmp = a_is_dir.cmp(&b_is_dir);
            return if mult == 1 {
                dir_cmp
            } else {
                dir_cmp.reverse()
            };
        }

        let cmp = match field {
            SortField::Name => natural_compare(&a.name, &b.name),
            SortField::Size => a.size.cmp(&b.size),
            SortField::ModifiedAt => a.modified_at.cmp(&b.modified_at),
            SortField::Type => {
                let ext_a = get_extension(&a.name);
                let ext_b = get_extension(&b.name);
                let kind_a = if ext_a.is_empty() {
                    format!("{:?}", a.kind)
                } else {
                    ext_a
                };
                let kind_b = if ext_b.is_empty() {
                    format!("{:?}", b.kind)
                } else {
                    ext_b
                };
                natural_compare(&kind_a, &kind_b).then_with(|| natural_compare(&a.name, &b.name))
            }
        };
        if mult == 1 { cmp } else { cmp.reverse() }
    });
}

/// Count direct children (ports countDirectChildren).
pub fn count_direct_children(nodes: &[FsNode], dir_id: &str, show_hidden: bool) -> usize {
    crate::logic::count_direct_children(nodes, dir_id, show_hidden)
}

/// Get breadcrumbs (ports getBreadcrumbs).
pub fn get_breadcrumbs(nodes: &[FsNode], node_id: &str) -> Vec<FsNode> {
    crate::logic::get_breadcrumbs(nodes, node_id)
}

/// Get display path (ports getDisplayPath).
pub fn get_display_path(nodes: &[FsNode], node_id: &str) -> String {
    crate::logic::get_display_path(nodes, node_id)
}

/// Get slash path (ports getSlashPath).
pub fn get_slash_path(nodes: &[FsNode], node_id: Option<&str>) -> String {
    crate::logic::get_slash_path(nodes, node_id)
}

// ============================================================================
// Archive virtual browsing
// ============================================================================

/// List archive subdirectory (ports listArchiveSubdir).
pub fn list_archive_subdir(archive: &FsNode, sub_path: &str) -> Vec<ArchiveListingEntry> {
    crate::logic::list_archive_subdir(archive, sub_path)
}

// ============================================================================
// Folder creation
// ============================================================================

/// Create a folder (ports createFolderNode).
pub fn create_folder(
    nodes: &[FsNode],
    parent_id: &str,
    name: &str,
    now_ms: i64,
) -> Result<(Vec<FsNode>, JournalEntry), String> {
    let err = is_valid_node_name(name);
    if let Some(e) = err {
        return Err(e);
    }
    let name = name.trim();

    // Check for case-insensitive collision
    if nodes.iter().any(|n| {
        n.parent_id.as_deref() == Some(parent_id)
            && n.backend != BackendKind::Trash
            && n.name.to_lowercase() == name.to_lowercase()
    }) {
        return Err(format!(
            "A file or folder named \"{}\" already exists.",
            name
        ));
    }

    let parent = nodes.iter().find(|n| n.id == parent_id);
    let created = FsNode {
        id: next_id(now_ms, "node"),
        name: name.to_string(),
        parent_id: Some(parent_id.to_string()),
        kind: NodeKind::Dir,
        backend: if parent.is_some_and(|p| p.backend == BackendKind::Remote) {
            BackendKind::Remote
        } else {
            BackendKind::Local
        },
        remote_id: parent.and_then(|p| p.remote_id.clone()),
        size: 0,
        modified_at: now_ms,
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
    };

    let journal = JournalEntry {
        id: next_id(now_ms, "j"),
        label: format!("Created folder \"{}\"", name),
        timestamp: now_ms,
        kind: JournalKind::Mkdir,
        undo_patch: JournalPatch::new_undo(vec![created.id.clone()], vec![], vec![]),
        redo_patch: JournalPatch::new_redo(vec![created.clone()], vec![], vec![]),
    };

    let mut new_nodes = nodes.to_vec();
    new_nodes.push(created);
    Ok((new_nodes, journal))
}

/// Validate node name (ports isValidNodeName).
fn is_valid_node_name(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Some("Name cannot be empty.".to_string());
    }
    if trimmed == "." || trimmed == ".." {
        return Some("Name cannot be \".\" or \"..\".".to_string());
    }
    if trimmed.contains('/') || trimmed.contains('\\') {
        return Some("Name cannot contain slashes.".to_string());
    }
    if trimmed.len() > 200 {
        return Some("Name is too long (max 200 characters).".to_string());
    }
    None
}

// ============================================================================
// Rename
// ============================================================================

/// Rename a single node (ports renameSingleNode).
pub fn rename_node(
    nodes: &[FsNode],
    id: &str,
    new_name: &str,
    now_ms: i64,
) -> Result<(Vec<FsNode>, JournalEntry), String> {
    let err = is_valid_node_name(new_name);
    if let Some(e) = err {
        return Err(e);
    }
    let new_name = new_name.trim();

    let target_idx = nodes
        .iter()
        .position(|n| n.id == id)
        .ok_or("Item no longer exists.")?;
    let target = &nodes[target_idx];
    if new_name == target.name {
        return Ok((
            nodes.to_vec(),
            JournalEntry {
                id: String::new(),
                label: String::new(),
                timestamp: now_ms,
                kind: JournalKind::Rename,
                undo_patch: JournalPatch::new_undo(vec![], vec![], vec![]),
                redo_patch: JournalPatch::new_redo(vec![], vec![], vec![]),
            },
        ));
    }

    // Check collision
    if nodes.iter().any(|n| {
        n.id != id
            && n.parent_id == target.parent_id
            && n.backend != BackendKind::Trash
            && n.name.to_lowercase() == new_name.to_lowercase()
    }) {
        return Err(format!("\"{}\" already exists in this folder.", new_name));
    }

    let mut updated = target.clone();
    updated.name = new_name.to_string();
    updated.modified_at = now_ms;

    let journal = JournalEntry {
        id: next_id(now_ms, "j"),
        label: format!("Renamed \"{}\" to \"{}\"", target.name, new_name),
        timestamp: now_ms,
        kind: JournalKind::Rename,
        undo_patch: JournalPatch::new_undo(vec![], vec![], vec![target.clone()]),
        redo_patch: JournalPatch::new_redo(vec![], vec![], vec![updated.clone()]),
    };

    let mut new_nodes = nodes.to_vec();
    new_nodes[target_idx] = updated;
    Ok((new_nodes, journal))
}

// ============================================================================
// Bulk rename
// ============================================================================

/// Bulk rename nodes (new function using bulk_rename_preview logic).
pub fn bulk_rename_nodes(
    nodes: &[FsNode],
    renames: &[(String, String)],
    now_ms: i64,
) -> Result<(Vec<FsNode>, JournalEntry), String> {
    let mut updated_before = Vec::new();
    let mut updated_after = Vec::new();
    let mut new_nodes = nodes.to_vec();

    for (id, new_name) in renames {
        if let Some(idx) = new_nodes.iter().position(|n| n.id.as_str() == id.as_str()) {
            let target = &new_nodes[idx];
            if new_name.as_str() == target.name.as_str() {
                continue;
            }
            let before = target.clone();
            let mut after = target.clone();
            after.name = new_name.clone();
            after.modified_at = now_ms;
            updated_before.push(before);
            updated_after.push(after.clone());
            new_nodes[idx] = after;
        }
    }

    if updated_before.is_empty() {
        return Err("No items renamed.".to_string());
    }

    let journal = JournalEntry {
        id: next_id(now_ms, "j"),
        label: format!(
            "Bulk renamed {} item{}",
            updated_before.len(),
            if updated_before.len() == 1 { "" } else { "s" }
        ),
        timestamp: now_ms,
        kind: JournalKind::BulkRename,
        undo_patch: JournalPatch::new_undo(vec![], vec![], updated_before),
        redo_patch: JournalPatch::new_redo(vec![], vec![], updated_after),
    };

    Ok((new_nodes, journal))
}

// ============================================================================
// Trash / Restore / Delete
// ============================================================================

/// Trash nodes (ports trashNodes).
pub fn trash_nodes(
    nodes: &[FsNode],
    ids: &[String],
    now_ms: i64,
) -> Result<(Vec<FsNode>, JournalEntry), String> {
    let id_set: HashSet<&String> = ids.iter().collect();
    let mut before = Vec::new();
    let mut after = Vec::new();
    let mut new_nodes = Vec::with_capacity(nodes.len());

    for n in nodes {
        if !id_set.contains(&n.id) || n.backend == BackendKind::Trash || n.id.starts_with("root:") {
            new_nodes.push(n.clone());
            continue;
        }
        before.push(n.clone());
        let mut trashed = n.clone();
        trashed.backend = BackendKind::Trash;
        trashed.trashed_from_parent_id = n.parent_id.clone();
        trashed.trashed_from_path = Some(
            n.parent_id
                .as_ref()
                .map(|pid| get_display_path(nodes, pid))
                .unwrap_or_else(|| "Internal storage".to_string()),
        );
        trashed.trashed_at = Some(now_ms);
        after.push(trashed.clone());
        new_nodes.push(trashed);
    }

    if after.is_empty() {
        return Err("No items moved to Trash.".to_string());
    }

    let label = if after.len() == 1 {
        format!("Moved \"{}\" to Trash", after[0].name)
    } else {
        format!("Moved {} items to Trash", after.len())
    };

    let journal = JournalEntry {
        id: next_id(now_ms, "j"),
        label,
        timestamp: now_ms,
        kind: JournalKind::Trash,
        undo_patch: JournalPatch::new_undo(vec![], vec![], before),
        redo_patch: JournalPatch::new_redo(vec![], vec![], after),
    };

    Ok((new_nodes, journal))
}

/// Restore trashed nodes (ports restoreTrashedNodes).
pub fn restore_trashed_nodes(
    nodes: &[FsNode],
    ids: &[String],
    now_ms: i64,
) -> (Vec<FsNode>, Option<JournalEntry>, usize) {
    let id_set: HashSet<&String> = ids.iter().collect();
    let existing_ids: HashSet<&String> = nodes.iter().map(|n| &n.id).collect();
    let mut sibling_names: HashMap<String, HashSet<String>> = HashMap::new();

    for n in nodes {
        if n.backend != BackendKind::Trash
            && let Some(pid) = &n.parent_id
        {
            sibling_names
                .entry(pid.clone())
                .or_default()
                .insert(n.name.clone());
        }
    }

    let mut before = Vec::new();
    let mut after = Vec::new();
    let mut new_nodes = Vec::with_capacity(nodes.len());

    for n in nodes {
        if !id_set.contains(&n.id) || n.backend != BackendKind::Trash {
            new_nodes.push(n.clone());
            continue;
        }
        before.push(n.clone());
        let target_parent_id = n
            .trashed_from_parent_id
            .clone()
            .filter(|pid| existing_ids.contains(pid))
            .unwrap_or_else(|| ROOT_INTERNAL_ID.to_string());

        let sibling_set = sibling_names.entry(target_parent_id.clone()).or_default();
        let restored_name = make_keep_both_name(sibling_set, &n.name);
        sibling_set.insert(restored_name.clone());

        let mut restored = n.clone();
        restored.name = restored_name;
        restored.backend = BackendKind::Local;
        restored.parent_id = Some(target_parent_id);
        restored.trashed_from_parent_id = None;
        restored.trashed_from_path = None;
        restored.trashed_at = None;
        after.push(restored.clone());
        new_nodes.push(restored);
    }

    if after.is_empty() {
        return (new_nodes, None, 0);
    }

    let restored_count = after.len();
    let journal = JournalEntry {
        id: next_id(now_ms, "j"),
        label: if after.len() == 1 {
            format!("Restored \"{}\"", after[0].name)
        } else {
            format!("Restored {} items", after.len())
        },
        timestamp: now_ms,
        kind: JournalKind::Restore,
        undo_patch: JournalPatch::new_undo(vec![], vec![], before),
        redo_patch: JournalPatch::new_redo(vec![], vec![], after),
    };

    (new_nodes, Some(journal), restored_count)
}

/// Delete permanently (ports deletePermanently).
pub fn delete_permanently(nodes: &[FsNode], ids: &[String]) -> Vec<FsNode> {
    let to_remove = collect_descendant_ids(nodes, ids);
    nodes
        .iter()
        .filter(|n| !to_remove.contains(&n.id))
        .cloned()
        .collect()
}

// ============================================================================
// Conflict detection & transfer
// ============================================================================

/// Find conflict (ports detectConflicts - returns first or None).
pub fn find_conflict(
    nodes: &[FsNode],
    source_ids: &[String],
    target_parent_id: &str,
    mode: TransferMode,
) -> Option<PendingConflict> {
    let conflicts = detect_conflicts(nodes, source_ids, target_parent_id, mode);
    conflicts.into_iter().next()
}

/// Detect all conflicts (helper from fsOps.ts).
fn detect_conflicts(
    nodes: &[FsNode],
    source_ids: &[String],
    target_parent_id: &str,
    mode: TransferMode,
) -> Vec<PendingConflict> {
    let target_siblings: Vec<&FsNode> = nodes
        .iter()
        .filter(|n| {
            n.parent_id.as_deref() == Some(target_parent_id) && n.backend != BackendKind::Trash
        })
        .collect();
    let by_lower: HashMap<String, &FsNode> = target_siblings
        .iter()
        .map(|n| (n.name.to_lowercase(), *n))
        .collect();

    let mut conflicts = Vec::new();
    for sid in source_ids {
        if let Some(src) = nodes.iter().find(|n| n.id == *sid) {
            if mode == TransferMode::Move && src.parent_id.as_deref() == Some(target_parent_id) {
                continue;
            }
            if let Some(existing) = by_lower.get(&src.name.to_lowercase())
                && existing.id != src.id
            {
                conflicts.push(PendingConflict {
                    source_node_id: src.id.clone(),
                    source_name: src.name.clone(),
                    source_size: src.size,
                    source_modified_at: src.modified_at,
                    existing_node_id: existing.id.clone(),
                    existing_name: existing.name.clone(),
                    existing_size: existing.size,
                    existing_modified_at: existing.modified_at,
                    target_parent_id: target_parent_id.to_string(),
                    mode,
                    remaining_count: 0,
                });
            }
        }
    }
    // Add remaining counts
    let total_conflicts = conflicts.len();
    for (idx, c) in conflicts.iter_mut().enumerate() {
        c.remaining_count = total_conflicts.saturating_sub(idx + 1);
    }
    conflicts
}

/// Apply transfer with conflict policy (ports applyTransferWithPolicy).
pub fn apply_transfer_with_policy(
    nodes: &[FsNode],
    source_ids: &[String],
    target_parent_id: &str,
    mode: TransferMode,
    policy: ConflictPolicy,
    now_ms: i64,
) -> Result<(Vec<FsNode>, JournalEntry), String> {
    let target_parent = nodes
        .iter()
        .find(|n| n.id == target_parent_id)
        .ok_or("Target folder not found.")?;

    let mut working = nodes.to_vec();
    let mut added_nodes = Vec::new();
    let mut removed_nodes = Vec::new();
    let mut updated_before = Vec::new();
    let mut updated_after = Vec::new();
    let mut applied_count = 0;

    // Helper to clone subtree
    fn clone_subtree(
        src: &FsNode,
        new_parent_id: &str,
        override_name: Option<String>,
        target_parent: &FsNode,
        now_ms: i64,
        all_nodes: &[FsNode],
    ) -> Vec<FsNode> {
        let new_id = next_id(now_ms, "node");
        let mut copy = src.clone();
        copy.id = new_id;
        copy.name = override_name.unwrap_or_else(|| src.name.clone());
        copy.parent_id = Some(new_parent_id.to_string());
        copy.backend = if target_parent.backend == BackendKind::Remote {
            BackendKind::Remote
        } else {
            BackendKind::Local
        };
        copy.remote_id = target_parent.remote_id.clone();
        copy.modified_at = now_ms;
        let mut out = vec![copy.clone()];
        let children: Vec<&FsNode> = all_nodes
            .iter()
            .filter(|n| n.parent_id.as_deref() == Some(&src.id) && n.backend != BackendKind::Trash)
            .collect();
        for child in children {
            out.extend(clone_subtree(
                child,
                &copy.id,
                None,
                target_parent,
                now_ms,
                all_nodes,
            ));
        }
        out
    }

    for sid in source_ids {
        let src_idx = working.iter().position(|n| n.id == *sid);
        let Some(src_idx) = src_idx else {
            continue;
        };
        let src = working[src_idx].clone();

        // Prevent moving into self or descendant
        let forbidden = collect_descendant_ids(&working, std::slice::from_ref(&src.id));
        if forbidden.contains(target_parent_id) {
            continue;
        }
        if mode == TransferMode::Move && src.parent_id.as_deref() == Some(target_parent_id) {
            continue;
        }

        let siblings: Vec<&FsNode> = working
            .iter()
            .filter(|n| {
                n.parent_id.as_deref() == Some(target_parent_id) && n.backend != BackendKind::Trash
            })
            .collect();
        let existing = siblings
            .iter()
            .find(|n| n.id != src.id && n.name.to_lowercase() == src.name.to_lowercase());
        let policy_to_use = existing.map(|_| policy).unwrap_or(ConflictPolicy::KeepBoth);

        if let Some(_existing) = existing
            && policy_to_use == ConflictPolicy::Skip
        {
            continue;
        }

        let mut final_name = src.name.clone();
        if let Some(existing) = existing {
            if policy_to_use == ConflictPolicy::KeepBoth {
                let sibling_names: HashSet<String> =
                    siblings.iter().map(|s| s.name.clone()).collect();
                final_name = make_keep_both_name(&sibling_names, &src.name);
            } else if policy_to_use == ConflictPolicy::Replace {
                let to_remove =
                    collect_descendant_ids(&working, std::slice::from_ref(&existing.id));
                for rem in &working {
                    if to_remove.contains(&rem.id) {
                        removed_nodes.push(rem.clone());
                    }
                }
                working.retain(|n| !to_remove.contains(&n.id));
            }
        }

        if mode == TransferMode::Copy {
            let clones = clone_subtree(
                &src,
                target_parent_id,
                Some(final_name),
                target_parent,
                now_ms,
                &working,
            );
            applied_count += 1;
            working.extend(clones.clone());
            added_nodes.extend(clones);
        } else {
            updated_before.push(src.clone());
            let mut moved = src.clone();
            moved.name = final_name;
            moved.parent_id = Some(target_parent_id.to_string());
            moved.backend = if target_parent.backend == BackendKind::Remote {
                BackendKind::Remote
            } else {
                BackendKind::Local
            };
            moved.remote_id = target_parent.remote_id.clone();
            moved.modified_at = now_ms;
            updated_after.push(moved.clone());
            working = working
                .into_iter()
                .map(|n| if n.id == src.id { moved.clone() } else { n })
                .collect();
            applied_count += 1;
        }
    }

    if applied_count == 0 {
        return Err("No items transferred.".to_string());
    }

    let verb = if mode == TransferMode::Copy {
        "Copied"
    } else {
        "Moved"
    };
    let removed_ids: Vec<String> = removed_nodes.iter().map(|n| n.id.clone()).collect();
    let journal = JournalEntry {
        id: next_id(now_ms, "j"),
        label: format!(
            "{} {} item{} to {}",
            verb,
            applied_count,
            if applied_count == 1 { "" } else { "s" },
            target_parent.name
        ),
        timestamp: now_ms,
        kind: if mode == TransferMode::Copy {
            JournalKind::Copy
        } else {
            JournalKind::Move
        },
        undo_patch: JournalPatch::new_undo(
            added_nodes.iter().map(|n| n.id.clone()).collect(),
            removed_nodes,
            updated_before,
        ),
        redo_patch: JournalPatch::new_redo(added_nodes, removed_ids, updated_after),
    };

    Ok((working, journal))
}

// ============================================================================
// Compress / Extract
// ============================================================================

/// Compress nodes into archive (ports createArchiveFromSelection).
pub fn compress_nodes(
    nodes: &[FsNode],
    source_ids: &[String],
    archive_name: &str,
    format: ArchiveFormat,
    parent_id: &str,
    now_ms: i64,
) -> Result<(Vec<FsNode>, JournalEntry), String> {
    let normalized_name = if archive_name
        .trim()
        .ends_with(&format!("{}.", format.as_str()))
    {
        archive_name.trim().to_string()
    } else {
        format!("{}.{}", archive_name.trim(), format.as_str())
    };
    if let Some(err) = is_valid_node_name(&normalized_name) {
        return Err(err);
    }

    let selected: Vec<&FsNode> = nodes
        .iter()
        .filter(|n| source_ids.contains(&n.id))
        .collect();
    if selected.is_empty() {
        return Err("Select at least one item to compress.".to_string());
    }

    let mut entries = Vec::new();
    let mut total_size = 0u64;

    fn push_node(
        node: &FsNode,
        prefix: &str,
        entries: &mut Vec<ArchiveEntry>,
        total_size: &mut u64,
        format: ArchiveFormat,
        all_nodes: &[FsNode],
    ) {
        let path = if prefix.is_empty() {
            node.name.clone()
        } else {
            format!("{}/{}", prefix, node.name)
        };
        let safe = match sanitize_archive_path(&path) {
            Some(s) => s,
            None => return,
        };
        if node.kind == NodeKind::Dir {
            entries.push(ArchiveEntry {
                path: format!("{}/", safe),
                is_dir: true,
                size: 0,
                compressed_size: 0,
                modified_at: node.modified_at,
                content: None,
                image_url: None,
            });
            let children: Vec<&FsNode> = all_nodes
                .iter()
                .filter(|c| {
                    c.parent_id.as_deref() == Some(&node.id) && c.backend != BackendKind::Trash
                })
                .collect();
            for child in children {
                push_node(child, &safe, entries, total_size, format, all_nodes);
            }
        } else {
            let ratio = match format {
                ArchiveFormat::SevenZ => 0.52,
                ArchiveFormat::TarGz => 0.60,
                ArchiveFormat::Zip => 0.68,
            };
            let compressed = (node.size as f64 * ratio).round() as u64;
            let compressed = compressed.max(128);
            entries.push(ArchiveEntry {
                path: safe,
                is_dir: false,
                size: node.size,
                compressed_size: compressed,
                modified_at: node.modified_at,
                content: node.content.clone(),
                image_url: node.image_url.clone(),
            });
            *total_size += compressed;
        }
    }

    for item in selected {
        push_node(item, "", &mut entries, &mut total_size, format, nodes);
    }

    let siblings: HashSet<String> = nodes
        .iter()
        .filter(|n| n.parent_id.as_deref() == Some(parent_id) && n.backend != BackendKind::Trash)
        .map(|n| n.name.clone())
        .collect();
    let final_name = make_keep_both_name(&siblings, &normalized_name);

    let archive = FsNode {
        id: next_id(now_ms, "node"),
        name: final_name.clone(),
        parent_id: Some(parent_id.to_string()),
        kind: NodeKind::Archive,
        backend: BackendKind::Local,
        size: total_size,
        modified_at: now_ms,
        hidden: false,
        mime: Some(
            match format {
                ArchiveFormat::Zip => "application/zip",
                ArchiveFormat::SevenZ => "application/x-7z-compressed",
                ArchiveFormat::TarGz => "application/gzip",
            }
            .to_string(),
        ),
        content: None,
        image_url: None,
        dimensions: None,
        duration_sec: None,
        archive_format: Some(format),
        archive_entries: Some(entries),
        trashed_from_parent_id: None,
        trashed_from_path: None,
        trashed_at: None,
        remote_id: None,
    };

    let journal = JournalEntry {
        id: next_id(now_ms, "j"),
        label: format!("Created archive \"{}\"", final_name),
        timestamp: now_ms,
        kind: JournalKind::Compress,
        undo_patch: JournalPatch::new_undo(vec![archive.id.clone()], vec![], vec![]),
        redo_patch: JournalPatch::new_redo(vec![archive.clone()], vec![], vec![]),
    };

    let mut new_nodes = nodes.to_vec();
    new_nodes.push(archive);
    Ok((new_nodes, journal))
}

/// Extract archive to folder (ports extractArchiveToFolder).
pub fn extract_archive(
    nodes: &[FsNode],
    archive_id: &str,
    target_parent_id: &str,
    now_ms: i64,
) -> Result<(Vec<FsNode>, JournalEntry), String> {
    let archive = nodes
        .iter()
        .find(|n| n.id == archive_id)
        .ok_or("Archive not found.")?;
    if archive.kind != NodeKind::Archive {
        return Err("Not an archive.".to_string());
    }
    let entries = archive
        .archive_entries
        .as_ref()
        .ok_or("Archive has no entries.")?;

    let base_name = archive
        .name
        .trim_end_matches(".zip")
        .trim_end_matches(".tar.gz")
        .trim_end_matches(".tgz")
        .trim_end_matches(".7z")
        .trim_end_matches(".tar");
    let base_name = if base_name.is_empty() {
        "extracted"
    } else {
        base_name
    };

    let siblings: HashSet<String> = nodes
        .iter()
        .filter(|n| {
            n.parent_id.as_deref() == Some(target_parent_id) && n.backend != BackendKind::Trash
        })
        .map(|n| n.name.clone())
        .collect();
    let folder_name = make_keep_both_name(&siblings, base_name);

    let folder_id = next_id(now_ms, "node");
    let folder = FsNode {
        id: folder_id.clone(),
        name: folder_name.clone(),
        parent_id: Some(target_parent_id.to_string()),
        kind: NodeKind::Dir,
        backend: BackendKind::Local,
        size: 0,
        modified_at: now_ms,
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
    };

    let mut created = vec![folder.clone()];
    let mut dir_id_by_path: HashMap<String, String> = HashMap::new();
    dir_id_by_path.insert(String::new(), folder_id);
    let mut extracted_count = 0;

    fn ensure_dir(
        dir_path: &str,
        dir_id_by_path: &mut HashMap<String, String>,
        created: &mut Vec<FsNode>,
        now_ms: i64,
    ) -> String {
        if let Some(id) = dir_id_by_path.get(dir_path) {
            return id.clone();
        }
        let parts: Vec<&str> = dir_path.split('/').filter(|s| !s.is_empty()).collect();
        let name = parts.last().unwrap_or(&"").to_string();
        let parent_path = parts[..parts.len().saturating_sub(1)].join("/");
        let parent_id = ensure_dir(&parent_path, dir_id_by_path, created, now_ms);
        let id = next_id(now_ms, "node");
        created.push(FsNode {
            id: id.clone(),
            name,
            parent_id: Some(parent_id),
            kind: NodeKind::Dir,
            backend: BackendKind::Local,
            size: 0,
            modified_at: now_ms,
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
        });
        dir_id_by_path.insert(dir_path.to_string(), id.clone());
        id
    }

    for entry in entries {
        let safe = match sanitize_archive_path(&entry.path) {
            Some(s) => s,
            None => continue,
        };
        if entry.is_dir {
            ensure_dir(&safe, &mut dir_id_by_path, &mut created, now_ms);
        } else {
            let parts: Vec<&str> = safe.split('/').collect();
            let file_name = parts.last().unwrap_or(&"").to_string();
            let parent_path = parts[..parts.len().saturating_sub(1)].join("/");
            let parent_id = ensure_dir(&parent_path, &mut dir_id_by_path, &mut created, now_ms);
            let kind = if crate::logic::get_extension(&file_name).is_empty() {
                NodeKind::File
            } else if crate::logic::is_archive_name(&file_name) {
                NodeKind::Archive
            } else {
                NodeKind::File
            };
            created.push(FsNode {
                id: next_id(now_ms, "node"),
                name: file_name,
                parent_id: Some(parent_id),
                kind,
                backend: BackendKind::Local,
                size: entry.size,
                modified_at: entry.modified_at,
                hidden: false,
                mime: None,
                content: entry.content.clone(),
                image_url: entry.image_url.clone(),
                dimensions: None,
                duration_sec: None,
                archive_format: None,
                archive_entries: None,
                trashed_from_parent_id: None,
                trashed_from_path: None,
                trashed_at: None,
                remote_id: None,
            });
            extracted_count += 1;
        }
    }

    let journal = JournalEntry {
        id: next_id(now_ms, "j"),
        label: format!(
            "Extracted {} item{} from \"{}\"",
            extracted_count,
            if extracted_count == 1 { "" } else { "s" },
            archive.name
        ),
        timestamp: now_ms,
        kind: JournalKind::Extract,
        undo_patch: JournalPatch::new_undo(
            created.iter().map(|n| n.id.clone()).collect(),
            vec![],
            vec![],
        ),
        redo_patch: JournalPatch::new_redo(
            created.clone(),
            created.iter().map(|n| n.id.clone()).collect(),
            vec![],
        ),
    };

    let mut new_nodes = nodes.to_vec();
    new_nodes.extend(created);
    Ok((new_nodes, journal))
}

// ============================================================================
// Undo / Redo
// ============================================================================

/// Apply undo (ports applyUndo).
pub fn apply_undo(nodes: &[FsNode], entry: &JournalEntry) -> Vec<FsNode> {
    let added_set: HashSet<&String> = entry.undo_patch.added_ids.iter().collect();
    let before_map: HashMap<&String, &FsNode> = entry
        .undo_patch
        .updated_before
        .iter()
        .map(|n| (&n.id, n))
        .collect();
    let mut next: Vec<FsNode> = nodes
        .iter()
        .filter(|n| !added_set.contains(&n.id))
        .map(|n| before_map.get(&n.id).cloned().unwrap_or(n).clone())
        .collect();
    let existing_ids: HashSet<String> = next.iter().map(|n| n.id.clone()).collect();
    for restored in &entry.undo_patch.removed_nodes {
        if !existing_ids.contains(&restored.id) {
            next.push(restored.clone());
        }
    }
    next
}

/// Apply redo (ports applyRedo).
pub fn apply_redo(nodes: &[FsNode], entry: &JournalEntry) -> Vec<FsNode> {
    let removed_set: HashSet<&String> = entry.redo_patch.removed_ids.iter().collect();
    let after_map: HashMap<&String, &FsNode> = entry
        .redo_patch
        .updated_after
        .iter()
        .map(|n| (&n.id, n))
        .collect();
    let mut next: Vec<FsNode> = nodes
        .iter()
        .filter(|n| !removed_set.contains(&n.id))
        .map(|n| after_map.get(&n.id).cloned().unwrap_or(n).clone())
        .collect();
    let existing_ids: HashSet<String> = next.iter().map(|n| n.id.clone()).collect();
    for added in &entry.redo_patch.added_nodes {
        if !existing_ids.contains(&added.id) {
            next.push(added.clone());
        }
    }
    next
}

// ============================================================================
// Helpers
// ============================================================================

/// Make collision-free name (ports makeKeepBothName).
fn make_keep_both_name(existing: &HashSet<String>, desired: &str) -> String {
    if !existing.contains(desired) {
        return desired.to_string();
    }
    let (stem, ext) = split_name_and_ext(desired);
    let mut i = 2;
    while existing.contains(&format!("{} ({}){}", stem, i, ext)) {
        i += 1;
    }
    format!("{} ({}){}", stem, i, ext)
}

/// Collect descendant IDs (ports collectDescendantIds).
pub fn collect_descendant_ids(nodes: &[FsNode], ids: &[String]) -> HashSet<String> {
    let mut result: HashSet<String> = ids.iter().cloned().collect();
    let mut changed = true;
    while changed {
        changed = false;
        for n in nodes {
            if let Some(pid) = &n.parent_id
                && result.contains(pid)
                && !result.contains(&n.id)
            {
                result.insert(n.id.clone());
                changed = true;
            }
        }
    }
    result
}

/// Make pane state (ports makePane).
pub fn make_pane(location_id: &str) -> PaneState {
    PaneState::new(location_id.to_string())
}

/// Toggle pinned (ports toggleFavoriteId).
pub fn toggle_pinned(pinned: &mut Vec<String>, id: &str) {
    crate::logic::toggle_pinned(pinned, id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seed::initial_nodes;

    #[test]
    fn test_list_children() {
        let nodes = initial_nodes();
        let children = list_children(
            &nodes,
            ROOT_INTERNAL_ID,
            false,
            SortField::Name,
            SortDir::Asc,
        );
        assert_eq!(children.len(), 5); // Download, Pictures, Documents, Music, RustyFiles (.cache hidden)
        assert_eq!(children[0].name, "Documents"); // folders first, alphabetical
    }

    #[test]
    fn test_sort_nodes_folders_first() {
        let nodes = initial_nodes();
        let children = list_children(&nodes, "dir:download", false, SortField::Name, SortDir::Asc);
        // invoices (dir) should come before archives
        assert!(
            children
                .iter()
                .position(|n| n.id == "dir:invoices")
                .unwrap()
                < children
                    .iter()
                    .position(|n| n.id == "arc:delivery")
                    .unwrap()
        );
    }

    #[test]
    fn test_get_breadcrumbs() {
        let nodes = initial_nodes();
        let crumbs = get_breadcrumbs(&nodes, "dir:invoices_march");
        assert_eq!(crumbs.len(), 4);
        assert_eq!(crumbs[0].id, ROOT_INTERNAL_ID);
        assert_eq!(crumbs[3].id, "dir:invoices_march");
    }

    #[test]
    fn test_get_display_path() {
        let nodes = initial_nodes();
        let path = get_display_path(&nodes, "dir:invoices_march");
        assert_eq!(path, "Internal storage / Download / invoices / march");
    }

    #[test]
    fn test_get_slash_path() {
        let nodes = initial_nodes();
        assert_eq!(get_slash_path(&nodes, Some("root:internal")), "/");
        assert_eq!(get_slash_path(&nodes, Some("dir:documents")), "/Documents");
    }

    #[test]
    fn test_count_direct_children() {
        let nodes = initial_nodes();
        assert_eq!(count_direct_children(&nodes, "dir:download", false), 3);
    }

    #[test]
    fn test_create_folder() {
        let nodes = initial_nodes();
        let (new_nodes, journal) =
            create_folder(&nodes, "dir:download", "NewFolder", 1000).unwrap();
        assert_eq!(new_nodes.len(), nodes.len() + 1);
        assert_eq!(journal.kind, JournalKind::Mkdir);
        // Undo
        let undone = apply_undo(&new_nodes, &journal);
        assert_eq!(undone.len(), nodes.len());
        // Redo
        let redone = apply_redo(&undone, &journal);
        assert_eq!(redone.len(), new_nodes.len());
    }

    #[test]
    fn test_rename_node() {
        let nodes = initial_nodes();
        let (new_nodes, journal) = rename_node(&nodes, "f:inv1", "renamed.pdf", 2000).unwrap();
        let renamed = new_nodes.iter().find(|n| n.id == "f:inv1").unwrap();
        assert_eq!(renamed.name, "renamed.pdf");
        assert_eq!(journal.kind, JournalKind::Rename);
    }

    #[test]
    fn test_trash_nodes() {
        let nodes = initial_nodes();
        let (new_nodes, journal) = trash_nodes(&nodes, &["f:inv1".to_string()], 3000).unwrap();
        let trashed = new_nodes.iter().find(|n| n.id == "f:inv1").unwrap();
        assert_eq!(trashed.backend, BackendKind::Trash);
        assert!(trashed.trashed_at.is_some());
        assert_eq!(journal.kind, JournalKind::Trash);
    }

    #[test]
    fn test_restore_trashed_nodes() {
        let nodes = initial_nodes();
        let (trashed_nodes, _) = trash_nodes(&nodes, &["f:inv1".to_string()], 3000).unwrap();
        let (restored_nodes, journal, count) =
            restore_trashed_nodes(&trashed_nodes, &["f:inv1".to_string()], 4000);
        assert_eq!(count, 1);
        let restored = restored_nodes.iter().find(|n| n.id == "f:inv1").unwrap();
        assert_eq!(restored.backend, BackendKind::Local);
        assert!(journal.is_some());
    }

    #[test]
    fn test_delete_permanently() {
        let nodes = initial_nodes();
        let (trashed_nodes, _) = trash_nodes(&nodes, &["f:inv1".to_string()], 3000).unwrap();
        let deleted = delete_permanently(&trashed_nodes, &["f:inv1".to_string()]);
        assert!(!deleted.iter().any(|n| n.id == "f:inv1"));
    }

    #[test]
    fn test_find_conflict() {
        let mut nodes = initial_nodes();
        // Plant a same-named file in the destination (different id) to create a real conflict.
        let mut dup = nodes.iter().find(|n| n.id == "f:inv1").unwrap().clone();
        dup.id = "dup:inv1".to_string();
        dup.parent_id = Some("dir:invoices_march".to_string());
        nodes.push(dup);

        let conflict = find_conflict(
            &nodes,
            &["f:inv1".to_string()],
            "dir:invoices_march",
            TransferMode::Copy,
        );
        assert!(conflict.is_some());
        let c = conflict.unwrap();
        assert_eq!(c.existing_name, "invoice_2026-01.pdf");
        assert_eq!(c.source_node_id, "f:inv1");
        assert_eq!(c.existing_node_id, "dup:inv1");
    }

    #[test]
    fn test_apply_transfer_with_policy_copy_keep_both() {
        let mut nodes = initial_nodes();
        // Plant a same-named file in the destination (different id) so KeepBoth must rename.
        let mut dup = nodes.iter().find(|n| n.id == "f:inv1").unwrap().clone();
        dup.id = "dup:inv1".to_string();
        dup.parent_id = Some("dir:invoices_march".to_string());
        nodes.push(dup);

        let (new_nodes, journal) = apply_transfer_with_policy(
            &nodes,
            &["f:inv1".to_string()],
            "dir:invoices_march",
            TransferMode::Copy,
            ConflictPolicy::KeepBoth,
            5000,
        )
        .unwrap();
        assert_eq!(journal.kind, JournalKind::Copy);
        // KeepBoth must create a collision-free name next to the existing file.
        assert!(new_nodes.iter().any(|n| {
            n.parent_id.as_deref() == Some("dir:invoices_march")
                && n.name == "invoice_2026-01 (2).pdf"
        }));
        // The pre-existing duplicate must still be present.
        assert!(new_nodes.iter().any(|n| n.id == "dup:inv1"));
    }

    #[test]
    fn test_apply_transfer_with_policy_copy_skip() {
        let mut nodes = initial_nodes();
        // Plant a same-named file in the destination (different id) so Skip must abort.
        let mut dup = nodes.iter().find(|n| n.id == "f:inv1").unwrap().clone();
        dup.id = "dup:inv1".to_string();
        dup.parent_id = Some("dir:invoices_march".to_string());
        nodes.push(dup);

        let result = apply_transfer_with_policy(
            &nodes,
            &["f:inv1".to_string()],
            "dir:invoices_march",
            TransferMode::Copy,
            ConflictPolicy::Skip,
            5001,
        );
        // Skip on a real conflict transfers nothing and reports an error.
        assert!(result.is_err());
        assert_eq!(result.unwrap_err(), "No items transferred.");
    }

    #[test]
    fn test_apply_transfer_with_policy_replace() {
        let mut nodes = initial_nodes();
        // Plant a same-named file in the destination (different id, distinct size) so Replace
        // must overwrite it with the source.
        let mut dup = nodes.iter().find(|n| n.id == "f:inv1").unwrap().clone();
        dup.id = "dup:inv1".to_string();
        dup.parent_id = Some("dir:invoices_march".to_string());
        dup.size = 9_999; // distinct from f:inv1 so replacement is verifiable
        nodes.push(dup);

        let (new_nodes, _) = apply_transfer_with_policy(
            &nodes,
            &["f:inv1".to_string()],
            "dir:invoices_march",
            TransferMode::Copy,
            ConflictPolicy::Replace,
            5002,
        )
        .unwrap();
        // Replace must overwrite the existing same-named file with the source.
        let replaced = new_nodes.iter().find(|n| {
            n.parent_id.as_deref() == Some("dir:invoices_march") && n.name == "invoice_2026-01.pdf"
        });
        assert!(replaced.is_some());
        assert_eq!(replaced.unwrap().size, 1_258_291); // size from f:inv1, not the dup's 9999
        // The pre-existing duplicate must be removed.
        assert!(!new_nodes.iter().any(|n| n.id == "dup:inv1"));
    }

    #[test]
    fn test_compress_nodes() {
        let nodes = initial_nodes();
        let (new_nodes, journal) = compress_nodes(
            &nodes,
            &["f:inv1".to_string(), "f:inv2".to_string()],
            "test_archive",
            ArchiveFormat::Zip,
            "dir:download",
            6000,
        )
        .unwrap();
        assert_eq!(journal.kind, JournalKind::Compress);
        let archive = new_nodes
            .iter()
            .find(|n| n.kind == NodeKind::Archive && n.name == "test_archive.zip")
            .unwrap();
        assert!(archive.archive_entries.is_some());
        assert_eq!(archive.archive_entries.as_ref().unwrap().len(), 2);
    }

    #[test]
    fn test_extract_archive() {
        let nodes = initial_nodes();
        let (compressed_nodes, _) = compress_nodes(
            &nodes,
            &["f:inv1".to_string()],
            "extract_test",
            ArchiveFormat::Zip,
            "dir:download",
            7000,
        )
        .unwrap();
        let archive = compressed_nodes
            .iter()
            .find(|n| n.name == "extract_test.zip")
            .unwrap();
        let (extracted_nodes, journal) =
            extract_archive(&compressed_nodes, &archive.id, "dir:documents", 8000).unwrap();
        assert_eq!(journal.kind, JournalKind::Extract);
        assert!(
            extracted_nodes.iter().any(
                |n| n.parent_id.as_deref() == Some("dir:documents") && n.name == "extract_test"
            )
        );
    }

    #[test]
    fn test_apply_undo_redo() {
        let nodes = initial_nodes();
        let (new_nodes, journal) = create_folder(&nodes, "dir:download", "TestUndo", 9000).unwrap();
        let undone = apply_undo(&new_nodes, &journal);
        assert!(!undone.iter().any(|n| n.name == "TestUndo"));
        let redone = apply_redo(&undone, &journal);
        assert!(redone.iter().any(|n| n.name == "TestUndo"));
    }

    #[test]
    fn test_collect_descendant_ids() {
        let nodes = initial_nodes();
        let desc = collect_descendant_ids(&nodes, &["dir:invoices".to_string()]);
        assert!(desc.contains("dir:invoices"));
        assert!(desc.contains("dir:invoices_march"));
        assert!(desc.contains("dir:invoices_paid"));
        assert!(desc.contains("f:inv1"));
        assert!(desc.contains("f:inv2"));
        assert!(desc.contains("f:inv3"));
        assert!(desc.contains("f:inv_sum"));
        assert!(desc.contains("f:notes_m"));
        assert!(desc.contains("f:inv_paid_1"));
        assert!(desc.contains("f:inv_m1"));
        assert!(desc.contains("f:inv_m2"));
    }

    #[test]
    fn test_make_pane() {
        let pane = make_pane(ROOT_INTERNAL_ID);
        assert_eq!(pane.location_id, ROOT_INTERNAL_ID);
        assert!(pane.archive_sub_path.is_empty());
    }

    #[test]
    fn test_make_keep_both_name() {
        let mut existing = HashSet::new();
        existing.insert("invoice.pdf".to_string());
        existing.insert("invoice (2).pdf".to_string());
        assert_eq!(
            make_keep_both_name(&existing, "invoice.pdf"),
            "invoice (3).pdf"
        );
        assert_eq!(make_keep_both_name(&existing, "other.pdf"), "other.pdf");
    }

    #[test]
    fn test_list_archive_subdir() {
        let nodes = initial_nodes();
        let archive = nodes.iter().find(|n| n.id == "arc:delivery").unwrap();
        let entries = list_archive_subdir(archive, "");
        assert_eq!(entries.len(), 2);
        let covers = list_archive_subdir(archive, "covers");
        assert_eq!(covers.len(), 2);
    }
}
