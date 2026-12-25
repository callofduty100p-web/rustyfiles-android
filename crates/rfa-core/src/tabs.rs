//! Tab model: only the visible tab has a listing arena; background tabs keep
//! just location, scroll offset, sort/view preferences and the selected names
//! (no entry rows, no names arena, no snapshot bytes).

use std::collections::BTreeMap;
use std::ffi::OsString;

use rfa_api::{EntryId, Location, SortSpec, TabId, ViewMode};

use crate::arena::EntryArena;

/// Per-tab state retained while the tab is in the background. About 0 MB: no
/// per-entry data, only the path, scroll offset and selected names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabState {
    pub location: Location,
    pub scroll: u32,
    pub sort: SortSpec,
    pub view: ViewMode,
    selection: Vec<OsString>,
}

impl TabState {
    pub fn new(location: Location) -> Self {
        Self {
            location,
            scroll: 0,
            sort: SortSpec::default(),
            view: ViewMode::List,
            selection: Vec::new(),
        }
    }

    /// Save the scroll position (row index) when the tab goes to background.
    pub fn set_scroll(&mut self, scroll: u32) {
        self.scroll = scroll;
    }

    pub fn scroll(&self) -> u32 {
        self.scroll
    }

    pub fn selection(&self) -> &[OsString] {
        &self.selection
    }

    pub fn selection_count(&self) -> usize {
        self.selection.len()
    }

    pub fn clear_selection(&mut self) {
        self.selection.clear();
    }

    /// Replace the selection with names (used when leaving a tab with names
    /// already resolved, or restoring from saved state).
    pub fn set_selection_names<I, S>(&mut self, names: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.selection.clear();
        self.selection.extend(names.into_iter().map(Into::into));
    }

    /// Convert entry ids of the visible listing into names so the selection
    /// survives after the tab's arena is dropped.
    pub fn set_selection_from_arena(&mut self, arena: &EntryArena, ids: &[EntryId]) {
        self.selection.clear();
        for &id in ids {
            if let Some(view) = arena.get(id) {
                self.selection.push(OsString::from(view.name()));
            }
        }
    }

    /// Resolve selected names to entry ids in a listing arena (matching by
    /// exact arena name). Names not present are dropped.
    pub fn resolve_selection(&self, arena: &EntryArena) -> Vec<EntryId> {
        if self.selection.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(self.selection.len());
        for view in arena.iter() {
            if self
                .selection
                .iter()
                .any(|name| name.to_str() == Some(view.name()))
            {
                out.push(view.id());
            }
        }
        out
    }

    /// Approximate heap bytes held by this tab (path allocation, selection
    /// vector capacity and name allocations). Used by tests to prove background
    /// tabs do not retain listing arenas.
    pub fn approx_heap_bytes(&self) -> usize {
        let selection_vec = self.selection.capacity() * std::mem::size_of::<OsString>();
        let selection_names: usize = self.selection.iter().map(|name| name.len()).sum();
        std::mem::size_of::<TabState>() + self.location.path.len() + selection_vec + selection_names
    }
}

/// Tab collection: active tab id plus lightweight per-tab background state.
#[derive(Debug, Default)]
pub struct TabSet {
    tabs: BTreeMap<TabId, TabState>,
    active: Option<TabId>,
}

impl TabSet {
    pub fn new() -> Self {
        Self::default()
    }

    /// Open (or replace) a tab at `location`. Does not change the active tab
    /// unless there was none.
    pub fn open(&mut self, tab: TabId, location: Location) -> &mut TabState {
        let state = self
            .tabs
            .entry(tab)
            .or_insert_with(|| TabState::new(location.clone()));
        state.location = location;
        if self.active.is_none() {
            self.active = Some(tab);
        }
        state
    }

    /// Close a tab and return its state. If it was active, the lowest remaining
    /// tab id becomes active.
    pub fn close(&mut self, tab: TabId) -> Option<TabState> {
        let removed = self.tabs.remove(&tab);
        if self.active == Some(tab) {
            self.active = self.tabs.keys().next().copied();
        }
        removed
    }

    pub fn set_active(&mut self, tab: TabId) -> bool {
        if self.tabs.contains_key(&tab) {
            self.active = Some(tab);
            true
        } else {
            false
        }
    }

    pub fn active(&self) -> Option<TabId> {
        self.active
    }

    pub fn active_state(&self) -> Option<&TabState> {
        self.active.and_then(|tab| self.tabs.get(&tab))
    }

    pub fn active_state_mut(&mut self) -> Option<&mut TabState> {
        let active = self.active?;
        self.tabs.get_mut(&active)
    }

    pub fn get(&self, tab: TabId) -> Option<&TabState> {
        self.tabs.get(&tab)
    }

    pub fn get_mut(&mut self, tab: TabId) -> Option<&mut TabState> {
        self.tabs.get_mut(&tab)
    }

    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    /// Total approximate heap of all tab states (background tabs included).
    pub fn approx_heap_bytes(&self) -> usize {
        self.tabs
            .values()
            .map(TabState::approx_heap_bytes)
            .sum::<usize>()
    }
}
