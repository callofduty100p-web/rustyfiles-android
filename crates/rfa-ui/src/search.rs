//! Worker-backed real-storage search state for the Search screen.
//!
//! In real mode the in-memory demo index is not used. The current query is
//! debounced for a few UI ticks, sent to `rfa-app::RealService` under the
//! shared-storage root, and the worker result is filtered client-side with the
//! same category rules as demo search. Responses from an older query (or after
//! leaving Search) are ignored by tag, and stale result nodes are pruned.

use std::path::PathBuf;

use rfa_app::{RealEntry, RealSearch};

use crate::logic;
use crate::model::{AppRoute, FileCategory, SearchFilter};
use crate::real_mode::path_id;
use crate::store::AppState;

/// Debounce delay for real search: 4 UI timer ticks at 60 ms = 240 ms.
pub const SEARCH_DEBOUNCE_TICKS: u8 = 4;

/// A real search waiting for the debounce to elapse before dispatch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingSearch {
    pub tag: String,
    pub path: PathBuf,
    pub query: String,
}

/// Real-mode search bookkeeping stored on [`AppState`].
#[derive(Clone, Debug, Default)]
pub struct RealSearchState {
    /// Last applied worker result for the current query.
    pub result: Option<RealSearch>,
    /// Desired search waiting for the debounce timer.
    pub pending: Option<PendingSearch>,
    /// Tag of the search sent to the worker and awaiting a response.
    pub inflight_tag: Option<String>,
    /// Remaining debounce ticks before `pending` may be dispatched.
    pub debounce_ticks: u8,
    /// Whether the host must call `RealService::cancel_search`.
    pub cancel_requested: bool,
    /// Monotonic search tag counter (unique per query intent).
    next_seq: u64,
}

/// Category of a real search entry, matching demo search classification.
pub fn real_entry_category(entry: &RealEntry) -> FileCategory {
    if entry.is_dir {
        FileCategory::Folder
    } else {
        logic::category_for_name(&entry.name)
    }
}

/// Applies the shared hidden-file setting and category filter to a real entry.
pub fn real_entry_visible(entry: &RealEntry, show_hidden: bool, filter: SearchFilter) -> bool {
    if !show_hidden && (entry.hidden || entry.name.starts_with('.')) {
        return false;
    }
    let category = real_entry_category(entry);
    match filter {
        SearchFilter::All => true,
        SearchFilter::Media => {
            matches!(category, FileCategory::Audio | FileCategory::Video)
        }
        SearchFilter::Folder => category == FileCategory::Folder,
        SearchFilter::Image => category == FileCategory::Image,
        SearchFilter::Document => category == FileCategory::Document,
        SearchFilter::Code => category == FileCategory::Code,
        SearchFilter::Archive => category == FileCategory::Archive,
    }
}

impl AppState {
    /// IDs of the Search screen results for the current query and filter.
    /// Demo mode keeps using the in-memory `logic::search_nodes`; real mode
    /// reads the last applied worker result and registers no new work.
    pub fn search_result_ids(&self) -> Vec<String> {
        if let Some(root) = &self.real_root {
            if self.search_query.trim().is_empty() {
                return Vec::new();
            }
            let Some(result) = &self.real_search.result else {
                return Vec::new();
            };
            // Guard against a result from an older query still being present.
            if result.query != self.search_query.trim() {
                return Vec::new();
            }
            result
                .entries
                .iter()
                .filter(|entry| {
                    real_entry_visible(entry, self.settings.show_hidden, self.search_filter)
                })
                .map(|entry| path_id(root, &entry.path))
                .collect()
        } else {
            logic::search_nodes(
                &self.nodes,
                self.settings.show_hidden,
                &self.search_query,
                self.search_filter,
            )
            .into_iter()
            .map(|hit| hit.node_id)
            .collect()
        }
    }

    /// Invalidates the current real search and starts a fresh debounce when
    /// the Search screen is visible with a non-empty query.
    pub fn on_real_search_query_changed(&mut self) {
        if self.real_root.is_none() {
            return;
        }
        self.reset_real_search_state(true);
        self.schedule_real_search_if_needed();
    }

    /// Reacts to route changes in real mode: leaving Search cancels and
    /// clears the search; entering Search with a retained query starts a new
    /// debounced search.
    pub fn on_real_search_context_changed(&mut self) {
        if self.real_root.is_none() {
            return;
        }
        if self.route == AppRoute::Search && !self.permission_needed {
            self.schedule_real_search_if_needed();
        } else if self.real_search.result.is_some()
            || self.real_search.pending.is_some()
            || self.real_search.inflight_tag.is_some()
        {
            self.reset_real_search_state(true);
        }
    }

    /// Clears the applied result, any pending/in-flight request and (in
    /// `prune_real_cache`) result-only nodes. Requests worker cancellation only
    /// when a request was actually sent (in flight) and `cancel_worker` is true.
    fn reset_real_search_state(&mut self, cancel_worker: bool) {
        let had_inflight = self.real_search.inflight_tag.is_some();
        let had_result = self.real_search.result.is_some();
        self.real_search.result = None;
        self.real_search.pending = None;
        self.real_search.debounce_ticks = 0;
        self.real_search.inflight_tag = None;
        if cancel_worker && had_inflight {
            self.real_search.cancel_requested = true;
        }
        if had_result {
            self.prune_real_cache();
        }
    }

    /// Starts the debounce for the current query if real storage, access and
    /// the Search route are all ready and no search is already active. An
    /// empty (or whitespace-only) query never starts a walk.
    pub(crate) fn schedule_real_search_if_needed(&mut self) {
        if self.real_root.is_none() || self.permission_needed || self.route != AppRoute::Search {
            return;
        }
        let query = self.search_query.trim();
        if query.is_empty() {
            return;
        }
        if self.real_search.pending.is_some()
            || self.real_search.inflight_tag.is_some()
            || self.real_search.result.is_some()
        {
            return;
        }
        let Some(root) = self.real_root.clone() else {
            return;
        };
        self.real_search.next_seq = self.real_search.next_seq.wrapping_add(1);
        self.real_search.pending = Some(PendingSearch {
            tag: format!("search:{}", self.real_search.next_seq),
            path: root,
            query: query.to_string(),
        });
        self.real_search.debounce_ticks = SEARCH_DEBOUNCE_TICKS;
    }

    /// Advances the search debounce by one UI timer tick. Returns `true` when
    /// the pending search just became ready to dispatch.
    pub fn tick_real_search(&mut self) -> bool {
        if self.real_root.is_none() || self.real_search.debounce_ticks == 0 {
            return false;
        }
        self.real_search.debounce_ticks -= 1;
        self.real_search.debounce_ticks == 0 && self.real_search.pending.is_some()
    }

    /// True when the host has search work to send to the worker (a cancel or a
    /// debounce-elapsed request).
    pub fn real_search_wants_dispatch(&self) -> bool {
        self.real_search.cancel_requested
            || (self.real_search.pending.is_some() && self.real_search.debounce_ticks == 0)
    }

    /// Takes the debounce-elapsed search request and marks its tag in flight.
    pub fn take_ready_real_search(&mut self) -> Option<PendingSearch> {
        if self.real_search.debounce_ticks > 0 {
            return None;
        }
        let pending = self.real_search.pending.take()?;
        self.real_search.inflight_tag = Some(pending.tag.clone());
        Some(pending)
    }

    /// Accepts a worker search response only when its tag matches the current
    /// in-flight search. Stale responses (older query, cleared query or left
    /// Search) return `false` and must be ignored.
    pub fn accept_real_search_tag(&mut self, tag: &str) -> bool {
        if self.real_search.inflight_tag.as_deref() != Some(tag) {
            return false;
        }
        self.real_search.inflight_tag = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ROOT_INTERNAL_ID;
    use std::path::Path;

    fn entry(name: &str, relative: &str, is_dir: bool) -> RealEntry {
        let root = "/storage/emulated/0";
        RealEntry {
            name: name.to_string(),
            path: Path::new(root).join(relative),
            is_dir,
            size: if is_dir { 0 } else { 10 },
            modified_ms: 1_700_000_000_000,
            mime: None,
            hidden: name.starts_with('.'),
        }
    }

    fn result(query: &str, entries: Vec<RealEntry>) -> RealSearch {
        RealSearch {
            root: PathBuf::from("/storage/emulated/0"),
            query: query.to_string(),
            entries,
            visited: 12,
            truncated: false,
            cancelled: false,
        }
    }

    fn real_state_on_search() -> AppState {
        let mut state = AppState::real(PathBuf::from("/storage/emulated/0"), true);
        state.pending_list_ids.clear();
        state.pending_stats = false;
        state.dispatch("navigate", "search", "", false);
        state
    }

    fn ready_search(state: &mut AppState) -> PendingSearch {
        for _ in 0..SEARCH_DEBOUNCE_TICKS {
            state.tick_real_search();
        }
        state
            .take_ready_real_search()
            .expect("search request ready")
    }

    #[test]
    fn real_filter_maps_categories_consistently() {
        let folder = entry("Docs", "Docs", true);
        let image = entry("photo.JPG", "photo.JPG", false);
        let document = entry("report.pdf", "report.pdf", false);
        let code = entry("main.rs", "main.rs", false);
        let archive = entry("backup.zip", "backup.zip", false);
        let audio = entry("song.mp3", "song.mp3", false);
        let video = entry("clip.mp4", "clip.mp4", false);
        let other = entry("blob.bin", "blob.bin", false);
        let hidden = entry(".secret.pdf", ".secret.pdf", false);

        assert!(real_entry_visible(&folder, false, SearchFilter::All));
        assert!(!real_entry_visible(&folder, false, SearchFilter::Document));
        assert!(real_entry_visible(&image, false, SearchFilter::Image));
        assert!(real_entry_visible(&document, false, SearchFilter::Document));
        assert!(real_entry_visible(&code, false, SearchFilter::Code));
        assert!(real_entry_visible(&archive, false, SearchFilter::Archive));
        assert!(real_entry_visible(&audio, false, SearchFilter::Media));
        assert!(real_entry_visible(&video, false, SearchFilter::Media));
        assert!(!real_entry_visible(&audio, false, SearchFilter::Image));
        assert!(real_entry_visible(&other, false, SearchFilter::All));
        assert!(!real_entry_visible(&other, false, SearchFilter::Document));
        assert!(real_entry_visible(&folder, false, SearchFilter::Folder));
        assert!(!real_entry_visible(&hidden, false, SearchFilter::All));
        assert!(real_entry_visible(&hidden, true, SearchFilter::All));
    }

    #[test]
    fn query_change_debounces_queues_and_cancels_inflight() {
        let mut state = real_state_on_search();
        state.dispatch("search-set-query", "rep", "", false);
        let pending = state.real_search.pending.clone().expect("pending search");
        assert_eq!(pending.query, "rep");
        assert_eq!(pending.path, PathBuf::from("/storage/emulated/0"));
        assert_eq!(state.real_search.debounce_ticks, SEARCH_DEBOUNCE_TICKS);
        assert!(state.real_search.inflight_tag.is_none());
        assert!(!state.real_search.cancel_requested);
        assert!(state.search_result_ids().is_empty());

        // Not ready until the debounce ticks elapse.
        for _ in 0..SEARCH_DEBOUNCE_TICKS - 1 {
            assert!(!state.tick_real_search());
            assert!(state.take_ready_real_search().is_none());
        }
        assert!(state.tick_real_search());
        assert!(state.real_search_wants_dispatch());
        let first = state.take_ready_real_search().unwrap();
        assert_eq!(first.tag, pending.tag);
        assert_eq!(
            state.real_search.inflight_tag.as_deref(),
            Some(first.tag.as_str())
        );
        assert!(!state.real_search_wants_dispatch());

        // Changing the query while the first search is in flight cancels it
        // and allocates a new tag for the replacement search.
        state.dispatch("search-set-query", "report", "", false);
        assert!(state.real_search.cancel_requested);
        assert!(state.real_search.result.is_none());
        assert!(state.real_search.inflight_tag.is_none());
        assert!(!state.accept_real_search_tag(&first.tag));
        let second_pending = state
            .real_search
            .pending
            .clone()
            .expect("new pending search");
        assert_ne!(second_pending.tag, first.tag);
        assert_eq!(second_pending.query, "report");

        // The stale result is never accepted, even if the caller sends it.
        assert!(!state.accept_real_search_tag(&first.tag));
        assert!(!state.accept_real_search_tag("search:unknown"));
        assert!(state.real_search.result.is_none());
    }

    #[test]
    fn clearing_query_clears_results_cancels_and_never_starts_a_walk() {
        let mut state = real_state_on_search();
        state.dispatch("search-set-query", "report", "", false);
        let pending = ready_search(&mut state);
        assert!(state.accept_real_search_tag(&pending.tag));
        assert!(state.apply_real_search(result(
            "report",
            vec![entry("report.pdf", "Docs/report.pdf", false)]
        )));
        let id = path_id(
            Path::new("/storage/emulated/0"),
            Path::new("/storage/emulated/0/Docs/report.pdf"),
        );
        assert!(state.nodes.iter().any(|n| n.id == id));
        assert!(state.real_paths.contains_key(&id));
        assert_eq!(state.search_result_ids(), vec![id.clone()]);

        state.dispatch("search-set-query", "", "", false);
        assert!(state.search_query.is_empty());
        assert!(state.real_search.result.is_none());
        assert!(state.real_search.pending.is_none());
        assert!(state.real_search.inflight_tag.is_none());
        // The completed search was already answered, so no worker cancel is queued.
        assert!(!state.real_search.cancel_requested);
        assert!(!state.nodes.iter().any(|n| n.id == id));
        assert!(!state.real_paths.contains_key(&id));
        assert!(state.search_result_ids().is_empty());

        // No walk is queued for an empty or whitespace query.
        for _ in 0..SEARCH_DEBOUNCE_TICKS {
            assert!(!state.tick_real_search());
        }
        assert!(state.take_ready_real_search().is_none());
        state.dispatch("search-set-query", "   ", "", false);
        assert!(state.real_search.pending.is_none());

        // Clearing a queued (not yet dispatched) query cancels the pending work.
        state.dispatch("search-set-query", "report", "", false);
        assert!(state.real_search.pending.is_some());
        state.dispatch("search-set-query", "", "", false);
        assert!(state.real_search.pending.is_none());
        assert!(!state.real_search.cancel_requested);
        assert!(!state.real_search_wants_dispatch());
    }

    #[test]
    fn leaving_search_cancels_and_prunes_result_nodes() {
        let mut state = real_state_on_search();
        state.dispatch("search-set-query", "report", "", false);
        let pending = ready_search(&mut state);
        assert!(state.accept_real_search_tag(&pending.tag));
        assert!(state.apply_real_search(result(
            "report",
            vec![
                entry("Reports", "Docs/Reports", true),
                entry("report.pdf", "Docs/report.pdf", false),
            ]
        )));
        let root = Path::new("/storage/emulated/0");
        let dir_id = path_id(root, Path::new("/storage/emulated/0/Docs/Reports"));
        let file_id = path_id(root, Path::new("/storage/emulated/0/Docs/report.pdf"));
        assert!(state.nodes.iter().any(|n| n.id == dir_id));
        assert!(state.nodes.iter().any(|n| n.id == file_id));
        assert_eq!(state.search_result_ids().len(), 2);

        // Leaving Search clears the result and prunes result-only nodes. The
        // completed search needs no worker cancel.
        state.dispatch("navigate", "browser", ROOT_INTERNAL_ID, false);
        assert_eq!(state.route, AppRoute::Browser);
        assert!(state.real_search.result.is_none());
        assert!(!state.real_search.cancel_requested);
        assert!(!state.nodes.iter().any(|n| n.id == dir_id));
        assert!(!state.nodes.iter().any(|n| n.id == file_id));

        // Re-entering Search with the retained query starts a new search.
        state.dispatch("navigate", "search", "", false);
        assert!(state.real_search.pending.is_some());
        assert_eq!(state.real_search.debounce_ticks, SEARCH_DEBOUNCE_TICKS);

        // Leaving while the replacement search is in flight cancels it.
        assert!(!state.real_search_wants_dispatch());
        for _ in 0..SEARCH_DEBOUNCE_TICKS {
            state.tick_real_search();
        }
        assert!(state.take_ready_real_search().is_some());
        state.dispatch("navigate", "home", "", false);
        assert_eq!(state.route, AppRoute::Home);
        assert!(state.real_search.cancel_requested);
        assert!(state.real_search.inflight_tag.is_none());
        assert!(state.real_search.pending.is_none());
    }

    #[test]
    fn applying_search_keeps_nodes_openable_and_filterable() {
        let mut state = real_state_on_search();
        state.dispatch("search-set-query", "report", "", false);
        let pending = ready_search(&mut state);
        assert!(state.accept_real_search_tag(&pending.tag));
        let mut search = result(
            "report",
            vec![
                entry("Reports", "Docs/Reports", true),
                entry("report.pdf", "Docs/report.pdf", false),
                entry("report.png", "Docs/report.png", false),
                entry("report.rs", "Docs/report.rs", false),
            ],
        );
        search.visited = 42;
        search.truncated = true;
        assert!(state.apply_real_search(search));
        assert!(
            state
                .real_search
                .result
                .as_ref()
                .is_some_and(|r| r.truncated && r.visited == 42)
        );

        assert_eq!(state.search_result_ids().len(), 4);
        state.dispatch("search-set-filter", "image", "", false);
        let root = Path::new("/storage/emulated/0");
        let png_id = path_id(root, Path::new("/storage/emulated/0/Docs/report.png"));
        assert_eq!(state.search_result_ids(), vec![png_id]);
        state.dispatch("search-set-filter", "folder", "", false);
        let dir_id = path_id(root, Path::new("/storage/emulated/0/Docs/Reports"));
        assert_eq!(state.search_result_ids(), vec![dir_id.clone()]);

        // The directory result can be opened via the real navigation path; that
        // leaves Search and clears the stored result.
        state.dispatch("open", &dir_id, "", false);
        assert_eq!(state.route, AppRoute::Browser);
        assert_eq!(state.primary_pane.location_id, dir_id);
        assert!(state.pending_list_ids.iter().any(|id| id == &dir_id));
        assert!(state.real_search.result.is_none());
    }

    #[test]
    fn preview_context_real_search_uses_file_results_only() {
        let mut state = real_state_on_search();
        state.dispatch("search-set-query", "report", "", false);
        let pending = ready_search(&mut state);
        assert!(state.accept_real_search_tag(&pending.tag));
        assert!(state.apply_real_search(result(
            "report",
            vec![
                entry("Reports", "Docs/Reports", true),
                entry("report.pdf", "Docs/report.pdf", false),
                entry("report.png", "Docs/report.png", false),
            ]
        )));
        let root = Path::new("/storage/emulated/0");
        let file_id = path_id(root, Path::new("/storage/emulated/0/Docs/report.pdf"));
        let png_id = path_id(root, Path::new("/storage/emulated/0/Docs/report.png"));
        state.dispatch("open", &file_id, "", false);
        assert!(state.preview.visible);
        assert_eq!(state.preview.node_id.as_deref(), Some(file_id.as_str()));
        assert_eq!(state.preview.context_ids, vec![file_id.clone(), png_id]);
        assert!(state.pending_preview_ids.contains(&file_id.to_string()));
    }

    #[test]
    fn demo_mode_search_is_unchanged_and_has_no_real_requests() {
        let mut state = AppState::seeded();
        state.dispatch("navigate", "search", "", false);
        state.dispatch("search-set-query", "invoice", "", false);
        let expected: Vec<String> = logic::search_nodes(
            &state.nodes,
            state.settings.show_hidden,
            "invoice",
            state.search_filter,
        )
        .into_iter()
        .map(|h| h.node_id)
        .collect();
        assert!(!expected.is_empty());
        assert_eq!(state.search_result_ids(), expected);
        assert!(state.real_search.result.is_none());
        assert!(state.real_search.pending.is_none());
        assert!(!state.real_search.cancel_requested);
        assert!(!state.tick_real_search());
        assert!(!state.real_search_wants_dispatch());
        assert!(state.take_ready_real_search().is_none());

        state.dispatch("search-set-filter", "document", "", false);
        let filtered: Vec<String> = logic::search_nodes(
            &state.nodes,
            state.settings.show_hidden,
            "invoice",
            SearchFilter::Document,
        )
        .into_iter()
        .map(|h| h.node_id)
        .collect();
        assert_eq!(state.search_result_ids(), filtered);
    }
}
