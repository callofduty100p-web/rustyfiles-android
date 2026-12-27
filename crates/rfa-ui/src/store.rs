//! Stateful application store and action dispatcher for RustyFiles Pro (`rfa-ui`).

use crate::logic;
use crate::model::*;
use crate::ops;
use crate::seed;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptKind {
    NewFolder,
    Rename,
}

#[derive(Clone, Debug)]
pub struct PromptState {
    pub visible: bool,
    pub kind: PromptKind,
    pub target_id: String,
    pub title: String,
    pub message: String,
    pub value: String,
    pub placeholder: String,
    pub confirm_label: String,
    pub error: Option<String>,
}

impl Default for PromptState {
    fn default() -> Self {
        Self {
            visible: false,
            kind: PromptKind::NewFolder,
            target_id: String::new(),
            title: String::new(),
            message: String::new(),
            value: String::new(),
            placeholder: String::new(),
            confirm_label: "Confirm".to_string(),
            error: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct BulkModalState {
    pub visible: bool,
    pub target_ids: Vec<String>,
    pub options: BulkRenameOptions,
    pub template: String,
    pub start_number_text: String,
    pub padding_text: String,
}

#[derive(Clone, Debug)]
pub struct ConflictModalState {
    pub visible: bool,
    pub conflict: Option<PendingConflict>,
    pub source_ids: Vec<String>,
    pub policy: ConflictPolicy,
    pub apply_to_all: bool,
}

impl Default for ConflictModalState {
    fn default() -> Self {
        Self {
            visible: false,
            conflict: None,
            source_ids: Vec::new(),
            policy: ConflictPolicy::Replace,
            apply_to_all: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PickerModalState {
    pub visible: bool,
    pub mode: TransferMode,
    pub source_ids: Vec<String>,
    pub selected_id: String,
}

impl Default for PickerModalState {
    fn default() -> Self {
        Self {
            visible: false,
            mode: TransferMode::Copy,
            source_ids: Vec::new(),
            selected_id: ROOT_INTERNAL_ID.to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct CompressModalState {
    pub visible: bool,
    pub source_ids: Vec<String>,
    pub target_parent_id: String,
    pub name: String,
    pub format: ArchiveFormat,
    pub error: Option<String>,
}

impl Default for CompressModalState {
    fn default() -> Self {
        Self {
            visible: false,
            source_ids: Vec::new(),
            target_parent_id: ROOT_INTERNAL_ID.to_string(),
            name: "archive.zip".to_string(),
            format: ArchiveFormat::Zip,
            error: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct PreviewState {
    pub visible: bool,
    pub node_id: Option<String>,
    pub zoom: f32,
    pub rotation: i32,
    /// Ordered sibling file IDs captured when the preview was opened, so
    /// previous/next stay within the originating list (Search/Recent/Favorites
    /// instead of the active browser pane).
    pub context_ids: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct SnackbarState {
    pub visible: bool,
    pub message: String,
    pub action_label: String,
    pub undoable: bool,
}

/// Complete mutable UI state backing `AppVm`.
#[derive(Clone, Debug)]
pub struct AppState {
    pub route: AppRoute,
    pub nodes: Vec<FsNode>,
    pub pinned_ids: Vec<String>,
    pub settings: AppSettings,
    pub tabs: Vec<TabState>,
    pub active_tab_id: String,
    pub primary_pane: PaneState,
    pub secondary_pane: PaneState,
    pub active_pane: u8,
    pub dual_pane: bool,
    pub view_mode: ViewMode,
    pub sort_field: SortField,
    pub sort_dir: SortDir,
    pub inspector_open: bool,
    pub focused_node_id: Option<String>,
    pub checksum_value: Option<String>,
    pub trash_selected_ids: Vec<String>,
    pub search_query: String,
    pub search_filter: SearchFilter,
    pub bigfiles_threshold_id: String,
    pub jobs: Vec<JobEntry>,
    pub undo_stack: Vec<JournalEntry>,
    pub redo_stack: Vec<JournalEntry>,
    pub peers: Vec<FerryPeer>,
    pub selected_peer_id: Option<String>,
    pub pairing_peer_id: Option<String>,
    pub incoming_transfers: Vec<IncomingTransfer>,
    pub ferry_queued_ids: Vec<String>,
    pub remotes: Vec<RemoteConnection>,
    pub snackbar: SnackbarState,
    pub prompt: PromptState,
    pub bulk: BulkModalState,
    pub conflict: ConflictModalState,
    pub picker: PickerModalState,
    pub compress: CompressModalState,
    pub properties_node_id: Option<String>,
    pub preview: PreviewState,
    pub tick_ms: i64,
    /// Real-storage mode: shared-storage root (`/storage/emulated/0` on Android).
    /// `None` means the deterministic seeded demo used by desktop/tests.
    pub real_root: Option<std::path::PathBuf>,
    /// Maps real UI node IDs (see `real_mode::path_id`) to filesystem paths.
    pub real_paths: std::collections::HashMap<String, std::path::PathBuf>,
    /// True while the Android "All files access" permission gate is shown.
    pub permission_needed: bool,
    /// Real filesystem capacity/free/available bytes (from `statvfs`).
    pub storage_stats: Option<rfa_app::StorageStats>,
    /// Directory node IDs whose children still need a real listing request.
    pub pending_list_ids: Vec<String>,
    /// Preview node IDs waiting for a real file read.
    pub pending_preview_ids: Vec<String>,
    /// Whether a real volume-stats request is outstanding.
    pub pending_stats: bool,
    /// Worker-backed real-storage search state (see `crate::search`).
    pub real_search: crate::search::RealSearchState,
}

impl Default for AppState {
    fn default() -> Self {
        Self::seeded()
    }
}

impl AppState {
    pub fn seeded() -> Self {
        let nodes = seed::initial_nodes();
        let settings = seed::default_settings();
        let tabs = seed::initial_tabs();
        let active_tab_id = tabs.first().map_or_else(String::new, |t| t.id.clone());
        let mut primary_pane = ops::make_pane(ROOT_INTERNAL_ID);
        primary_pane.history = vec![(ROOT_INTERNAL_ID.to_string(), String::new())];
        let mut secondary_pane = ops::make_pane("dir:download");
        secondary_pane.history = vec![("dir:download".to_string(), String::new())];

        Self {
            route: AppRoute::Home,
            nodes,
            pinned_ids: seed::initial_pinned_ids(),
            sort_field: settings.default_sort,
            sort_dir: settings.default_sort_dir,
            settings,
            tabs,
            active_tab_id,
            primary_pane,
            secondary_pane,
            active_pane: 0,
            dual_pane: false,
            view_mode: ViewMode::List,
            inspector_open: true,
            focused_node_id: None,
            checksum_value: None,
            trash_selected_ids: Vec::new(),
            search_query: String::new(),
            search_filter: SearchFilter::All,
            bigfiles_threshold_id: "100mb".to_string(),
            jobs: seed::initial_jobs(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            peers: seed::initial_ferry_peers(),
            selected_peer_id: None,
            pairing_peer_id: None,
            incoming_transfers: seed::initial_incoming_transfers(),
            ferry_queued_ids: Vec::new(),
            remotes: seed::initial_remotes(),
            snackbar: SnackbarState::default(),
            prompt: PromptState::default(),
            bulk: BulkModalState::default(),
            conflict: ConflictModalState::default(),
            picker: PickerModalState::default(),
            compress: CompressModalState::default(),
            properties_node_id: None,
            preview: PreviewState {
                visible: false,
                node_id: None,
                zoom: 1.0,
                rotation: 0,
                context_ids: Vec::new(),
            },
            tick_ms: seed::NOW_MS,
            real_root: None,
            real_paths: std::collections::HashMap::new(),
            permission_needed: false,
            storage_stats: None,
            pending_list_ids: Vec::new(),
            pending_preview_ids: Vec::new(),
            pending_stats: false,
            real_search: crate::search::RealSearchState::default(),
        }
    }

    fn next_ms(&mut self) -> i64 {
        self.tick_ms = self.tick_ms.saturating_add(1000);
        self.tick_ms
    }

    pub fn active_pane_mut(&mut self) -> &mut PaneState {
        if self.active_pane == 1 && self.dual_pane {
            &mut self.secondary_pane
        } else {
            &mut self.primary_pane
        }
    }

    pub fn active_pane_ref(&self) -> &PaneState {
        if self.active_pane == 1 && self.dual_pane {
            &self.secondary_pane
        } else {
            &self.primary_pane
        }
    }

    fn pane_ref(&self, pane_id: &str) -> &PaneState {
        if pane_id == "secondary" {
            &self.secondary_pane
        } else {
            &self.primary_pane
        }
    }

    fn pane_mut(&mut self, pane_id: &str) -> &mut PaneState {
        if pane_id == "secondary" {
            &mut self.secondary_pane
        } else {
            &mut self.primary_pane
        }
    }

    pub(crate) fn show_snack(&mut self, message: impl Into<String>, undoable: bool) {
        self.snackbar = SnackbarState {
            visible: true,
            message: message.into(),
            action_label: if undoable {
                "Undo".into()
            } else {
                String::new()
            },
            undoable,
        };
    }

    fn push_journal(&mut self, entry: JournalEntry) {
        self.undo_stack.push(entry);
        self.redo_stack.clear();
    }

    fn navigate_pane(&mut self, pane_id: &str, location_id: &str, archive_sub: &str) {
        let pane = self.pane_mut(pane_id);
        let next = (location_id.to_string(), archive_sub.to_string());
        if pane.history.get(pane.history_index) != Some(&next) {
            pane.history.truncate(pane.history_index + 1);
            pane.history.push(next);
            pane.history_index = pane.history.len().saturating_sub(1);
        }
        pane.location_id = location_id.to_string();
        pane.archive_sub_path = archive_sub.to_string();
        pane.selected_ids.clear();
        if pane_id == "primary"
            && let Some(tab) = self.tabs.iter_mut().find(|t| t.id == self.active_tab_id)
        {
            tab.location_id = location_id.to_string();
            tab.archive_sub_path = archive_sub.to_string();
            if let Some(n) = self.nodes.iter().find(|n| n.id == location_id) {
                tab.label = n.name.clone();
            }
        }
        if self.is_real() && !self.permission_needed {
            self.queue_real_listing(location_id);
        }
        self.prune_real_cache();
    }

    /// Queues a real listing for `dir_id` unless one is already pending.
    fn queue_real_listing(&mut self, dir_id: &str) {
        if self.real_paths.contains_key(dir_id)
            && !self.pending_list_ids.iter().any(|id| id == dir_id)
        {
            self.pending_list_ids.push(dir_id.to_string());
        }
    }

    fn real_snack(&mut self, message: impl Into<String>) {
        self.snackbar = SnackbarState {
            visible: true,
            message: message.into(),
            action_label: String::new(),
            undoable: false,
        };
    }

    fn parse_route(s: &str) -> Option<AppRoute> {
        match s {
            "" | "home" => Some(AppRoute::Home),
            "favorites" => Some(AppRoute::Favorites),
            "browser" => Some(AppRoute::Browser),
            "trash" => Some(AppRoute::Trash),
            "recent" => Some(AppRoute::Recent),
            "archives" => Some(AppRoute::Archives),
            "large" | "big-files" | "bigfiles" => Some(AppRoute::Large),
            "search" => Some(AppRoute::Search),
            "operations" => Some(AppRoute::Operations),
            "ferry" => Some(AppRoute::Ferry),
            "remote" => Some(AppRoute::Remote),
            "settings" => Some(AppRoute::Settings),
            _ => None,
        }
    }

    /// Dispatch a UI action emitted by `AppActions.action(name, arg, arg2, flag)`.
    pub fn dispatch(&mut self, name: &str, arg: &str, arg2: &str, flag: bool) {
        let prev_route = self.route;
        if self.is_real() && !self.handle_real_action(name, arg, arg2, flag) {
            self.finish_dispatch(prev_route);
            return;
        }
        match name {
            "navigate" => {
                if let Some(route) = Self::parse_route(arg) {
                    self.route = route;
                    if route == AppRoute::Browser && !arg2.is_empty() {
                        self.navigate_pane("primary", arg2, "");
                    }
                } else if !arg2.is_empty() {
                    self.route = AppRoute::Browser;
                    self.navigate_pane("primary", arg2, "");
                }
            }
            "open" => self.handle_open(arg),
            "preview" => self.open_preview(arg),
            "open-search" => self.route = AppRoute::Search,
            "toggle-favorite" => {
                ops::toggle_pinned(&mut self.pinned_ids, arg);
            }

            // Browser actions
            "browser-back" => {
                let pane_id = if arg.is_empty() { "primary" } else { arg };
                let target = {
                    let p = self.pane_mut(pane_id);
                    if p.history_index > 0 {
                        p.history_index -= 1;
                        p.history.get(p.history_index).cloned()
                    } else {
                        None
                    }
                };
                if let Some((loc, sub)) = target {
                    let p = self.pane_mut(pane_id);
                    p.location_id = loc;
                    p.archive_sub_path = sub;
                    p.selected_ids.clear();
                }
            }
            "browser-forward" => {
                let pane_id = if arg.is_empty() { "primary" } else { arg };
                let target = {
                    let p = self.pane_mut(pane_id);
                    if p.history_index + 1 < p.history.len() {
                        p.history_index += 1;
                        p.history.get(p.history_index).cloned()
                    } else {
                        None
                    }
                };
                if let Some((loc, sub)) = target {
                    let p = self.pane_mut(pane_id);
                    p.location_id = loc;
                    p.archive_sub_path = sub;
                    p.selected_ids.clear();
                }
            }
            "browser-up" => {
                let pane_id = if arg.is_empty() { "primary" } else { arg };
                let (loc, sub) = {
                    let p = self.pane_ref(pane_id);
                    (p.location_id.clone(), p.archive_sub_path.clone())
                };
                if !sub.is_empty() {
                    let next_sub = sub
                        .rsplit_once('/')
                        .map_or_else(String::new, |(parent, _)| parent.to_string());
                    self.navigate_pane(pane_id, &loc, &next_sub);
                } else if let Some(parent) = self
                    .nodes
                    .iter()
                    .find(|n| n.id == loc)
                    .and_then(|n| n.parent_id.clone())
                {
                    self.navigate_pane(pane_id, &parent, "");
                }
            }
            "browser-crumb" => {
                let pane_id = if arg2.is_empty() { "primary" } else { arg2 };
                if let Some(sub) = arg.strip_prefix("archive:") {
                    let loc = self.pane_ref(pane_id).location_id.clone();
                    self.navigate_pane(pane_id, &loc, sub);
                } else {
                    self.navigate_pane(pane_id, arg, "");
                }
            }
            "browser-tab" => {
                if let Some(tab) = self.tabs.iter().find(|t| t.id == arg).cloned() {
                    self.active_tab_id = tab.id;
                    self.navigate_pane("primary", &tab.location_id, &tab.archive_sub_path);
                }
            }
            "browser-new-tab" => {
                let ms = self.next_ms();
                let loc = self.primary_pane.location_id.clone();
                let sub = self.primary_pane.archive_sub_path.clone();
                let label = self
                    .nodes
                    .iter()
                    .find(|n| n.id == loc)
                    .map_or_else(|| "Folder".into(), |n| n.name.clone());
                let id = format!("tab:{ms}");
                self.tabs.push(TabState {
                    id: id.clone(),
                    label,
                    location_id: loc,
                    archive_sub_path: sub,
                });
                self.active_tab_id = id;
            }
            "browser-close-tab" => {
                if self.tabs.len() > 1 {
                    self.tabs.retain(|t| t.id != arg);
                    if self.active_tab_id == arg
                        && let Some(first) = self.tabs.first().cloned()
                    {
                        self.active_tab_id = first.id;
                        self.navigate_pane("primary", &first.location_id, &first.archive_sub_path);
                    }
                }
            }
            "browser-toggle-dual" => {
                self.dual_pane = !self.dual_pane;
                if !self.dual_pane {
                    self.active_pane = 0;
                }
            }
            "browser-set-view" => {
                self.view_mode = if arg == "grid" {
                    ViewMode::Grid
                } else {
                    ViewMode::List
                };
            }
            "browser-set-sort" => {
                let new_field = match arg {
                    "size" => SortField::Size,
                    "modifiedAt" => SortField::ModifiedAt,
                    "type" => SortField::Type,
                    _ => SortField::Name,
                };
                if self.sort_field == new_field {
                    self.sort_dir = if self.sort_dir == SortDir::Asc {
                        SortDir::Desc
                    } else {
                        SortDir::Asc
                    };
                } else {
                    self.sort_field = new_field;
                    self.sort_dir = SortDir::Asc;
                }
            }
            "browser-toggle-hidden" => {
                self.settings.show_hidden = !self.settings.show_hidden;
            }
            "browser-copy-path" => {
                let pane_id = if arg.is_empty() { "primary" } else { arg };
                let path =
                    ops::get_slash_path(&self.nodes, Some(&self.pane_ref(pane_id).location_id));
                self.show_snack(format!("Copied path {path}"), false);
            }
            "browser-new-folder" => {
                let pane_id = if arg.is_empty() { "primary" } else { arg };
                let parent_id = self.pane_ref(pane_id).location_id.clone();
                self.prompt = PromptState {
                    visible: true,
                    kind: PromptKind::NewFolder,
                    target_id: parent_id,
                    title: "New folder".into(),
                    message: "Create a new folder in the current directory.".into(),
                    value: String::new(),
                    placeholder: "Folder name".into(),
                    confirm_label: "Create".into(),
                    error: None,
                };
            }
            "browser-refresh" => {
                self.show_snack("Directory refreshed", false);
            }
            "browser-extract" => {
                let pane_id = if arg.is_empty() { "primary" } else { arg };
                let loc = self.pane_ref(pane_id).location_id.clone();
                self.extract_archive_by_id(&loc);
            }

            // Selection & batch actions
            "select" => {
                if self.route == AppRoute::Trash {
                    Self::toggle_id(&mut self.trash_selected_ids, arg, true);
                } else {
                    self.focused_node_id = Some(arg.to_string());
                    self.checksum_value = None;
                    let pane = self.active_pane_mut();
                    Self::toggle_id(&mut pane.selected_ids, arg, flag);
                }
            }
            "toggle-select" => {
                let pane = self.active_pane_mut();
                Self::toggle_id(&mut pane.selected_ids, arg, true);
            }
            "clear-selection" => {
                self.active_pane_mut().selected_ids.clear();
                self.trash_selected_ids.clear();
            }
            "select-all" => {
                let pane_id = if arg == "secondary" {
                    "secondary"
                } else if arg == "primary" {
                    "primary"
                } else {
                    ""
                };
                let (pane_loc, archive_sub) = if pane_id.is_empty() {
                    let pane = self.active_pane_ref();
                    (pane.location_id.clone(), pane.archive_sub_path.clone())
                } else {
                    let pane = self.pane_ref(pane_id);
                    (pane.location_id.clone(), pane.archive_sub_path.clone())
                };
                if !archive_sub.is_empty() || pane_loc.starts_with("archive:") {
                    self.show_snack("Select all is unavailable in archives", false);
                    return;
                }
                let ids: Vec<String> = ops::list_children(
                    &self.nodes,
                    &pane_loc,
                    self.settings.show_hidden,
                    self.sort_field,
                    self.sort_dir,
                )
                .into_iter()
                .map(|n| n.id)
                .collect();
                if pane_id.is_empty() {
                    self.active_pane_mut().selected_ids = ids;
                } else {
                    self.pane_mut(pane_id).selected_ids = ids;
                }
            }
            "sel-copy" => self.open_picker(TransferMode::Copy),
            "sel-move" => self.open_picker(TransferMode::Move),
            "sel-rename" => {
                if !arg.is_empty() {
                    let ids: Vec<String> = if arg.contains('\n') {
                        arg.lines().map(str::to_string).collect()
                    } else {
                        vec![arg.to_string()]
                    };
                    self.start_rename(&ids);
                } else {
                    let ids = self.active_pane_ref().selected_ids.clone();
                    if flag && !ids.is_empty() {
                        self.bulk = BulkModalState {
                            visible: true,
                            target_ids: ids,
                            options: BulkRenameOptions::default(),
                            template: String::new(),
                            start_number_text: "1".into(),
                            padding_text: "2".into(),
                        };
                    } else {
                        self.start_rename(&ids);
                    }
                }
            }
            "sel-compress" => {
                let ids = self.active_pane_ref().selected_ids.clone();
                self.open_compress(ids);
            }
            "sel-send" => {
                let ids = self.active_pane_ref().selected_ids.clone();
                self.queue_ferry(&ids);
            }
            "sel-trash" => {
                let ids = self.active_pane_ref().selected_ids.clone();
                self.trash_ids(&ids);
            }
            "sel-extract" => {
                let ids = self.active_pane_ref().selected_ids.clone();
                if let Some(id) = ids.first() {
                    self.extract_archive_by_id(id);
                }
            }
            "sel-properties" => {
                if let Some(id) = self.active_pane_ref().selected_ids.first().cloned() {
                    self.properties_node_id = Some(id);
                }
            }
            "sel-restore" | "trash-restore-selected" => self.restore_trash_selection(),
            "sel-delete-forever" | "trash-delete-selected" => self.delete_trash_selection(),
            "trash-empty" => {
                let ids: Vec<String> = self
                    .nodes
                    .iter()
                    .filter(|n| n.backend == BackendKind::Trash)
                    .map(|n| n.id.clone())
                    .collect();
                if !ids.is_empty() {
                    self.nodes = ops::delete_permanently(&self.nodes, &ids);
                    self.trash_selected_ids.clear();
                    self.show_snack(
                        format!(
                            "Permanently deleted {}",
                            crate::vm::count_label(ids.len(), "item", "items")
                        ),
                        false,
                    );
                }
            }

            // Single-node actions
            "node-properties" => self.properties_node_id = Some(arg.to_string()),
            "node-compress" => self.open_compress(vec![arg.to_string()]),
            "node-send" => self.queue_ferry(&[arg.to_string()]),
            "node-extract" => self.extract_archive_by_id(arg),
            "node-trash" => self.trash_ids(&[arg.to_string()]),
            "node-restore" => {
                let ms = self.next_ms();
                let (next, journal, count) =
                    ops::restore_trashed_nodes(&self.nodes, &[arg.to_string()], ms);
                self.nodes = next;
                if let Some(j) = journal {
                    self.push_journal(j);
                    self.show_snack(
                        format!(
                            "Restored {}",
                            crate::vm::count_label(count, "item", "items")
                        ),
                        true,
                    );
                }
            }
            "node-delete-forever" => {
                self.nodes = ops::delete_permanently(&self.nodes, &[arg.to_string()]);
                self.trash_selected_ids.retain(|id| id != arg);
                self.show_snack("Deleted permanently", false);
            }

            // Modals
            "prompt-set" => {
                self.prompt.value = arg.to_string();
                self.prompt.error = None;
            }
            "prompt-cancel" => self.prompt.visible = false,
            "prompt-confirm" => self.confirm_prompt(),
            "bulk-set" => self.update_bulk_field(arg, arg2),
            "bulk-toggle-regex" => self.bulk.options.use_regex = flag,
            "bulk-cancel" => self.bulk.visible = false,
            "bulk-confirm" => self.confirm_bulk_rename(),
            "conflict-set-policy" => {
                self.conflict.policy = match arg {
                    "keep_both" => ConflictPolicy::KeepBoth,
                    "skip" => ConflictPolicy::Skip,
                    _ => ConflictPolicy::Replace,
                };
            }
            "conflict-apply-all" => self.conflict.apply_to_all = flag,
            "conflict-cancel" => self.conflict.visible = false,
            "conflict-confirm" => self.confirm_conflict(),
            "picker-select" => self.picker.selected_id = arg.to_string(),
            "picker-cancel" => self.picker.visible = false,
            "picker-confirm" => self.confirm_picker(),
            "compress-set" => {
                if arg == "name" {
                    self.compress.name = arg2.to_string();
                    self.compress.error = None;
                } else if arg == "format" {
                    self.compress.format = match arg2 {
                        "tar.gz" => ArchiveFormat::TarGz,
                        "7z" => ArchiveFormat::SevenZ,
                        _ => ArchiveFormat::Zip,
                    };
                }
            }
            "compress-cancel" => self.compress.visible = false,
            "compress-confirm" => self.confirm_compress(),
            "props-close" => self.properties_node_id = None,

            // Preview
            "preview-close" => self.preview.visible = false,
            "preview-zoom" => match arg {
                "in" => self.preview.zoom = (self.preview.zoom + 0.25).min(4.0),
                "out" => self.preview.zoom = (self.preview.zoom - 0.25).max(0.5),
                _ => self.preview.zoom = 1.0,
            },
            "preview-rotate" => {
                let delta = if arg == "ccw" { -90 } else { 90 };
                self.preview.rotation = (self.preview.rotation + delta).rem_euclid(360);
            }
            "preview-next" => self.step_preview(1),
            "preview-prev" => self.step_preview(-1),
            "preview-extract" => {
                if let Some(id) = self.preview.node_id.clone() {
                    self.extract_archive_by_id(&id);
                    self.preview.visible = false;
                }
            }
            "preview-open-archive" => {
                if let Some(id) = self.preview.node_id.clone() {
                    self.preview.visible = false;
                    self.route = AppRoute::Browser;
                    self.navigate_pane("primary", &id, "");
                }
            }

            // Search / BigFiles
            "search-set-query" => self.search_query = arg.to_string(),
            "search-set-filter" => {
                self.search_filter = match arg {
                    "folder" => SearchFilter::Folder,
                    "image" => SearchFilter::Image,
                    "document" => SearchFilter::Document,
                    "code" => SearchFilter::Code,
                    "archive" => SearchFilter::Archive,
                    "media" => SearchFilter::Media,
                    _ => SearchFilter::All,
                };
            }
            "bigfiles-threshold" => self.bigfiles_threshold_id = arg.to_string(),

            // Operations / Undo / Redo
            "undo" | "snackbar-action" => self.undo(),
            "redo" => self.redo(),
            "snackbar-dismiss" => self.snackbar.visible = false,
            "job-pause" => self.set_job_status(arg, JobStatus::Paused),
            "job-resume" => self.set_job_status(arg, JobStatus::Running),
            "job-cancel" => self.set_job_status(arg, JobStatus::Cancelled),
            "job-retry" => self.set_job_status(arg, JobStatus::Running),
            "job-clear-done" => {
                self.jobs
                    .retain(|j| !matches!(j.status, JobStatus::Done | JobStatus::Cancelled));
            }

            // Ferry
            "ferry-select-peer" => {
                let is_trusted = self
                    .peers
                    .iter()
                    .find(|p| p.id == arg)
                    .is_some_and(|p| p.trusted);
                self.selected_peer_id = Some(arg.to_string());
                if !is_trusted {
                    self.pairing_peer_id = Some(arg.to_string());
                }
            }
            "ferry-confirm-pair" => {
                if let Some(pid) = self.pairing_peer_id.take() {
                    let paired_name = self.peers.iter_mut().find(|p| p.id == pid).map(|peer| {
                        peer.trusted = true;
                        peer.name.clone()
                    });
                    if let Some(name) = paired_name {
                        self.show_snack(format!("Paired with {}", name), false);
                    }
                }
            }
            "ferry-cancel-pair" => self.pairing_peer_id = None,
            "ferry-send" => {
                let count = self.ferry_queued_ids.len().max(1);
                // Empty arg (phone send button) targets the selected peer, then
                // the first known peer; never index an empty peer list in Slint.
                let target_id = if arg.is_empty() {
                    self.selected_peer_id
                        .clone()
                        .or_else(|| self.peers.first().map(|p| p.id.clone()))
                } else {
                    Some(arg.to_string())
                };
                let peer_name = target_id
                    .as_deref()
                    .and_then(|id| self.peers.iter().find(|p| p.id == id))
                    .map_or_else(|| "peer".into(), |p| p.name.clone());
                let ms = self.next_ms();
                self.jobs.insert(
                    0,
                    JobEntry {
                        id: format!("job:ferry:{ms}"),
                        kind: JobKind::Ferry,
                        label: format!(
                            "Sending {} to {peer_name}",
                            crate::vm::count_label(count, "item", "items")
                        ),
                        detail: "Nearby Wi-Fi transfer".into(),
                        status: JobStatus::Done,
                        progress: 100,
                        bytes_done: 1024,
                        bytes_total: 1024,
                        item_count: count as u32,
                        created_at: ms,
                        error_message: None,
                    },
                );
                self.ferry_queued_ids.clear();
                self.show_snack(format!("Sent to {peer_name}"), false);
            }
            "ferry-accept" => {
                logic::update_incoming_transfer(&mut self.incoming_transfers, arg, "done", 100);
                self.show_snack("Transfer accepted", false);
            }
            "ferry-decline" => {
                logic::update_incoming_transfer(&mut self.incoming_transfers, arg, "declined", 0);
                self.show_snack("Transfer declined", false);
            }
            "ferry-set-visibility" => {
                self.settings.ferry_visibility = match arg {
                    "off" => FerryVisibility::Off,
                    "everyone" => FerryVisibility::Everyone,
                    _ => FerryVisibility::Trusted,
                };
            }
            "ferry-clear-queued" => self.ferry_queued_ids.clear(),
            "ferry-remove-queued" => self.ferry_queued_ids.retain(|id| id != arg),

            // Remote
            "remote-toggle" => self.settings.remote_enabled = flag,
            "remote-add" => {
                let ms = self.next_ms();
                self.remotes.push(RemoteConnection {
                    id: format!("rem:{ms}"),
                    label: "New SFTP Host".into(),
                    protocol: RemoteProtocol::Sftp,
                    host: "files.local".into(),
                    port: 22,
                    username: "user".into(),
                    auth_method: AuthMethod::Key,
                    credential_stored_in_keystore: true,
                    connected: false,
                    root_node_id: ROOT_INTERNAL_ID.into(),
                    last_connected_at: None,
                });
            }
            "remote-connect" => {
                let ms = self.next_ms();
                if let Some(r) = self.remotes.iter_mut().find(|r| r.id == arg) {
                    r.connected = true;
                    r.last_connected_at = Some(ms);
                }
            }
            "remote-disconnect" => {
                if let Some(r) = self.remotes.iter_mut().find(|r| r.id == arg) {
                    r.connected = false;
                }
            }
            "remote-browse" => {
                if let Some(r) = self.remotes.iter().find(|r| r.id == arg).cloned() {
                    self.route = AppRoute::Browser;
                    self.navigate_pane("primary", &r.root_node_id, "");
                }
            }
            "remote-remove" => self.remotes.retain(|r| r.id != arg),

            // Settings
            "setting-toggle" => match arg {
                "dynamicColor" => self.settings.dynamic_color = !self.settings.dynamic_color,
                "showHidden" => self.settings.show_hidden = !self.settings.show_hidden,
                "thumbnails" => {
                    self.settings.thumbnails_enabled = !self.settings.thumbnails_enabled
                }
                "nameIndex" => self.settings.name_index_enabled = !self.settings.name_index_enabled,
                "remoteEnabled" => self.settings.remote_enabled = !self.settings.remote_enabled,
                _ => {}
            },
            "setting-set" => match arg {
                "theme" => {
                    self.settings.theme = match arg2 {
                        "light" => ThemeMode::Light,
                        "system" => ThemeMode::System,
                        _ => ThemeMode::Dark,
                    };
                }
                "density" => {
                    self.settings.density = if arg2 == "compact" {
                        Density::Compact
                    } else {
                        Density::Standard
                    };
                }
                "defaultSort" => {
                    self.settings.default_sort = match arg2 {
                        "size" => SortField::Size,
                        "modifiedAt" => SortField::ModifiedAt,
                        "type" => SortField::Type,
                        _ => SortField::Name,
                    };
                    self.sort_field = self.settings.default_sort;
                }
                "cacheBudget" => {
                    if let Ok(mb) = arg2.parse::<u32>() {
                        self.settings.cache_budget_mb = mb;
                    }
                }
                "trashRetention" => {
                    if let Ok(days) = arg2.parse::<u32>() {
                        self.settings.trash_retention_days = days;
                    }
                }
                "ferryVisibility" => {
                    self.settings.ferry_visibility = match arg2 {
                        "off" => FerryVisibility::Off,
                        "everyone" => FerryVisibility::Everyone,
                        _ => FerryVisibility::Trusted,
                    };
                }
                _ => {}
            },

            // Inspector
            "inspector-close" => self.inspector_open = false,
            "inspector-checksum" => {
                if let Some(id) = &self.focused_node_id
                    && let Some(node) = self.nodes.iter().find(|n| &n.id == id)
                {
                    let input = format!("{}:{}:{}", node.name, node.size, node.modified_at);
                    self.checksum_value = Some(logic::compute_sha256_hex(&input));
                }
            }
            "inspector-open" => self.handle_open(arg),
            "inspector-send" => self.queue_ferry(&[arg.to_string()]),
            _ => {}
        }
        self.finish_dispatch(prev_route);
    }

    /// Real-mode search lifecycle hook after a dispatched action: route
    /// changes cancel/clear the search when leaving Search and start a new
    /// debounced search when entering it with a retained query.
    fn finish_dispatch(&mut self, prev_route: AppRoute) {
        if self.is_real() && self.route != prev_route {
            self.on_real_search_context_changed();
        }
    }

    /// Real-storage mode handling. Returns `true` when the action should fall
    /// through to the normal (non-mutating) dispatch, `false` when it was fully
    /// handled or intentionally blocked here.
    fn handle_real_action(&mut self, name: &str, arg: &str, arg2: &str, _flag: bool) -> bool {
        match name {
            "permission-request" => {
                #[cfg(target_os = "android")]
                rfa_android::open_all_files_settings();
                #[cfg(not(target_os = "android"))]
                self.grant_real_access();
                return false;
            }
            "permission-recheck" => {
                #[cfg(target_os = "android")]
                {
                    if rfa_android::all_files_access() {
                        self.grant_real_access();
                    } else {
                        self.real_snack(
                            "All files access is still off. Enable it for RustyFiles in Settings.",
                        );
                    }
                }
                #[cfg(not(target_os = "android"))]
                self.grant_real_access();
                return false;
            }
            "navigate" => {
                if self.permission_needed {
                    return false;
                }
                if let Some(route) = Self::parse_route(arg) {
                    self.route = route;
                    if route == AppRoute::Home && !self.pending_stats {
                        self.pending_stats = true;
                    }
                    if route == AppRoute::Browser {
                        let target = if arg2.is_empty() {
                            self.primary_pane.location_id.clone()
                        } else {
                            arg2.to_string()
                        };
                        self.navigate_pane("primary", &target, "");
                    }
                } else if !arg2.is_empty() {
                    self.route = AppRoute::Browser;
                    self.navigate_pane("primary", arg2, "");
                }
                return false;
            }
            "open" | "inspector-open" => {
                // Real navigation is absolute-path based; let the shared handler
                // run, then queue listings/previews (see `handle_open_real`).
                self.handle_open_real(arg);
                return false;
            }
            "preview" => {
                self.open_preview_real(arg);
                return false;
            }
            "browser-back" | "browser-forward" | "browser-up" | "browser-crumb" => {
                if self.permission_needed {
                    return false;
                }
                // Run the shared history logic, then queue a listing for the new location.
                self.dispatch_pane_history(name, arg, arg2);
                let loc = self.primary_pane.location_id.clone();
                if self.route == AppRoute::Browser {
                    self.queue_real_listing(&loc);
                }
                return false;
            }
            "browser-refresh" => {
                if !self.permission_needed {
                    let loc = self.primary_pane.location_id.clone();
                    if self.real_paths.contains_key(&loc)
                        && !self.pending_list_ids.iter().any(|id| id == &loc)
                    {
                        self.pending_list_ids.push(loc);
                    }
                    if !self.pending_stats {
                        self.pending_stats = true;
                    }
                    self.real_snack("Refreshing folder...");
                }
                return false;
            }
            "browser-copy-path" => {
                let path = self.display_path_of(Some(&self.primary_pane.location_id));
                self.real_snack(format!("Path: {path}"));
                return false;
            }
            "toggle-favorite" => {
                // Pinned real paths live in the node cache; allow toggling.
                ops::toggle_pinned(&mut self.pinned_ids, arg);
                return false;
            }
            "search-set-query" => {
                let next = arg.to_string();
                if next != self.search_query {
                    self.search_query = next;
                    self.on_real_search_query_changed();
                }
                return false;
            }
            _ => {}
        }
        if Self::is_mutating_action(name) {
            self.real_snack(
                "Read-only in this build: file changes are disabled to protect your files.",
            );
            return false;
        }
        true
    }

    /// Shared pane history dispatch (back/forward/up/crumb) for real mode,
    /// running the same demo handlers without their demo-only side effects.
    fn dispatch_pane_history(&mut self, name: &str, arg: &str, arg2: &str) {
        let pane_id = if name == "browser-crumb" {
            if arg2.is_empty() { "primary" } else { arg2 }
        } else if arg.is_empty() {
            "primary"
        } else {
            arg
        };
        match name {
            "browser-back" => {
                let target = {
                    let p = self.pane_mut(pane_id);
                    if p.history_index > 0 {
                        p.history_index -= 1;
                        p.history.get(p.history_index).cloned()
                    } else {
                        None
                    }
                };
                if let Some((loc, sub)) = target {
                    let p = self.pane_mut(pane_id);
                    p.location_id = loc;
                    p.archive_sub_path = sub;
                    p.selected_ids.clear();
                }
            }
            "browser-forward" => {
                let target = {
                    let p = self.pane_mut(pane_id);
                    if p.history_index + 1 < p.history.len() {
                        p.history_index += 1;
                        p.history.get(p.history_index).cloned()
                    } else {
                        None
                    }
                };
                if let Some((loc, sub)) = target {
                    let p = self.pane_mut(pane_id);
                    p.location_id = loc;
                    p.archive_sub_path = sub;
                    p.selected_ids.clear();
                }
            }
            "browser-up" => {
                let loc = self.pane_ref(pane_id).location_id.clone();
                if let Some(parent) = self
                    .nodes
                    .iter()
                    .find(|n| n.id == loc)
                    .and_then(|n| n.parent_id.clone())
                {
                    self.navigate_pane(pane_id, &parent, "");
                } else if let Some(root) = self.real_root.clone()
                    && self.real_paths.get(&loc).is_some_and(|p| p == &root)
                {
                    // Already at the storage root.
                }
            }
            "browser-crumb" if !arg.starts_with("archive:") => {
                self.navigate_pane(pane_id, arg, "");
            }
            _ => {}
        }
    }

    fn handle_open_real(&mut self, node_id: &str) {
        if self.permission_needed {
            return;
        }
        let Some(node) = self.nodes.iter().find(|n| n.id == node_id).cloned() else {
            return;
        };
        if node.kind == NodeKind::Dir {
            self.route = AppRoute::Browser;
            self.navigate_pane("primary", &node.id, "");
        } else {
            self.open_preview_real(&node.id);
        }
    }

    fn open_preview_real(&mut self, node_id: &str) {
        if node_id.is_empty() || self.permission_needed {
            return;
        }
        let Some(node) = self.nodes.iter().find(|n| n.id == node_id).cloned() else {
            return;
        };
        if node.kind == NodeKind::Dir {
            return;
        }
        self.focused_node_id = Some(node_id.to_string());
        let context_ids = self.preview_context_ids(node_id);
        self.preview = PreviewState {
            visible: true,
            node_id: Some(node_id.to_string()),
            zoom: 1.0,
            rotation: 0,
            context_ids,
        };
        // The real file contents are read on the worker thread; until then the
        // preview shows an explicit loading message instead of demo content.
        if self.real_paths.contains_key(node_id) {
            if !self.pending_preview_ids.iter().any(|id| id == node_id) {
                self.pending_preview_ids.push(node_id.to_string());
            }
            if let Some(node) = self.nodes.iter_mut().find(|n| n.id == node_id) {
                node.content = None;
            }
        }
    }

    fn toggle_id(vec: &mut Vec<String>, id: &str, additive: bool) {
        if id.is_empty() {
            return;
        }
        if !additive {
            if vec.len() == 1 && vec[0] == id {
                vec.clear();
            } else {
                vec.clear();
                vec.push(id.to_string());
            }
            return;
        }
        if let Some(pos) = vec.iter().position(|x| x == id) {
            vec.remove(pos);
        } else {
            vec.push(id.to_string());
        }
    }

    fn handle_open(&mut self, node_id: &str) {
        if let Some(sub) = node_id.strip_prefix("archive:") {
            let loc = self.active_pane_ref().location_id.clone();
            let pane_id = if self.active_pane == 1 && self.dual_pane {
                "secondary"
            } else {
                "primary"
            };
            self.navigate_pane(pane_id, &loc, sub);
            return;
        }
        if let Some(node) = self.nodes.iter().find(|n| n.id == node_id).cloned() {
            if node.kind == NodeKind::Dir || node.kind == NodeKind::Archive {
                self.route = AppRoute::Browser;
                let pane_id = if self.active_pane == 1 && self.dual_pane {
                    "secondary"
                } else {
                    "primary"
                };
                self.navigate_pane(pane_id, &node.id, "");
            } else {
                self.open_preview(&node.id);
            }
        }
    }

    /// IDs of the files visible in the current screen, used as the preview
    /// previous/next sequence. Falls back to just the opened node.
    fn preview_context_ids(&self, node_id: &str) -> Vec<String> {
        let mut ids: Vec<String> = match self.route {
            AppRoute::Browser => {
                let loc = self.active_pane_ref().location_id.clone();
                ops::list_children(
                    &self.nodes,
                    &loc,
                    self.settings.show_hidden,
                    self.sort_field,
                    self.sort_dir,
                )
                .into_iter()
                .filter(|n| n.kind == NodeKind::File)
                .map(|n| n.id)
                .collect()
            }
            AppRoute::Search => {
                let mut ids = self.search_result_ids();
                if self.is_real() {
                    // Real previews only open files; skip directory results.
                    ids.retain(|id| {
                        self.nodes
                            .iter()
                            .any(|n| n.id == *id && n.kind != NodeKind::Dir)
                    });
                }
                ids
            }
            AppRoute::Recent | AppRoute::Home => {
                let mut recent: Vec<&FsNode> = self
                    .nodes
                    .iter()
                    .filter(|n| n.backend != BackendKind::Trash && n.kind != NodeKind::Dir)
                    .collect();
                recent.sort_by_key(|a| std::cmp::Reverse(a.modified_at));
                let limit = if self.route == AppRoute::Recent {
                    20
                } else {
                    6
                };
                recent
                    .into_iter()
                    .take(limit)
                    .map(|n| n.id.clone())
                    .collect()
            }
            AppRoute::Favorites => logic::favorite_nodes(&self.nodes, &self.pinned_ids)
                .into_iter()
                .filter(|n| n.kind == NodeKind::File)
                .map(|n| n.id)
                .collect(),
            AppRoute::Trash => self
                .nodes
                .iter()
                .filter(|n| n.backend == BackendKind::Trash)
                .map(|n| n.id.clone())
                .collect(),
            AppRoute::Archives => self
                .nodes
                .iter()
                .filter(|n| n.kind == NodeKind::Archive && n.backend != BackendKind::Trash)
                .map(|n| n.id.clone())
                .collect(),
            AppRoute::Large => self
                .nodes
                .iter()
                .filter(|n| {
                    n.kind != NodeKind::Dir
                        && n.backend != BackendKind::Remote
                        && n.backend != BackendKind::Trash
                        && n.size >= 1024 * 1024
                })
                .map(|n| n.id.clone())
                .collect(),
            _ => Vec::new(),
        };
        if !ids.iter().any(|id| id == node_id) {
            ids.clear();
            ids.push(node_id.to_string());
        }
        ids
    }

    fn open_preview(&mut self, node_id: &str) {
        if node_id.is_empty() {
            return;
        }
        if self.is_real() {
            self.open_preview_real(node_id);
            return;
        }
        self.focused_node_id = Some(node_id.to_string());
        let context_ids = self.preview_context_ids(node_id);
        self.preview = PreviewState {
            visible: true,
            node_id: Some(node_id.to_string()),
            zoom: 1.0,
            rotation: 0,
            context_ids,
        };
    }

    fn step_preview(&mut self, delta: isize) {
        let ids = self.preview.context_ids.clone();
        if ids.is_empty() {
            return;
        }
        let cur = self
            .preview
            .node_id
            .as_deref()
            .and_then(|id| ids.iter().position(|other| other == id))
            .unwrap_or(0) as isize;
        let next = (cur + delta).rem_euclid(ids.len() as isize) as usize;
        self.open_preview(&ids[next].clone());
    }

    fn start_rename(&mut self, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        if ids.len() == 1 {
            let id = &ids[0];
            if let Some(node) = self.nodes.iter().find(|n| &n.id == id) {
                self.prompt = PromptState {
                    visible: true,
                    kind: PromptKind::Rename,
                    target_id: id.clone(),
                    title: "Rename".into(),
                    message: format!("Rename \"{}\"", node.name),
                    value: node.name.clone(),
                    placeholder: "New name".into(),
                    confirm_label: "Rename".into(),
                    error: None,
                };
            }
        } else {
            self.bulk = BulkModalState {
                visible: true,
                target_ids: ids.to_vec(),
                options: BulkRenameOptions::default(),
                template: String::new(),
                start_number_text: "1".into(),
                padding_text: "2".into(),
            };
        }
    }

    fn confirm_prompt(&mut self) {
        let ms = self.next_ms();
        let value = self.prompt.value.clone();
        let target_id = self.prompt.target_id.clone();

        match self.prompt.kind {
            PromptKind::NewFolder => {
                match ops::create_folder(&self.nodes, &target_id, &value, ms) {
                    Ok((next, journal)) => {
                        self.nodes = next;
                        self.push_journal(journal);
                        self.prompt.visible = false;
                        self.show_snack(format!("Created folder \"{}\"", value.trim()), true);
                    }
                    Err(e) => self.prompt.error = Some(e),
                }
            }
            PromptKind::Rename => match ops::rename_node(&self.nodes, &target_id, &value, ms) {
                Ok((next, journal)) => {
                    self.nodes = next;
                    self.push_journal(journal);
                    self.prompt.visible = false;
                    self.show_snack(format!("Renamed to \"{}\"", value.trim()), true);
                }
                Err(e) => self.prompt.error = Some(e),
            },
        }
    }

    fn update_bulk_field(&mut self, field: &str, value: &str) {
        match field {
            "pattern" => self.bulk.options.find = value.to_string(),
            "replacement" => self.bulk.options.replace = value.to_string(),
            "template" => self.bulk.template = value.to_string(),
            "transform" => {
                self.bulk.options.case_transform = match value {
                    "lower" => CaseTransform::Lower,
                    "upper" => CaseTransform::Upper,
                    "title" => CaseTransform::Title,
                    "kebab" => CaseTransform::Kebab,
                    "snake" => CaseTransform::Snake,
                    _ => CaseTransform::None,
                };
            }
            "number-position" => {
                self.bulk.options.enable_numbering = true;
                self.bulk.options.number_position = if value == "prefix" {
                    NumberPosition::Prefix
                } else {
                    NumberPosition::Suffix
                };
            }
            "start-number" => {
                self.bulk.start_number_text = value.to_string();
                if let Ok(n) = value.parse::<u32>() {
                    self.bulk.options.enable_numbering = true;
                    self.bulk.options.number_start = n;
                }
            }
            "padding" => {
                self.bulk.padding_text = value.to_string();
                if let Ok(n) = value.parse::<u32>() {
                    self.bulk.options.enable_numbering = true;
                    self.bulk.options.number_pad = n;
                }
            }
            _ => {}
        }
    }

    fn confirm_bulk_rename(&mut self) {
        let targets: Vec<FsNode> = self
            .nodes
            .iter()
            .filter(|n| self.bulk.target_ids.contains(&n.id))
            .cloned()
            .collect();
        let parent_id = targets.first().and_then(|n| n.parent_id.clone());
        let sibling_names: Vec<String> = self
            .nodes
            .iter()
            .filter(|n| n.parent_id == parent_id && !self.bulk.target_ids.contains(&n.id))
            .map(|n| n.name.clone())
            .collect();
        let preview = logic::bulk_rename_preview(&targets, &self.bulk.options, &sibling_names);
        if preview.has_errors || preview.regex_error.is_some() {
            return;
        }
        let renames: Vec<(String, String)> = preview
            .rows
            .into_iter()
            .filter(|r| r.changed)
            .map(|r| (r.id, r.new_name))
            .collect();
        if renames.is_empty() {
            self.bulk.visible = false;
            return;
        }
        let ms = self.next_ms();
        if let Ok((next, journal)) = ops::bulk_rename_nodes(&self.nodes, &renames, ms) {
            let label = journal.label.clone();
            self.nodes = next;
            self.push_journal(journal);
            self.bulk.visible = false;
            self.show_snack(label, true);
        }
    }

    fn open_picker(&mut self, mode: TransferMode) {
        let source_ids = self.active_pane_ref().selected_ids.clone();
        if source_ids.is_empty() {
            return;
        }
        self.picker = PickerModalState {
            visible: true,
            mode,
            source_ids,
            selected_id: ROOT_INTERNAL_ID.to_string(),
        };
    }

    fn confirm_picker(&mut self) {
        let source_ids = self.picker.source_ids.clone();
        let target_id = self.picker.selected_id.clone();
        let mode = self.picker.mode;
        self.picker.visible = false;
        if let Some(conflict) = ops::find_conflict(&self.nodes, &source_ids, &target_id, mode) {
            self.conflict = ConflictModalState {
                visible: true,
                conflict: Some(conflict),
                source_ids,
                policy: ConflictPolicy::Replace,
                apply_to_all: false,
            };
        } else {
            self.execute_transfer(&source_ids, &target_id, mode, ConflictPolicy::Replace);
        }
    }

    fn confirm_conflict(&mut self) {
        let Some(conflict) = self.conflict.conflict.clone() else {
            self.conflict.visible = false;
            return;
        };
        let source_ids = self.conflict.source_ids.clone();
        let policy = self.conflict.policy;
        self.conflict.visible = false;
        self.execute_transfer(
            &source_ids,
            &conflict.target_parent_id,
            conflict.mode,
            policy,
        );
    }

    fn execute_transfer(
        &mut self,
        source_ids: &[String],
        target_id: &str,
        mode: TransferMode,
        policy: ConflictPolicy,
    ) {
        let ms = self.next_ms();
        match ops::apply_transfer_with_policy(&self.nodes, source_ids, target_id, mode, policy, ms)
        {
            Ok((next, journal)) => {
                let label = journal.label.clone();
                self.nodes = next;
                self.active_pane_mut().selected_ids.clear();
                self.push_journal(journal);
                self.show_snack(label, true);
            }
            Err(e) => self.show_snack(e, false),
        }
    }

    fn open_compress(&mut self, ids: Vec<String>) {
        if ids.is_empty() {
            return;
        }
        let parent_id = self.active_pane_ref().location_id.clone();
        self.compress = CompressModalState {
            visible: true,
            source_ids: ids,
            target_parent_id: parent_id,
            name: "archive.zip".into(),
            format: ArchiveFormat::Zip,
            error: None,
        };
    }

    fn confirm_compress(&mut self) {
        let ms = self.next_ms();
        let name = self.compress.name.clone();
        let format = self.compress.format;
        let ids = self.compress.source_ids.clone();
        let parent = self.compress.target_parent_id.clone();
        match ops::compress_nodes(&self.nodes, &ids, &name, format, &parent, ms) {
            Ok((next, journal)) => {
                let label = journal.label.clone();
                self.nodes = next;
                self.push_journal(journal);
                self.compress.visible = false;
                self.active_pane_mut().selected_ids.clear();
                self.show_snack(label, true);
            }
            Err(e) => self.compress.error = Some(e),
        }
    }

    fn extract_archive_by_id(&mut self, archive_id: &str) {
        let ms = self.next_ms();
        let target_parent = self
            .nodes
            .iter()
            .find(|n| n.id == archive_id)
            .and_then(|n| n.parent_id.clone())
            .unwrap_or_else(|| ROOT_INTERNAL_ID.to_string());
        match ops::extract_archive(&self.nodes, archive_id, &target_parent, ms) {
            Ok((next, journal)) => {
                let label = journal.label.clone();
                self.nodes = next;
                self.push_journal(journal);
                self.show_snack(label, true);
            }
            Err(e) => self.show_snack(e, false),
        }
    }

    fn trash_ids(&mut self, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        let ms = self.next_ms();
        match ops::trash_nodes(&self.nodes, ids, ms) {
            Ok((next, journal)) => {
                let label = journal.label.clone();
                self.nodes = next;
                self.push_journal(journal);
                self.active_pane_mut().selected_ids.clear();
                self.show_snack(label, true);
            }
            Err(e) => self.show_snack(e, false),
        }
    }

    fn restore_trash_selection(&mut self) {
        let ids = if self.trash_selected_ids.is_empty() {
            self.nodes
                .iter()
                .filter(|n| n.backend == BackendKind::Trash)
                .map(|n| n.id.clone())
                .collect()
        } else {
            self.trash_selected_ids.clone()
        };
        if ids.is_empty() {
            return;
        }
        let ms = self.next_ms();
        let (next, journal, count) = ops::restore_trashed_nodes(&self.nodes, &ids, ms);
        self.nodes = next;
        self.trash_selected_ids.clear();
        if let Some(j) = journal {
            self.push_journal(j);
            self.show_snack(
                format!(
                    "Restored {}",
                    crate::vm::count_label(count, "item", "items")
                ),
                true,
            );
        }
    }

    fn delete_trash_selection(&mut self) {
        if self.trash_selected_ids.is_empty() {
            return;
        }
        let ids = self.trash_selected_ids.clone();
        self.nodes = ops::delete_permanently(&self.nodes, &ids);
        self.trash_selected_ids.clear();
        self.show_snack(
            format!(
                "Deleted {} permanently",
                crate::vm::count_label(ids.len(), "item", "items")
            ),
            false,
        );
    }

    fn queue_ferry(&mut self, ids: &[String]) {
        let mut set: HashSet<String> = self.ferry_queued_ids.iter().cloned().collect();
        let mut added = 0;
        for id in ids {
            if set.insert(id.clone()) {
                self.ferry_queued_ids.push(id.clone());
                added += 1;
            }
        }
        if added > 0 {
            self.route = AppRoute::Ferry;
            self.show_snack(
                format!(
                    "Queued {} for Ferry",
                    crate::vm::count_label(added, "item", "items")
                ),
                false,
            );
        }
    }

    fn undo(&mut self) {
        if let Some(entry) = self.undo_stack.pop() {
            self.nodes = ops::apply_undo(&self.nodes, &entry);
            self.show_snack(format!("Undid {}", entry.label), false);
            self.redo_stack.push(entry);
        }
    }

    fn redo(&mut self) {
        if let Some(entry) = self.redo_stack.pop() {
            self.nodes = ops::apply_redo(&self.nodes, &entry);
            self.show_snack(format!("Redid {}", entry.label), false);
            self.undo_stack.push(entry);
        }
    }

    fn set_job_status(&mut self, job_id: &str, status: JobStatus) {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == job_id) {
            job.status = status;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_all_targets_secondary_pane() {
        let mut state = AppState::seeded();
        state.dual_pane = true;
        state.active_pane = 0;
        state.primary_pane.location_id = ROOT_INTERNAL_ID.into();
        state.secondary_pane.location_id = "dir:download".into();
        state.dispatch("select-all", "secondary", "", false);
        assert!(state.primary_pane.selected_ids.is_empty());
        let expected: Vec<String> = ops::list_children(
            &state.nodes,
            "dir:download",
            state.settings.show_hidden,
            state.sort_field,
            state.sort_dir,
        )
        .into_iter()
        .map(|n| n.id)
        .collect();
        assert_eq!(state.secondary_pane.selected_ids, expected);
    }

    #[test]
    fn sel_rename_arg_targets_single_node_not_selection() {
        let mut state = AppState::seeded();
        state.primary_pane.selected_ids = vec!["f:inv1".into(), "f:inv2".into()];
        state.dispatch("sel-rename", "f:inv3", "", false);
        assert!(state.prompt.visible);
        assert_eq!(state.prompt.target_id, "f:inv3");
        assert!(!state.bulk.visible);
    }

    #[test]
    fn singular_store_messages_are_plural_aware() {
        let mut state = AppState::seeded();
        let trash_id = "f:inv1";
        state
            .nodes
            .retain(|n| n.id == trash_id || n.backend != BackendKind::Trash);
        if let Some(node) = state.nodes.iter_mut().find(|n| n.id == trash_id) {
            node.backend = BackendKind::Trash;
        }
        state.dispatch("trash-empty", "", "", false);
        assert_eq!(state.snackbar.message, "Permanently deleted 1 item");

        let mut state = AppState::seeded();
        let (nodes, _) = ops::trash_nodes(&state.nodes, &["f:inv1".into()], state.tick_ms).unwrap();
        state.nodes = nodes;
        state.trash_selected_ids = vec!["f:inv1".into()];
        state.dispatch("sel-restore", "", "", false);
        assert_eq!(state.snackbar.message, "Restored 1 item");

        let mut state = AppState::seeded();
        state.dispatch("node-send", "f:inv1", "", false);
        assert_eq!(state.snackbar.message, "Queued 1 item for Ferry");
        state.dispatch("ferry-send", "peer:trusted", "", false);
        assert_eq!(state.jobs[0].label, "Sending 1 item to peer");

        let mut state = AppState::seeded();
        let (nodes, _) = ops::trash_nodes(&state.nodes, &["f:inv1".into()], state.tick_ms).unwrap();
        state.nodes = nodes;
        state.trash_selected_ids = vec!["f:inv1".into()];
        state.dispatch("sel-delete-forever", "", "", false);
        assert_eq!(state.snackbar.message, "Deleted 1 item permanently");
    }

    #[test]
    fn seeded_state_navigates_and_creates_folder_with_undo() {
        let mut state = AppState::seeded();
        state.dispatch("navigate", "browser", ROOT_INTERNAL_ID, false);
        assert_eq!(state.route, AppRoute::Browser);

        let before = state.nodes.len();
        state.dispatch("browser-new-folder", "primary", "", false);
        assert!(state.prompt.visible);
        state.dispatch("prompt-set", "TestDir", "", false);
        state.dispatch("prompt-confirm", "", "", false);
        assert!(!state.prompt.visible);
        assert_eq!(state.nodes.len(), before + 1);

        state.dispatch("undo", "", "", false);
        assert_eq!(state.nodes.len(), before);
        state.dispatch("redo", "", "", false);
        assert_eq!(state.nodes.len(), before + 1);
    }

    #[test]
    fn test_seeded_state_starts_with_no_focus() {
        let state = AppState::seeded();
        // No node starts focused. The previous `Some("doc:spec")` was a stale
        // reference to a non-seeded id and must not regress.
        assert!(state.focused_node_id.is_none());
        // Invariant: a focused id, if any, must reference a real seeded node.
        if let Some(id) = &state.focused_node_id {
            assert!(
                state.nodes.iter().any(|n| n.id == *id),
                "focused node {id} is not a seeded node"
            );
        }
    }

    #[test]
    fn test_e2e_navigate_select_copy_conflict_undo_redo() {
        // Deterministic in-memory end-to-end flow: navigate -> select -> copy
        // -> conflict -> resolve (Replace) -> undo -> redo. No live engines/Android.
        let mut state = AppState::seeded();

        // 1. No node starts focused (regression guard).
        assert!(state.focused_node_id.is_none());

        // 2. Navigate primary pane to Download/invoices.
        state.dispatch("navigate", "browser", "dir:invoices", false);
        assert_eq!(state.route, AppRoute::Browser);
        assert_eq!(state.primary_pane.location_id, "dir:invoices");

        // 3. Select f:inv3 (invoice_2026-03.pdf) -> focused + selected.
        state.dispatch("select", "f:inv3", "", false);
        assert_eq!(state.focused_node_id.as_deref(), Some("f:inv3"));
        assert!(
            state
                .primary_pane
                .selected_ids
                .contains(&"f:inv3".to_string())
        );

        // 4. Start a copy transfer and open the destination picker.
        state.dispatch("sel-copy", "", "", false);
        assert!(state.picker.visible);
        assert_eq!(state.picker.source_ids, vec!["f:inv3".to_string()]);
        assert_eq!(state.picker.mode, TransferMode::Copy);

        // 5. Pick Download/invoices/march as target. It already holds f:inv_m1,
        //    also named "invoice_2026-03.pdf", so a conflict is expected.
        state.dispatch("picker-select", "dir:invoices_march", "", false);
        assert_eq!(state.picker.selected_id, "dir:invoices_march");

        // 6. Confirm -> conflict modal opens; the transfer is not applied yet.
        state.dispatch("picker-confirm", "", "", false);
        assert!(!state.picker.visible);
        assert!(state.conflict.visible);
        assert!(state.conflict.conflict.is_some());
        assert_eq!(state.conflict.source_ids, vec!["f:inv3".to_string()]);

        // 7. Resolve with Replace -> f:inv_m1 is replaced by the copy of f:inv3.
        state.dispatch("conflict-confirm", "", "", false);
        assert!(!state.conflict.visible);
        assert!(!state.nodes.iter().any(|n| n.id == "f:inv_m1"));
        let copy_id = {
            let copies: Vec<_> = state
                .nodes
                .iter()
                .filter(|n| {
                    n.name == "invoice_2026-03.pdf"
                        && n.parent_id.as_deref() == Some("dir:invoices_march")
                })
                .collect();
            assert_eq!(copies.len(), 1);
            copies[0].id.clone()
        };
        assert_ne!(copy_id, "f:inv3");
        assert_ne!(copy_id, "f:inv_m1");

        // 8. Undo restores f:inv_m1 and removes the copy.
        state.dispatch("undo", "", "", false);
        assert!(state.nodes.iter().any(|n| n.id == "f:inv_m1"));
        assert_eq!(
            state
                .nodes
                .iter()
                .filter(|n| {
                    n.name == "invoice_2026-03.pdf"
                        && n.parent_id.as_deref() == Some("dir:invoices_march")
                })
                .count(),
            1
        );

        // 9. Redo re-applies the replace.
        state.dispatch("redo", "", "", false);
        assert!(!state.nodes.iter().any(|n| n.id == "f:inv_m1"));
        assert_eq!(
            state
                .nodes
                .iter()
                .filter(|n| {
                    n.name == "invoice_2026-03.pdf"
                        && n.parent_id.as_deref() == Some("dir:invoices_march")
                })
                .count(),
            1
        );
    }
}
