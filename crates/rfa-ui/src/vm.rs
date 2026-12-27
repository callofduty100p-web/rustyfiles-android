//! View-model builder converting `AppState` into Slint `AppVm`.

use crate::logic;
use crate::model::*;
use crate::ops;
use crate::store::{AppState, PromptKind};
use crate::{
    AppVm, ArchiveRowVm, ArchivesVm, BigFilesVm, BrowserPaneVm, BrowserVm, BucketVm, BulkRowVm,
    BulkVm, CategoryVm, CompressVm, ConflictVm, CrumbVm, FavoritesVm, FerryVm, FolderOptionVm,
    HexRowVm, HomeVm, IncomingVm, InspectorVm, JobVm, JournalVm, LegendVm, NodeVm, OperationsVm,
    OptionVm, PeerVm, PermissionVm, PickerVm, PreviewLineVm, PreviewVm, PromptVm, PropertyVm,
    PropsVm, RecentVm, RemoteViewVm, RemoteVm, SearchVm, SettingsVm, SideItemVm, SnackbarVm, TabVm,
    ThresholdVm, ToolVm, TrashVm,
};
use slint::{Color, ModelRc, SharedString, VecModel};

fn s(val: &str) -> SharedString {
    SharedString::from(val)
}

fn model<T: 'static + Clone>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

pub(crate) fn plural(n: usize, singular: &'static str, plural_word: &'static str) -> &'static str {
    if n == 1 { singular } else { plural_word }
}

pub(crate) fn count_label(n: usize, singular: &'static str, plural_word: &'static str) -> String {
    format!("{n} {}", plural(n, singular, plural_word))
}

/// Status line under the Search title in real mode (searching, complete,
/// truncated or cancelled).
fn real_search_status_label(state: &AppState, visible_results: usize) -> String {
    if state.permission_needed {
        return "Storage access needed".to_string();
    }
    if state.search_query.trim().is_empty() {
        return "Search internal storage".to_string();
    }
    if let Some(result) = &state.real_search.result {
        if result.cancelled {
            return if visible_results == 0 {
                "Search cancelled".to_string()
            } else {
                format!(
                    "Search cancelled — {} shown",
                    count_label(visible_results, "result", "results")
                )
            };
        }
        if result.truncated {
            return format!(
                "Showing first {} — search limit reached",
                count_label(result.entries.len(), "result", "results")
            );
        }
        return format!("Searched {}", count_label(result.visited, "item", "items"));
    }
    if state.real_search.pending.is_some() || state.real_search.inflight_tag.is_some() {
        "Searching internal storage…".to_string()
    } else {
        "Search internal storage".to_string()
    }
}

/// Empty-state message under the Search field in real mode.
fn real_search_empty_label(state: &AppState, visible_results: usize) -> String {
    if state.search_query.trim().is_empty() {
        return String::new();
    }
    if let Some(result) = &state.real_search.result {
        if result.cancelled && result.entries.is_empty() {
            return "Search cancelled".to_string();
        }
        if !result.entries.is_empty() && visible_results == 0 {
            return "No matching files for this filter".to_string();
        }
        return "No matching files".to_string();
    }
    if state.real_search.pending.is_some() || state.real_search.inflight_tag.is_some() {
        "Searching…".to_string()
    } else {
        "No matching files".to_string()
    }
}

fn hex_color(hex: &str) -> Color {
    let hex = hex.trim_start_matches('#');
    if hex.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
        )
    {
        return Color::from_rgb_u8(r, g, b);
    }
    Color::from_rgb_u8(142, 138, 148)
}

fn token_color(token: &str, dark: bool) -> Color {
    match (token, dark) {
        ("--chip-pdf-bg", true) => hex_color("#4A1919"),
        ("--chip-pdf-bg", false) => hex_color("#FDECEA"),
        ("--chip-pdf-fg", true) => hex_color("#FFB4AB"),
        ("--chip-pdf-fg", false) => hex_color("#B42318"),
        ("--chip-zip-bg", true) => hex_color("#4A2C00"),
        ("--chip-zip-bg", false) => hex_color("#FFE0B2"),
        ("--chip-zip-fg", true) => hex_color("#FFCC80"),
        ("--chip-zip-fg", false) => hex_color("#8A3F00"),
        ("--chip-xls-bg", true) => hex_color("#3D1A4A"),
        ("--chip-xls-bg", false) => hex_color("#F3E5F5"),
        ("--chip-xls-fg", true) => hex_color("#E1BEE7"),
        ("--chip-xls-fg", false) => hex_color("#7B1FA2"),
        ("--chip-neutral-bg", true) => hex_color("#2B2930"),
        ("--chip-neutral-bg", false) => hex_color("#ECE9F0"),
        ("--chip-neutral-fg", true) => hex_color("#CFCAD6"),
        ("--chip-neutral-fg", false) => hex_color("#3B3740"),
        _ => hex_color("#8E8A94"),
    }
}

pub fn is_dark(state: &AppState) -> bool {
    // System falls back to light: this in-memory build has no OS appearance input,
    // matching the CSS default when no prefers-color-scheme query matches.
    match state.settings.theme {
        ThemeMode::Dark => true,
        ThemeMode::Light | ThemeMode::System => false,
    }
}

fn node_vm(state: &AppState, node: &FsNode, selected: bool, focused: bool) -> NodeVm {
    let dark = is_dark(state);
    let chip = logic::chip_meta(&node.name, node.kind);
    let cat = logic::get_file_category(node);
    let child_count = if node.kind == NodeKind::Dir {
        let count = ops::count_direct_children(&state.nodes, &node.id, state.settings.show_hidden);
        count_label(count, "item", "items")
    } else {
        String::new()
    };
    let size_label = if node.kind == NodeKind::Dir {
        child_count.clone()
    } else {
        logic::format_bytes(node.size)
    };
    let modified_label = logic::format_short_date(node.modified_at);
    let detail_label = format!("{size_label} · {modified_label}");
    let path = state.display_path_of(Some(&node.id));
    let parent_path = state.display_path_of(node.parent_id.as_deref());
    let dimensions_label = node
        .dimensions
        .map_or_else(String::new, |(w, h)| format!("{w} × {h}"));
    let duration_label = node
        .duration_sec
        .map_or_else(String::new, logic::format_duration);

    NodeVm {
        id: s(&node.id),
        name: s(&node.name),
        parent_id: s(node.parent_id.as_deref().unwrap_or("")),
        path: s(&path),
        parent_path: s(&parent_path),
        detail_label: s(&detail_label),
        size_label: s(&size_label),
        type_label: s(&chip.type_label),
        modified_label: s(&modified_label),
        modified_full_label: s(&logic::format_date_time(node.modified_at)),
        deleted_label: s(&node
            .trashed_at
            .map_or_else(String::new, logic::format_short_date)),
        trashed_from: s(node.trashed_from_path.as_deref().unwrap_or("")),
        dimensions_label: s(&dimensions_label),
        duration_label: s(&duration_label),
        child_count_label: s(&child_count),
        sha256: s(""),
        mime_label: s(node.mime.as_deref().unwrap_or(&chip.type_label)),
        chip_label: s(&chip.label),
        chip_bg: token_color(chip.bg_token, dark),
        chip_fg: token_color(chip.fg_token, dark),
        thumb_index: -1,
        is_dir: node.kind == NodeKind::Dir,
        is_archive: node.kind == NodeKind::Archive,
        is_image: cat == FileCategory::Image,
        is_video: cat == FileCategory::Video,
        is_audio: cat == FileCategory::Audio,
        is_text: matches!(cat, FileCategory::Document | FileCategory::Code),
        is_hidden: node.hidden || node.name.starts_with('.'),
        selected,
        focused,
        favorite: state.pinned_ids.contains(&node.id),
        match_label: s(&chip.type_label),
    }
}

fn opt(id: &str, label: &str, active: bool) -> OptionVm {
    OptionVm {
        id: s(id),
        label: s(label),
        active,
    }
}

fn build_pane_vm(state: &AppState, pane: &PaneState, pane_id: &str, active: bool) -> BrowserPaneVm {
    let dark = is_dark(state);
    let in_archive = !pane.archive_sub_path.is_empty()
        || state
            .nodes
            .iter()
            .any(|n| n.id == pane.location_id && n.kind == NodeKind::Archive);
    let loc_node = state.nodes.iter().find(|n| n.id == pane.location_id);
    let title = loc_node.map_or_else(|| "Files".into(), |n| n.name.clone());
    let mut path_label = if state.is_real() {
        state.display_path_of(Some(&pane.location_id))
    } else {
        ops::get_display_path(&state.nodes, &pane.location_id)
    };
    if !pane.archive_sub_path.is_empty() {
        path_label = format!("{path_label} / {}", pane.archive_sub_path);
    }

    let tabs: Vec<TabVm> = if pane_id == "primary" {
        state
            .tabs
            .iter()
            .map(|t| TabVm {
                id: s(&t.id),
                label: s(&t.label),
                active: t.id == state.active_tab_id,
            })
            .collect()
    } else {
        Vec::new()
    };

    let mut crumbs: Vec<CrumbVm> = ops::get_breadcrumbs(&state.nodes, &pane.location_id)
        .into_iter()
        .map(|n| CrumbVm {
            id: s(&n.id),
            label: s(&n.name),
        })
        .collect();
    if !pane.archive_sub_path.is_empty() {
        let mut acc = String::new();
        for seg in pane.archive_sub_path.split('/').filter(|s| !s.is_empty()) {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(seg);
            crumbs.push(CrumbVm {
                id: s(&format!("archive:{acc}")),
                label: s(seg),
            });
        }
    }

    let items: Vec<NodeVm> = if in_archive && let Some(arc) = loc_node {
        ops::list_archive_subdir(arc, &pane.archive_sub_path)
            .into_iter()
            .map(|e| {
                let chip = logic::chip_meta(
                    &e.name,
                    if e.is_dir {
                        NodeKind::Dir
                    } else {
                        NodeKind::File
                    },
                );
                let size_label = if e.is_dir {
                    "Folder".into()
                } else {
                    logic::format_bytes(e.size)
                };
                NodeVm {
                    id: s(&format!("archive:{}", e.full_path)),
                    name: s(&e.name),
                    parent_id: s(&arc.id),
                    path: s(&e.full_path),
                    parent_path: s(&arc.name),
                    detail_label: s(&size_label),
                    size_label: s(&size_label),
                    type_label: s(&chip.type_label),
                    modified_label: s(&logic::format_short_date(e.modified_at)),
                    modified_full_label: s(&logic::format_date_time(e.modified_at)),
                    deleted_label: s(""),
                    trashed_from: s(""),
                    dimensions_label: s(""),
                    duration_label: s(""),
                    child_count_label: s(""),
                    sha256: s(""),
                    mime_label: s(&chip.type_label),
                    chip_label: s(&chip.label),
                    chip_bg: token_color(chip.bg_token, dark),
                    chip_fg: token_color(chip.fg_token, dark),
                    thumb_index: -1,
                    is_dir: e.is_dir,
                    is_archive: false,
                    is_image: false,
                    is_video: false,
                    is_audio: false,
                    is_text: e.content.is_some(),
                    is_hidden: false,
                    selected: false,
                    focused: false,
                    favorite: false,
                    match_label: s(""),
                }
            })
            .collect()
    } else {
        ops::list_children(
            &state.nodes,
            &pane.location_id,
            state.settings.show_hidden,
            state.sort_field,
            state.sort_dir,
        )
        .iter()
        .map(|n| {
            let sel = pane.selected_ids.contains(&n.id);
            let foc = state.focused_node_id.as_deref() == Some(n.id.as_str());
            node_vm(state, n, sel, foc)
        })
        .collect()
    };

    let selected_count = pane.selected_ids.len() as i32;
    let can_extract_selection = pane.selected_ids.iter().any(|id| {
        state
            .nodes
            .iter()
            .any(|n| &n.id == id && n.kind == NodeKind::Archive)
    });
    let total_bytes: u64 = items.iter().filter(|n| !n.is_dir).map(|_| 0u64).sum();
    let _ = total_bytes;
    let status_left = count_label(items.len(), "item", "items");
    let status_right = if selected_count > 0 {
        format!("{selected_count} selected")
    } else {
        path_label.clone()
    };

    BrowserPaneVm {
        pane_id: s(pane_id),
        active,
        title: s(&title),
        path_label: s(&path_label),
        has_tabs: !tabs.is_empty(),
        tabs: model(tabs),
        crumbs: model(crumbs),
        in_archive,
        archive_label: s(loc_node.map_or("", |n| n.name.as_str())),
        empty: items.is_empty(),
        items: model(items),
        view_mode: s(state.view_mode.as_str()),
        density: s(state.settings.density.as_str()),
        sort_field: s(state.sort_field.as_str()),
        sort_dir: s(state.sort_dir.as_str()),
        show_hidden: state.settings.show_hidden,
        selected_count,
        selected_label: s(&format!("{selected_count} selected")),
        status_left: s(&status_left),
        status_right: s(&status_right),
        empty_title: s("Folder is empty"),
        empty_detail: s("Create a folder or copy files here."),
        can_back: pane.history_index > 0,
        can_forward: pane.history_index + 1 < pane.history.len(),
        can_up: !pane.archive_sub_path.is_empty()
            || loc_node.is_some_and(|n| n.parent_id.is_some()),
        can_new_folder: !in_archive,
        can_extract: in_archive,
        can_compress: selected_count > 0 && !in_archive,
        can_extract_selection,
        can_undo: !state.undo_stack.is_empty(),
        can_redo: !state.redo_stack.is_empty(),
        is_root: pane.location_id == ROOT_INTERNAL_ID && pane.archive_sub_path.is_empty(),
        page_index: 1,
        page_count: 1,
    }
}

pub fn build_app_vm(state: &AppState) -> AppVm {
    let dark = is_dark(state);
    let breakdown = logic::storage_breakdown(&state.nodes);
    // Real mode uses statvfs capacity/free/used bytes; the seeded demo keeps
    // its deterministic 128 GB capacity and tracked-bytes accounting.
    let (capacity_bytes, used_bytes, free_bytes, total_capacity_label): (u64, u64, u64, String) =
        if let Some(stats) = state.storage_stats {
            (
                stats.total_bytes.max(1),
                stats.used_bytes(),
                stats.available_bytes,
                logic::format_bytes(stats.total_bytes),
            )
        } else {
            let capacity = 128 * 1024 * 1024 * 1024u64;
            let used = breakdown.total_bytes;
            (
                capacity,
                used,
                capacity.saturating_sub(used),
                "128 GB".to_string(),
            )
        };
    let pct = if state.permission_needed {
        0.0
    } else {
        ((used_bytes as f64 / capacity_bytes as f64) * 100.0).clamp(1.0, 99.0) as f32
    };
    let storage_free_label = if state.permission_needed {
        "Storage access needed".to_string()
    } else {
        format!("{} free", logic::format_bytes(free_bytes))
    };
    let storage_used_label = if state.permission_needed {
        "Grant All files access to view real storage".to_string()
    } else {
        format!(
            "{} used of {}",
            logic::format_bytes(used_bytes),
            total_capacity_label
        )
    };

    let pending_transfers = state
        .incoming_transfers
        .iter()
        .filter(|t| t.status == TransferStatus::Pending)
        .count() as i32;
    let trash_count = state
        .nodes
        .iter()
        .filter(|n| n.backend == BackendKind::Trash)
        .count();

    let sidebar_locations = vec![
        SideItemVm {
            id: s("home"),
            label: s("Home"),
            icon: s("home"),
            route: s("home"),
            active: state.route == AppRoute::Home,
            badge: s(""),
            show_badge: false,
        },
        SideItemVm {
            id: s(ROOT_INTERNAL_ID),
            label: s("Internal storage"),
            icon: s("hard-drive"),
            route: s("browser"),
            active: state.route == AppRoute::Browser,
            badge: s(""),
            show_badge: false,
        },
        SideItemVm {
            id: s("trash"),
            label: s("Trash"),
            icon: s("trash-2"),
            route: s("trash"),
            active: state.route == AppRoute::Trash,
            badge: s(&trash_count.to_string()),
            show_badge: trash_count > 0,
        },
    ];

    let sidebar_pinned: Vec<SideItemVm> = state
        .pinned_ids
        .iter()
        .filter_map(|id| state.nodes.iter().find(|n| &n.id == id))
        .map(|n| SideItemVm {
            id: s(&n.id),
            label: s(&n.name),
            icon: s("folder"),
            route: s("browser"),
            active: state.route == AppRoute::Browser && state.primary_pane.location_id == n.id,
            badge: s(""),
            show_badge: false,
        })
        .collect();

    let buckets: Vec<BucketVm> = breakdown
        .buckets
        .iter()
        .map(|b| BucketVm {
            label: s(&b.label),
            bytes_label: s(&logic::format_bytes(b.bytes)),
            count_label: s(&count_label(b.count, "file", "files")),
            percent: b.percent,
            value_label: s(&logic::format_bytes(b.bytes)),
            color: hex_color(&b.color),
        })
        .collect();

    let cat_dir = |names: &[&str], fallback: &str| -> String {
        if state.is_real() {
            state
                .nodes
                .iter()
                .find(|n| {
                    n.kind == NodeKind::Dir
                        && n.parent_id.as_deref() == Some(ROOT_INTERNAL_ID)
                        && names.iter().any(|name| n.name.eq_ignore_ascii_case(name))
                })
                .map_or_else(|| ROOT_INTERNAL_ID.to_string(), |n| n.id.clone())
        } else {
            fallback.to_string()
        }
    };
    let downloads_dir = cat_dir(&["Download", "Downloads"], "dir:download");
    let images_dir = cat_dir(&["DCIM", "Pictures", "Images"], "dir:camera");
    let docs_dir = cat_dir(&["Documents", "Docs"], "dir:documents");
    let categories = vec![
        CategoryVm {
            id: s("cat-downloads"),
            label: s("Downloads"),
            icon: s("download"),
            route: s("browser"),
            location_id: s(&downloads_dir),
            tile_bg: token_color("--chip-zip-bg", dark),
            tile_fg: token_color("--chip-zip-fg", dark),
            tile_border: hex_color("#FF9800"),
            dot: false,
        },
        CategoryVm {
            id: s("cat-images"),
            label: s("Images"),
            icon: s("image"),
            route: s("browser"),
            location_id: s(&images_dir),
            tile_bg: token_color("--chip-xls-bg", dark),
            tile_fg: token_color("--chip-xls-fg", dark),
            tile_border: hex_color("#9C27B0"),
            dot: false,
        },
        CategoryVm {
            id: s("cat-docs"),
            label: s("Documents"),
            icon: s("file-text"),
            route: s("browser"),
            location_id: s(&docs_dir),
            tile_bg: token_color("--chip-neutral-bg", dark),
            tile_fg: token_color("--chip-neutral-fg", dark),
            tile_border: hex_color("#5E6E82"),
            dot: false,
        },
        CategoryVm {
            id: s("cat-archives"),
            label: s("Archives"),
            icon: s("archive"),
            route: s("archives"),
            location_id: s(""),
            tile_bg: token_color("--chip-pdf-bg", dark),
            tile_fg: token_color("--chip-pdf-fg", dark),
            tile_border: hex_color("#FF9800"),
            dot: false,
        },
    ];

    let tools = vec![
        ToolVm {
            id: s("tool-large"),
            label: s("Big files"),
            detail: s("Find large items quickly"),
            icon: s("hard-drive"),
            route: s("large"),
        },
        ToolVm {
            id: s("tool-ferry"),
            label: s("Ferry"),
            detail: s("Local Wi-Fi device transfer"),
            icon: s("send"),
            route: s("ferry"),
        },
        ToolVm {
            id: s("tool-ops"),
            label: s("Operations"),
            detail: s("Jobs & undo history"),
            icon: s("layers"),
            route: s("operations"),
        },
    ];

    // Only the visible screen's recent list is materialised. Nodes are borrowed
    // (no `FsNode` clones, which would copy content/archive payloads).
    let recent_items: Vec<NodeVm> = if state.route == AppRoute::Recent {
        let mut recent: Vec<&FsNode> = state
            .nodes
            .iter()
            .filter(|n| n.backend != BackendKind::Trash && n.kind != NodeKind::Dir)
            .collect();
        recent.sort_by_key(|a| std::cmp::Reverse(a.modified_at));
        recent
            .into_iter()
            .take(20)
            .map(|n| node_vm(state, n, false, false))
            .collect()
    } else {
        Vec::new()
    };
    let home_recent: Vec<NodeVm> = if state.route == AppRoute::Home {
        let top: Vec<&FsNode> = {
            let mut recent: Vec<&FsNode> = state
                .nodes
                .iter()
                .filter(|n| n.backend != BackendKind::Trash && n.kind != NodeKind::Dir)
                .collect();
            // Partial selection keeps only 6 indices in memory, not a full sort
            // of copied nodes.
            if recent.len() > 6 {
                recent.select_nth_unstable_by(5, |a, b| b.modified_at.cmp(&a.modified_at));
                recent.truncate(6);
            }
            recent.sort_by_key(|a| std::cmp::Reverse(a.modified_at));
            recent
        };
        top.into_iter()
            .map(|n| node_vm(state, n, false, false))
            .collect()
    } else {
        Vec::new()
    };

    let home = HomeVm {
        title: s("RustyFiles"),
        search_placeholder: s("Search files, folders, or extensions..."),
        storage_title: s("Internal storage"),
        storage_free_label: s(&storage_free_label),
        storage_used_label: s(&storage_used_label),
        storage_percent: pct,
        seg_images: 28.0,
        seg_videos: 32.0,
        seg_docs: 18.0,
        seg_other: 22.0,
        legend: model(vec![
            LegendVm {
                label: s("Images"),
                color: hex_color("#FB8C00"),
            },
            LegendVm {
                label: s("Video"),
                color: hex_color("#9C27B0"),
            },
            LegendVm {
                label: s("Docs"),
                color: hex_color("#5E6E82"),
            },
            LegendVm {
                label: s("Other"),
                color: hex_color("#8E8A94"),
            },
        ]),
        categories: model(categories),
        tools: model(tools),
        recent_empty: home_recent.is_empty(),
        recent: model(home_recent),
        buckets: model(buckets),
        breakdown_title: s("Storage breakdown"),
        breakdown_total_label: s("Total tracked"),
        breakdown_total_size: s(&logic::format_bytes(used_bytes)),
        breakdown_count_label: s(&count_label(breakdown.total_files, "file", "files")),
    };

    let fav_items: Vec<NodeVm> = if state.route == AppRoute::Favorites {
        logic::favorite_node_refs(&state.nodes, &state.pinned_ids)
            .into_iter()
            .map(|n| node_vm(state, n, false, false))
            .collect()
    } else {
        Vec::new()
    };

    let min_bytes = match state.bigfiles_threshold_id.as_str() {
        "10mb" => 10 * 1024 * 1024,
        "500mb" => 500 * 1024 * 1024,
        _ => 100 * 1024 * 1024,
    };
    let (big_count, big_total, _big_largest, big_vms): (usize, u64, Option<u64>, Vec<NodeVm>) =
        if state.route == AppRoute::Large {
            let big_nodes =
                logic::big_file_refs(&state.nodes, min_bytes, state.settings.show_hidden);
            let (count, total, largest) = logic::summarize_big_file_refs(&big_nodes);
            let vms = big_nodes
                .iter()
                .map(|n| node_vm(state, n, false, false))
                .collect();
            (count, total, largest, vms)
        } else {
            (0, 0, None, Vec::new())
        };

    let search_active = state.route == AppRoute::Search;
    let search_ids: Vec<String> = if search_active {
        state.search_result_ids()
    } else {
        Vec::new()
    };
    let search_vms: Vec<NodeVm> = if search_active {
        // One id -> node map per build instead of scanning all nodes per hit.
        let by_id: std::collections::HashMap<&str, &FsNode> =
            state.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        search_ids
            .iter()
            .filter_map(|id| by_id.get(id.as_str()).copied())
            .map(|n| node_vm(state, n, false, false))
            .collect()
    } else {
        Vec::new()
    };
    let (indexed_label, search_empty_label) = if search_active {
        if state.is_real() {
            (
                real_search_status_label(state, search_vms.len()),
                real_search_empty_label(state, search_vms.len()),
            )
        } else {
            (
                format!(
                    "{} indexed items",
                    logic::indexed_count(&state.nodes, state.settings.show_hidden)
                ),
                "No matching files".to_string(),
            )
        }
    } else {
        (String::new(), String::new())
    };

    let (trash_vms, trash_total): (Vec<NodeVm>, u64) = if state.route == AppRoute::Trash {
        let trash_nodes: Vec<&FsNode> = state
            .nodes
            .iter()
            .filter(|n| n.backend == BackendKind::Trash)
            .collect();
        let total: u64 = trash_nodes
            .iter()
            .fold(0u64, |acc, n| acc.saturating_add(n.size));
        let vms = trash_nodes
            .iter()
            .map(|n| node_vm(state, n, state.trash_selected_ids.contains(&n.id), false))
            .collect();
        (vms, total)
    } else {
        (Vec::new(), 0)
    };

    let archive_vms: Vec<NodeVm> = if state.route == AppRoute::Archives {
        state
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Archive && n.backend != BackendKind::Trash)
            .map(|n| node_vm(state, n, false, false))
            .collect()
    } else {
        Vec::new()
    };

    let browser = BrowserVm {
        dual: state.dual_pane,
        primary: build_pane_vm(
            state,
            &state.primary_pane,
            "primary",
            state.active_pane == 0,
        ),
        secondary: build_pane_vm(
            state,
            &state.secondary_pane,
            "secondary",
            state.active_pane == 1,
        ),
    };

    let focused_node = state
        .focused_node_id
        .as_deref()
        .and_then(|id| state.nodes.iter().find(|n| n.id == id));
    let inspector = if let Some(n) = focused_node {
        let nvm = node_vm(state, n, false, true);
        let props = vec![
            PropertyVm {
                label: s("Kind"),
                value: nvm.type_label.clone(),
                mono: false,
            },
            PropertyVm {
                label: s("Size"),
                value: nvm.size_label.clone(),
                mono: false,
            },
            PropertyVm {
                label: s("Modified"),
                value: nvm.modified_full_label.clone(),
                mono: false,
            },
            PropertyVm {
                label: s("Path"),
                value: nvm.path.clone(),
                mono: true,
            },
        ];
        InspectorVm {
            visible: state.inspector_open,
            has_node: true,
            node: nvm,
            props: model(props),
            checksum_label: s("Signature (demo)"),
            checksum: s(state.checksum_value.as_deref().unwrap_or("")),
            computing: false,
            section_title: s("Inspector"),
        }
    } else {
        InspectorVm {
            visible: state.inspector_open,
            has_node: false,
            node: NodeVm::default(),
            props: model(Vec::new()),
            checksum_label: s("Signature (demo)"),
            checksum: s(""),
            computing: false,
            section_title: s("Inspector"),
        }
    };

    let jobs: Vec<JobVm> = state
        .jobs
        .iter()
        .map(|j| JobVm {
            id: s(&j.id),
            label: s(&j.label),
            detail: s(&j.detail),
            icon: s("layers"),
            tone: s(j.status.as_str()),
            status: s(j.status.as_str()),
            status_label: s(j.status.as_str()),
            status_icon: s("check"),
            progress: j.progress as f32,
            progress_label: s(&format!("{}%", j.progress)),
            bytes_label: s(&format!(
                "{} / {}",
                logic::format_bytes(j.bytes_done),
                logic::format_bytes(j.bytes_total)
            )),
            time_label: s(&logic::format_short_date(j.created_at)),
            active: matches!(j.status, JobStatus::Running | JobStatus::Queued),
            paused: j.status == JobStatus::Paused,
            done: j.status == JobStatus::Done,
            can_pause: j.status == JobStatus::Running,
            can_resume: j.status == JobStatus::Paused,
            can_cancel: matches!(
                j.status,
                JobStatus::Running | JobStatus::Paused | JobStatus::Queued
            ),
        })
        .collect();

    let journal: Vec<JournalVm> = state
        .undo_stack
        .iter()
        .rev()
        .map(|e| JournalVm {
            id: s(&e.id),
            label: s(&e.label),
            time_label: s(&logic::format_date_time(e.timestamp)),
            kind_label: s(e.kind.as_str()),
            icon: s("history"),
            tone: s("accent"),
        })
        .collect();

    let operations = OperationsVm {
        jobs_empty: jobs.is_empty(),
        journal_empty: journal.is_empty(),
        active_count: jobs.iter().filter(|j| j.active).count() as i32,
        jobs: model(jobs),
        journal: model(journal),
        can_undo: !state.undo_stack.is_empty(),
        can_redo: !state.redo_stack.is_empty(),
        undo_label: s(state.undo_stack.last().map_or("Undo", |e| e.label.as_str())),
        redo_label: s(state.redo_stack.last().map_or("Redo", |e| e.label.as_str())),
        jobs_title: s("Active jobs"),
        journal_title: s("Undo journal"),
    };

    let peers: Vec<PeerVm> = state
        .peers
        .iter()
        .map(|p| PeerVm {
            id: s(&p.id),
            name: s(&p.name),
            device: s(&p.device),
            trusted: p.trusted,
            pin: s(&p.pairing_pin),
            distance_label: s(&p.distance_label),
            initials: s(&p.name.chars().take(2).collect::<String>()),
            status_label: s(if p.trusted {
                "Trusted"
            } else {
                "Needs pairing"
            }),
            is_selected: state.selected_peer_id.as_deref() == Some(p.id.as_str()),
        })
        .collect();
    let incoming: Vec<IncomingVm> = state
        .incoming_transfers
        .iter()
        .map(|t| IncomingVm {
            id: s(&t.id),
            file_name: s(&t.file_name),
            sender: s(&t.sender_name),
            device: s(&t.sender_device),
            size_label: s(&logic::format_bytes(t.size_bytes)),
            progress: t.progress as f32,
            progress_label: s(&format!("{}%", t.progress)),
            status_label: s(t.status.as_str()),
            pending: t.status == TransferStatus::Pending,
        })
        .collect();
    let queued: Vec<NodeVm> = state
        .ferry_queued_ids
        .iter()
        .filter_map(|id| state.nodes.iter().find(|n| &n.id == id))
        .map(|n| node_vm(state, n, false, false))
        .collect();
    let pairing_peer = state
        .pairing_peer_id
        .as_deref()
        .and_then(|id| state.peers.iter().find(|p| p.id == id));

    let ferry = FerryVm {
        peers_empty: peers.is_empty(),
        incoming_empty: incoming.is_empty(),
        queued_empty: queued.is_empty(),
        queued_count: queued.len() as i32,
        queued_label: s(&format!("{} queued", queued.len())),
        peers: model(peers),
        incoming: model(incoming),
        queued: model(queued),
        visibility: s(state.settings.ferry_visibility.as_str()),
        visibility_options: model(vec![
            opt(
                "off",
                "Off",
                state.settings.ferry_visibility == FerryVisibility::Off,
            ),
            opt(
                "trusted",
                "Trusted",
                state.settings.ferry_visibility == FerryVisibility::Trusted,
            ),
            opt(
                "everyone",
                "Everyone",
                state.settings.ferry_visibility == FerryVisibility::Everyone,
            ),
        ]),
        pairing: pairing_peer.is_some(),
        pairing_pin: s(pairing_peer.map_or("", |p| p.pairing_pin.as_str())),
        pairing_peer: s(pairing_peer.map_or("", |p| p.name.as_str())),
        send_label: s("Send"),
        title: s("Ferry"),
        subtitle: s("Local Wi-Fi transfer with nearby devices"),
    };

    let conns: Vec<RemoteVm> = state
        .remotes
        .iter()
        .map(|r| RemoteVm {
            id: s(&r.id),
            label: s(&r.label),
            protocol_label: s(&r.protocol.as_str().to_uppercase()),
            host: s(&r.host),
            port_label: s(&r.port.to_string()),
            username: s(&r.username),
            auth_label: s(r.auth_method.as_str()),
            connected: r.connected,
            last_connected_label: s(&r
                .last_connected_at
                .map_or_else(|| "Never".into(), logic::format_short_date)),
            path_label: s(&format!(
                "{}://{}@{}:{}",
                r.protocol.as_str(),
                r.username,
                r.host,
                r.port
            )),
            icon: s("server"),
        })
        .collect();
    let remote = RemoteViewVm {
        enabled: state.settings.remote_enabled,
        count_label: s(&count_label(conns.len(), "server", "servers")),
        empty: conns.is_empty(),
        connections: model(conns),
        title: s("Remote locations"),
        subtitle: s("SFTP and FTP connections (Keystore-backed)"),
    };

    let settings = SettingsVm {
        theme: s(state.settings.theme.as_str()),
        theme_options: model(vec![
            opt(
                "system",
                "System",
                state.settings.theme == ThemeMode::System,
            ),
            opt("light", "Light", state.settings.theme == ThemeMode::Light),
            opt("dark", "Dark", state.settings.theme == ThemeMode::Dark),
        ]),
        dynamic_color: state.settings.dynamic_color,
        density: s(state.settings.density.as_str()),
        density_options: model(vec![
            opt(
                "standard",
                "Standard",
                state.settings.density == Density::Standard,
            ),
            opt(
                "compact",
                "Compact",
                state.settings.density == Density::Compact,
            ),
        ]),
        default_sort: s(state.settings.default_sort.as_str()),
        sort_options: model(vec![
            opt(
                "name",
                "Name",
                state.settings.default_sort == SortField::Name,
            ),
            opt(
                "size",
                "Size",
                state.settings.default_sort == SortField::Size,
            ),
            opt(
                "modifiedAt",
                "Date",
                state.settings.default_sort == SortField::ModifiedAt,
            ),
            opt(
                "type",
                "Type",
                state.settings.default_sort == SortField::Type,
            ),
        ]),
        show_hidden: state.settings.show_hidden,
        thumbnails: state.settings.thumbnails_enabled,
        name_index: state.settings.name_index_enabled,
        cache_used_label: s(&format!("{} MB used", state.settings.cache_used_mb)),
        cache_budget_label: s(&format!("{} MB", state.settings.cache_budget_mb)),
        cache_percent: ((state.settings.cache_used_mb as f32
            / state.settings.cache_budget_mb.max(1) as f32)
            * 100.0)
            .min(100.0),
        cache_options: model(vec![
            opt("32", "32 MB", state.settings.cache_budget_mb == 32),
            opt("64", "64 MB", state.settings.cache_budget_mb == 64),
            opt("128", "128 MB", state.settings.cache_budget_mb == 128),
        ]),
        ferry_visibility: s(state.settings.ferry_visibility.as_str()),
        ferry_options: model(vec![
            opt(
                "off",
                "Off",
                state.settings.ferry_visibility == FerryVisibility::Off,
            ),
            opt(
                "trusted",
                "Trusted",
                state.settings.ferry_visibility == FerryVisibility::Trusted,
            ),
            opt(
                "everyone",
                "Everyone",
                state.settings.ferry_visibility == FerryVisibility::Everyone,
            ),
        ]),
        trash_retention: s(&state.settings.trash_retention_days.to_string()),
        retention_options: model(vec![
            opt("7", "7 days", state.settings.trash_retention_days == 7),
            opt("30", "30 days", state.settings.trash_retention_days == 30),
            opt("90", "90 days", state.settings.trash_retention_days == 90),
        ]),
        remote_enabled: state.settings.remote_enabled,
        version_label: s("RustyFiles Android 0.1.0"),
        about_label: s("Rust + Slint 1.19 rewrite"),
    };

    let bulk_preview = if state.bulk.visible {
        let bulk_targets: Vec<FsNode> = state
            .nodes
            .iter()
            .filter(|n| state.bulk.target_ids.contains(&n.id))
            .cloned()
            .collect();
        logic::bulk_rename_preview(&bulk_targets, &state.bulk.options, &[])
    } else {
        BulkRenamePreview {
            rows: Vec::new(),
            regex_error: None,
            has_errors: false,
            change_count: 0,
        }
    };
    let bulk = BulkVm {
        visible: state.bulk.visible,
        title: s("Bulk rename"),
        rows: model(
            bulk_preview
                .rows
                .iter()
                .map(|r| BulkRowVm {
                    old_name: s(&r.old_name),
                    new_name: s(&r.new_name),
                    error: s(r.error.as_deref().unwrap_or("")),
                    has_error: r.error.is_some(),
                })
                .collect(),
        ),
        summary: s(&format!(
            "{} to rename",
            count_label(bulk_preview.change_count, "item", "items")
        )),
        pattern: s(&state.bulk.options.find),
        replacement: s(&state.bulk.options.replace),
        use_regex: state.bulk.options.use_regex,
        regex_error: s(bulk_preview.regex_error.as_deref().unwrap_or("")),
        transform: s(state.bulk.options.case_transform.as_str()),
        transform_options: model(vec![
            opt(
                "none",
                "None",
                state.bulk.options.case_transform == CaseTransform::None,
            ),
            opt(
                "lower",
                "lower",
                state.bulk.options.case_transform == CaseTransform::Lower,
            ),
            opt(
                "upper",
                "UPPER",
                state.bulk.options.case_transform == CaseTransform::Upper,
            ),
            opt(
                "title",
                "Title",
                state.bulk.options.case_transform == CaseTransform::Title,
            ),
        ]),
        number_position: s(state.bulk.options.number_position.as_str()),
        start_number: s(&state.bulk.start_number_text),
        padding: s(&state.bulk.padding_text),
        template: s(&state.bulk.template),
        valid_count: bulk_preview.change_count as i32,
        error_count: i32::from(bulk_preview.has_errors),
        can_confirm: !bulk_preview.has_errors
            && bulk_preview.regex_error.is_none()
            && bulk_preview.change_count > 0,
        confirm_label: s("Rename all"),
    };

    let folder_options: Vec<FolderOptionVm> = if state.picker.visible {
        let dirs: Vec<&FsNode> = state
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Dir && n.backend != BackendKind::Trash)
            .collect();
        let depth_of = |node: &FsNode| -> i32 {
            let mut depth = 0i32;
            let mut current = node;
            while current.id != ROOT_INTERNAL_ID && depth < 64 {
                let Some(parent_id) = current.parent_id.as_deref() else {
                    break;
                };
                let Some(parent) = state.nodes.iter().find(|n| n.id == parent_id) else {
                    break;
                };
                depth += 1;
                current = parent;
            }
            depth
        };
        dirs.iter()
            .map(|n| FolderOptionVm {
                id: s(&n.id),
                label: s(&n.name),
                path: s(&state.display_path_of(Some(&n.id))),
                depth: depth_of(n),
                selected: n.id == state.picker.selected_id,
            })
            .collect()
    } else {
        Vec::new()
    };

    let props_node = state
        .properties_node_id
        .as_deref()
        .and_then(|id| state.nodes.iter().find(|n| n.id == id));
    let properties = if let Some(n) = props_node {
        let nvm = node_vm(state, n, false, false);
        PropsVm {
            visible: true,
            title: s(&format!("Properties — {}", n.name)),
            rows: model(vec![
                PropertyVm {
                    label: s("Type"),
                    value: nvm.type_label.clone(),
                    mono: false,
                },
                PropertyVm {
                    label: s("Size"),
                    value: nvm.size_label.clone(),
                    mono: false,
                },
                PropertyVm {
                    label: s("Path"),
                    value: nvm.path.clone(),
                    mono: true,
                },
                PropertyVm {
                    label: s("Modified"),
                    value: nvm.modified_full_label.clone(),
                    mono: false,
                },
            ]),
            node: nvm,
            digest: s(&logic::compute_sha256_hex(&n.name)),
            confirm_label: s("Close"),
        }
    } else {
        PropsVm::default()
    };

    let preview = if state.preview.visible
        && let Some(id) = state.preview.node_id.as_deref()
        && let Some(n) = state.nodes.iter().find(|n| n.id == id)
    {
        let nvm = node_vm(state, n, false, false);
        let text = n.content.as_deref().unwrap_or("");
        let win = logic::window_text_lines(text, 200);
        let lines: Vec<PreviewLineVm> = win
            .lines
            .iter()
            .enumerate()
            .map(|(i, l)| PreviewLineVm {
                number: s(&(i + 1).to_string()),
                text: s(l),
            })
            .collect();
        let hex_rows: Vec<HexRowVm> = if n.kind == NodeKind::Archive || nvm.is_image {
            Vec::new()
        } else {
            logic::format_hex_dump(text, 512)
                .into_iter()
                .map(|r| HexRowVm {
                    offset: s(&r.offset),
                    bytes: s(&r.hex_bytes),
                    ascii: s(&r.ascii),
                })
                .collect()
        };
        let archive_rows: Vec<ArchiveRowVm> = n
            .archive_entries
            .as_ref()
            .map(|entries| {
                entries
                    .iter()
                    .map(|e| ArchiveRowVm {
                        name: s(&e.path),
                        size_label: s(&logic::format_bytes(e.size)),
                        compressed_label: s(&logic::format_bytes(e.compressed_size)),
                        is_dir: e.is_dir,
                        depth: e.path.matches('/').count() as i32,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let kind_str = if n.kind == NodeKind::Archive {
            "archive"
        } else if nvm.is_image {
            "image"
        } else if !text.is_empty() {
            "text"
        } else {
            "other"
        };
        PreviewVm {
            visible: true,
            kind: s(kind_str),
            title: nvm.name.clone(),
            subtitle: nvm.path.clone(),
            size_label: nvm.size_label.clone(),
            type_label: nvm.type_label.clone(),
            date_label: nvm.modified_full_label.clone(),
            dimensions_label: nvm.dimensions_label.clone(),
            duration_label: nvm.duration_label.clone(),
            digest_label: s(&logic::compute_preview_digest(&n.name)),
            lines: model(lines),
            hex_rows: model(hex_rows),
            archive_count_label: s(&count_label(archive_rows.len(), "entry", "entries")),
            archive_rows: model(archive_rows),
            text_truncated: win.truncated,
            can_extract: n.kind == NodeKind::Archive,
            is_archive: n.kind == NodeKind::Archive,
            is_image: nvm.is_image,
            is_folder: n.kind == NodeKind::Dir,
            zoom: state.preview.zoom,
            rotation: state.preview.rotation as f32,
            zoom_label: s(&format!("{}%", (state.preview.zoom * 100.0).round() as i32)),
            page_label: s("1 / 1"),
            error_label: s(""),
            node: nvm,
        }
    } else {
        PreviewVm {
            zoom: 1.0,
            ..PreviewVm::default()
        }
    };

    let show_outer_topbar = !matches!(
        state.route,
        AppRoute::Home | AppRoute::Browser | AppRoute::Ferry | AppRoute::Settings
    );
    let permission = if state.permission_needed {
        PermissionVm {
            visible: true,
            title: s("Storage access needed"),
            message: s(
                "RustyFiles needs All files access to browse and preview files on this device. Nothing is changed without your action.",
            ),
            confirm_label: s("Open settings"),
            secondary_label: s("Check again"),
        }
    } else {
        PermissionVm::default()
    };
    let modal_any = state.prompt.visible
        || state.bulk.visible
        || state.conflict.visible
        || state.picker.visible
        || state.compress.visible
        || properties.visible
        || permission.visible;

    AppVm {
        route: s(state.route.as_str()),
        title: s(match state.route {
            AppRoute::Home => "Home",
            AppRoute::Favorites => "Favorites",
            AppRoute::Browser => "Files",
            AppRoute::Trash => "Trash",
            AppRoute::Recent => "Recent",
            AppRoute::Archives => "Archives",
            AppRoute::Large => "Big files",
            AppRoute::Search => "Search",
            AppRoute::Operations => "Operations",
            AppRoute::Ferry => "Ferry",
            AppRoute::Remote => "Remote",
            AppRoute::Settings => "Settings",
        }),
        show_outer_topbar,
        dark,
        dynamic: state.settings.dynamic_color,
        sidebar_locations: model(sidebar_locations),
        sidebar_pinned: model(sidebar_pinned),
        storage_percent: pct,
        storage_label: s(&storage_used_label),
        storage_side_title: s("Internal storage"),
        pending_transfers,
        remote_enabled: state.settings.remote_enabled,
        home,
        favorites: FavoritesVm {
            count_label: s(&format!("{} pinned", fav_items.len())),
            empty: fav_items.is_empty(),
            items: model(fav_items),
        },
        bigfiles: BigFilesVm {
            thresholds: model(vec![
                ThresholdVm {
                    id: s("10mb"),
                    label: s("> 10 MB"),
                    detail: s("Media & packages"),
                    active: state.bigfiles_threshold_id == "10mb",
                },
                ThresholdVm {
                    id: s("100mb"),
                    label: s("> 100 MB"),
                    detail: s("Videos & installers"),
                    active: state.bigfiles_threshold_id == "100mb",
                },
                ThresholdVm {
                    id: s("500mb"),
                    label: s("> 500 MB"),
                    detail: s("Largest blobs"),
                    active: state.bigfiles_threshold_id == "500mb",
                },
            ]),
            count_label: s(&count_label(big_count, "file", "files")),
            total_label: s(&logic::format_bytes(big_total)),
            summary_title: s(&format!(
                "{} large {}",
                big_count,
                plural(big_count, "file", "files")
            )),
            summary_detail: s(&format!(
                "Reclaimable space: {}",
                logic::format_bytes(big_total)
            )),
            empty: big_vms.is_empty(),
            files: model(big_vms),
        },
        search: SearchVm {
            query: s(&state.search_query),
            filter: s(state.search_filter.as_str()),
            filters: model(vec![
                opt("all", "All", state.search_filter == SearchFilter::All),
                opt(
                    "folder",
                    "Folders",
                    state.search_filter == SearchFilter::Folder,
                ),
                opt(
                    "image",
                    "Images",
                    state.search_filter == SearchFilter::Image,
                ),
                opt(
                    "document",
                    "Docs",
                    state.search_filter == SearchFilter::Document,
                ),
                opt("code", "Code", state.search_filter == SearchFilter::Code),
                opt(
                    "archive",
                    "Archives",
                    state.search_filter == SearchFilter::Archive,
                ),
                opt("media", "Media", state.search_filter == SearchFilter::Media),
            ]),
            indexed_label: s(&indexed_label),
            result_count_label: s(&count_label(search_vms.len(), "result", "results")),
            empty: search_vms.is_empty(),
            has_query: !state.search_query.trim().is_empty(),
            hint_label: s("Type a filename, extension, or folder name."),
            empty_label: s(&search_empty_label),
            results: model(search_vms),
        },
        trash: TrashVm {
            count_label: s(&count_label(trash_vms.len(), "item", "items")),
            selected_count: state.trash_selected_ids.len() as i32,
            selected_label: s(&format!("{} selected", state.trash_selected_ids.len())),
            total_label: s(&logic::format_bytes(trash_total)),
            retention_label: s(&format!(
                "Auto-deleted after {} days",
                state.settings.trash_retention_days
            )),
            empty: trash_vms.is_empty(),
            items: model(trash_vms),
        },
        archives: ArchivesVm {
            count_label: s(&count_label(archive_vms.len(), "archive", "archives")),
            empty: archive_vms.is_empty(),
            items: model(archive_vms),
        },
        recent: RecentVm {
            count_label: s(&format!("{} recent", recent_items.len())),
            empty: recent_items.is_empty(),
            items: model(recent_items),
        },
        browser,
        inspector,
        operations,
        ferry,
        remote,
        settings,
        snackbar: SnackbarVm {
            visible: state.snackbar.visible,
            message: s(&state.snackbar.message),
            action_label: s(&state.snackbar.action_label),
            has_action: state.snackbar.undoable,
        },
        prompt: PromptVm {
            visible: state.prompt.visible,
            kind: s(match state.prompt.kind {
                PromptKind::NewFolder => "new-folder",
                PromptKind::Rename => "rename",
            }),
            title: s(&state.prompt.title),
            message: s(&state.prompt.message),
            value: s(&state.prompt.value),
            placeholder: s(&state.prompt.placeholder),
            confirm_label: s(&state.prompt.confirm_label),
            error: s(state.prompt.error.as_deref().unwrap_or("")),
        },
        bulk,
        conflict: ConflictVm {
            visible: state.conflict.visible,
            title: s("File conflict"),
            message: s("An item with this name already exists at the destination."),
            source_name: s(state
                .conflict
                .conflict
                .as_ref()
                .map_or("", |c| c.source_name.as_str())),
            existing_name: s(state
                .conflict
                .conflict
                .as_ref()
                .map_or("", |c| c.existing_name.as_str())),
            policy: s(state.conflict.policy.as_str()),
            policy_options: model(vec![
                opt(
                    "replace",
                    "Replace",
                    state.conflict.policy == ConflictPolicy::Replace,
                ),
                opt(
                    "keep_both",
                    "Keep both",
                    state.conflict.policy == ConflictPolicy::KeepBoth,
                ),
                opt(
                    "skip",
                    "Skip",
                    state.conflict.policy == ConflictPolicy::Skip,
                ),
            ]),
            count: state
                .conflict
                .conflict
                .as_ref()
                .map_or(1, |c| c.remaining_count as i32),
            confirm_label: s("Continue"),
            apply_to_all: state.conflict.apply_to_all,
        },
        picker: PickerVm {
            visible: state.picker.visible,
            title: s(if state.picker.mode == TransferMode::Copy {
                "Copy to..."
            } else {
                "Move to..."
            }),
            message: s("Choose a destination folder."),
            selected_id: s(&state.picker.selected_id),
            selected_path: s(&state.display_path_of(Some(&state.picker.selected_id))),
            options: model(folder_options),
            confirm_label: s(if state.picker.mode == TransferMode::Copy {
                "Copy here"
            } else {
                "Move here"
            }),
        },
        compress: CompressVm {
            visible: state.compress.visible,
            title: s("Create archive"),
            name: s(&state.compress.name),
            format: s(state.compress.format.as_str()),
            format_options: model(vec![
                opt("zip", "ZIP", state.compress.format == ArchiveFormat::Zip),
                opt(
                    "tar.gz",
                    "TAR.GZ",
                    state.compress.format == ArchiveFormat::TarGz,
                ),
                opt("7z", "7Z", state.compress.format == ArchiveFormat::SevenZ),
            ]),
            item_count_label: s(&format!(
                "{} items selected",
                state.compress.source_ids.len()
            )),
            confirm_label: s("Compress"),
            error: s(state.compress.error.as_deref().unwrap_or("")),
            message: s("Archive will be created in the current folder."),
        },
        properties,
        preview,
        permission,
        modal_any,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_initial_app_vm_without_panicking() {
        let state = AppState::seeded();
        let vm = build_app_vm(&state);
        assert_eq!(vm.route.as_str(), "home");
        assert!(vm.dark);
    }

    #[test]
    fn count_label_pluralizes_one_and_many() {
        assert_eq!(count_label(1, "item", "items"), "1 item");
        assert_eq!(count_label(2, "item", "items"), "2 items");
        assert_eq!(plural(1, "file", "files"), "file");
        assert_eq!(plural(2, "file", "files"), "files");
    }

    #[test]
    fn theme_dark_mapping_has_light_system_fallback() {
        let mut state = AppState::seeded();
        state.settings.theme = ThemeMode::Light;
        assert!(!is_dark(&state));
        state.settings.theme = ThemeMode::Dark;
        assert!(is_dark(&state));
        state.settings.theme = ThemeMode::System;
        assert!(!is_dark(&state));
    }

    #[test]
    fn real_search_vm_filters_worker_results_and_reports_status() {
        use slint::Model as _;
        use std::path::{Path, PathBuf};

        let root = Path::new("/storage/emulated/0");
        let mut state = AppState::real(PathBuf::from(root), true);
        state.pending_list_ids.clear();
        state.pending_stats = false;
        state.dispatch("navigate", "search", "", false);
        state.dispatch("search-set-query", "report", "", false);
        let vm = build_app_vm(&state);
        assert_eq!(
            vm.search.indexed_label.as_str(),
            "Searching internal storage…"
        );
        assert_eq!(vm.search.empty_label.as_str(), "Searching…");
        assert!(vm.search.empty);

        for _ in 0..crate::search::SEARCH_DEBOUNCE_TICKS {
            state.tick_real_search();
        }
        let pending = state.take_ready_real_search().unwrap();
        assert!(state.accept_real_search_tag(&pending.tag));
        let make_entry = |name: &str, rel: &str, is_dir: bool| rfa_app::RealEntry {
            name: name.to_string(),
            path: root.join(rel),
            is_dir,
            size: 10,
            modified_ms: 1_700_000_000_000,
            mime: None,
            hidden: false,
        };
        let result = rfa_app::RealSearch {
            root: PathBuf::from(root),
            query: "report".into(),
            entries: vec![
                make_entry("Reports", "Docs/Reports", true),
                make_entry("report.pdf", "Docs/report.pdf", false),
                make_entry("report.png", "Docs/report.png", false),
            ],
            visited: 25,
            truncated: true,
            cancelled: false,
        };
        assert!(state.apply_real_search(result));
        let vm = build_app_vm(&state);
        assert_eq!(vm.search.results.row_count(), 3);
        assert_eq!(
            vm.search.indexed_label.as_str(),
            "Showing first 3 results — search limit reached"
        );

        state.dispatch("search-set-filter", "image", "", false);
        let vm = build_app_vm(&state);
        assert_eq!(vm.search.results.row_count(), 1);
        assert_eq!(
            vm.search.results.row_data(0).unwrap().name.as_str(),
            "report.png"
        );
        assert_eq!(vm.search.result_count_label.as_str(), "1 result");

        state.dispatch("search-set-filter", "code", "", false);
        let vm = build_app_vm(&state);
        assert!(vm.search.empty);
        assert_eq!(
            vm.search.empty_label.as_str(),
            "No matching files for this filter"
        );

        let mut cancelled = rfa_app::RealSearch {
            root: PathBuf::from(root),
            query: "report".into(),
            entries: vec![make_entry("report.pdf", "Docs/report.pdf", false)],
            visited: 7,
            truncated: false,
            cancelled: true,
        };
        state.dispatch("search-set-filter", "all", "", false);
        assert!(state.apply_real_search(cancelled.clone()));
        let vm = build_app_vm(&state);
        assert!(
            vm.search
                .indexed_label
                .as_str()
                .starts_with("Search cancelled")
        );
        cancelled.cancelled = false;
        cancelled.entries.clear();
        assert!(state.apply_real_search(cancelled));
        let vm = build_app_vm(&state);
        assert_eq!(vm.search.indexed_label.as_str(), "Searched 7 items");
        assert_eq!(vm.search.empty_label.as_str(), "No matching files");
    }
}
