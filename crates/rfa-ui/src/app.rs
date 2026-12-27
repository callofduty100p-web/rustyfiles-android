//! Application bootstrap wiring `AppWindow`, `AppState`, `VmStore`, and `AppActions`.
//!
//! On Android (and on the host when `RFA_UI_REAL_ROOT` is set) the app runs in
//! real-storage mode: every filesystem read happens on the `rfa-real-io` worker
//! thread owned by `rfa-app::RealService`; a Slint `Timer` drains responses on
//! the UI thread. The UI thread never touches the disk. Without those, the
//! deterministic seeded demo is used (desktop/tests).

use crate::store::AppState;
use crate::vm::{build_app_vm, is_dark};
use crate::{AppActions, AppWindow, Theme, VmStore};
use rfa_app::{AppError, RealFs, RealService, Response};
use slint::{ComponentHandle, Timer, TimerMode};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

/// Runtime state shared by the Slint callbacks and the worker-polling timer.
struct Host {
    state: RefCell<AppState>,
    service: Option<RealService>,
    android: bool,
    ticks: Cell<u32>,
}

impl Host {
    fn new() -> Self {
        #[cfg(target_os = "android")]
        {
            let root = rfa_android::external_storage_dir()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/storage/emulated/0"));
            let granted = rfa_android::all_files_access();
            let (service, spawn_failed) = match RealFs::new(&root) {
                Ok(fs) => match RealService::spawn(fs) {
                    Ok(service) => (Some(service), false),
                    Err(_) => (None, true),
                },
                Err(_) => (None, true),
            };
            let mut state = AppState::real(root, granted && service.is_some());
            if spawn_failed || service.is_none() {
                state.show_snack("Real storage is unavailable on this device.", false);
            }
            Host {
                state: RefCell::new(state),
                service,
                android: true,
                ticks: Cell::new(0),
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            if let Ok(root) = std::env::var("RFA_UI_REAL_ROOT") {
                let root = PathBuf::from(root);
                if let Ok(fs) = RealFs::new(&root)
                    && let Ok(service) = RealService::spawn(fs)
                {
                    return Host {
                        state: RefCell::new(AppState::real(root, true)),
                        service: Some(service),
                        android: false,
                        ticks: Cell::new(0),
                    };
                }
                let mut state = AppState::seeded();
                state.show_snack(
                    "RFA_UI_REAL_ROOT could not be opened; using demo data.",
                    false,
                );
                return Host {
                    state: RefCell::new(state),
                    service: None,
                    android: false,
                    ticks: Cell::new(0),
                };
            }
            Host {
                state: RefCell::new(AppState::seeded()),
                service: None,
                android: false,
                ticks: Cell::new(0),
            }
        }
    }

    fn has_pending_requests(&self) -> bool {
        let state = self.state.borrow();
        !state.pending_list_ids.is_empty()
            || !state.pending_preview_ids.is_empty()
            || state.pending_stats
            || state.real_search_wants_dispatch()
    }

    /// Sends queued list/preview/stats/search requests to the worker (never blocks).
    fn pump_requests(&self) {
        let Some(service) = &self.service else {
            // Without a worker the queued work can never run; drop it so the UI
            // timer does not keep waking for pending requests.
            let mut state = self.state.borrow_mut();
            state.pending_list_ids.clear();
            state.pending_preview_ids.clear();
            state.pending_stats = false;
            state.real_search.cancel_requested = false;
            state.real_search.pending = None;
            state.real_search.debounce_ticks = 0;
            state.real_search.inflight_tag = None;
            return;
        };
        let lists: Vec<(String, PathBuf)>;
        let previews: Vec<(String, PathBuf)>;
        let want_stats: bool;
        let cancel_search: bool;
        let search_request: Option<crate::search::PendingSearch>;
        {
            let mut state = self.state.borrow_mut();
            let list_ids: Vec<String> = std::mem::take(&mut state.pending_list_ids);
            lists = list_ids
                .into_iter()
                .filter_map(|id| state.real_paths.get(&id).map(|path| (id, path.clone())))
                .collect();
            let preview_ids: Vec<String> = std::mem::take(&mut state.pending_preview_ids);
            previews = preview_ids
                .into_iter()
                .filter_map(|id| state.real_paths.get(&id).map(|path| (id, path.clone())))
                .collect();
            want_stats = std::mem::take(&mut state.pending_stats);
            cancel_search = std::mem::take(&mut state.real_search.cancel_requested);
            search_request = state.take_ready_real_search();
        }
        if cancel_search {
            service.cancel_search();
        }
        for (id, path) in lists {
            service.request_list(id, path);
        }
        for (id, path) in previews {
            service.request_preview(id, path);
        }
        if want_stats && !service.request_stats() {
            let mut state = self.state.borrow_mut();
            state.show_snack("Storage worker is not running.", false);
        }
        if let Some(pending) = search_request
            && !service.request_search(pending.tag, pending.path, pending.query)
        {
            let mut state = self.state.borrow_mut();
            // The worker channel is gone; clear the in-flight tag so the state
            // is not stuck in a "searching" status.
            state.real_search.inflight_tag = None;
            state.show_snack("Storage worker is not running.", false);
        }
    }

    /// Handles actions that need platform/worker access. Returns `true` when the
    /// store should process the action normally.
    fn intercept_action(&self, name: &str, arg: &str, arg2: &str, flag: bool) -> bool {
        match name {
            "permission-request" => {
                #[cfg(target_os = "android")]
                rfa_android::open_all_files_settings();
                #[cfg(not(target_os = "android"))]
                {
                    let mut state = self.state.borrow_mut();
                    state.grant_real_access();
                }
                let _ = (arg, arg2, flag);
                false
            }
            "permission-recheck" => {
                #[cfg(target_os = "android")]
                {
                    let granted = rfa_android::all_files_access();
                    let mut state = self.state.borrow_mut();
                    if granted {
                        state.grant_real_access();
                    } else {
                        state.show_snack(
                            "All files access is still off. Enable it for RustyFiles in Settings.",
                            false,
                        );
                    }
                }
                #[cfg(not(target_os = "android"))]
                {
                    self.state.borrow_mut().grant_real_access();
                }
                false
            }
            _ => true,
        }
    }

    /// Drains worker responses and re-checks the Android permission periodically.
    /// Returns true when the view-model needs to be synchronized.
    fn tick(&self) -> bool {
        let mut changed = false;

        // While gated, poll the permission every ~1.5 s (25 ticks * 60 ms).
        let gated = self.state.borrow().permission_needed;
        if gated && self.android {
            let tick = self.ticks.get().wrapping_add(1);
            self.ticks.set(tick);
            if tick.is_multiple_of(25) {
                #[cfg(target_os = "android")]
                if rfa_android::all_files_access() {
                    let mut state = self.state.borrow_mut();
                    state.grant_real_access();
                    state.show_snack("Storage access granted. Loading files...", false);
                    changed = true;
                }
            }
        }

        let mut state = self.state.borrow_mut();
        if state.tick_real_search() {
            changed = true;
        }
        if let Some(service) = &self.service {
            while let Some(response) = service.try_recv() {
                match response {
                    Response::Listed { tag, listing } => match listing {
                        Ok(listing) => {
                            if state.real_paths.contains_key(&tag) {
                                let truncated = listing.truncated;
                                state.apply_real_listing(&tag, &listing.entries, truncated);
                                changed = true;
                            }
                        }
                        Err(error) => {
                            if self.android && matches!(error, AppError::PermissionDenied) {
                                state.permission_needed = true;
                            }
                            state.show_snack(format!("Could not open folder: {error}"), false);
                            changed = true;
                        }
                    },
                    Response::Stats { stats } => match stats {
                        Ok(stats) => {
                            state.set_storage_stats(stats);
                            changed = true;
                        }
                        Err(error) => {
                            state.show_snack(
                                format!("Storage statistics unavailable: {error}"),
                                false,
                            );
                            changed = true;
                        }
                    },
                    Response::Preview { tag, preview } => match preview {
                        Ok(preview) => {
                            if let Some(node) = state.nodes.iter_mut().find(|n| n.id == tag) {
                                node.content = preview.text;
                                changed = true;
                            }
                        }
                        Err(error) => {
                            if state.nodes.iter().any(|n| n.id == tag) {
                                state.show_snack(format!("Preview unavailable: {error}"), false);
                                changed = true;
                            }
                        }
                    },
                    Response::Searched { tag, result } => {
                        // Drop responses from an older query, a cleared query or
                        // a Search screen the user already left.
                        if state.accept_real_search_tag(&tag) {
                            match result {
                                Ok(result) => {
                                    if state.apply_real_search(result) {
                                        changed = true;
                                    }
                                }
                                Err(error) => {
                                    state.show_snack(format!("Search failed: {error}"), false);
                                    changed = true;
                                }
                            }
                        }
                    }
                }
            }
        }
        changed
    }
}

fn sync_vm(window: &AppWindow, state: &AppState) {
    let theme = window.global::<Theme>();
    theme.set_dark(is_dark(state));
    theme.set_dynamic(state.settings.dynamic_color);
    window.global::<VmStore>().set_vm(build_app_vm(state));
}

/// Launch the RustyFiles Pro UI window with the platform-appropriate backend
/// (real storage on Android / `RFA_UI_REAL_ROOT`, seeded demo otherwise).
pub fn run_app() -> Result<(), slint::PlatformError> {
    let window = AppWindow::new()?;
    let host = Rc::new(Host::new());
    host.pump_requests();
    sync_vm(&window, &host.state.borrow());

    let weak = window.as_weak();
    let host_actions = Rc::clone(&host);
    window
        .global::<AppActions>()
        .on_action(move |name, arg, arg2, flag| {
            let nm = name.as_str();
            if host_actions.intercept_action(nm, arg.as_str(), arg2.as_str(), flag) {
                host_actions
                    .state
                    .borrow_mut()
                    .dispatch(nm, arg.as_str(), arg2.as_str(), flag);
            }
            host_actions.pump_requests();
            if let Some(w) = weak.upgrade() {
                let state = host_actions.state.borrow();
                sync_vm(&w, &state);
            }
        });

    // Poll the real-I/O worker (and the permission gate) on the UI thread.
    let timer = Timer::default();
    {
        let host_timer = Rc::clone(&host);
        let weak_timer = window.as_weak();
        timer.start(TimerMode::Repeated, Duration::from_millis(60), move || {
            let changed = host_timer.tick();
            if changed || host_timer.has_pending_requests() {
                host_timer.pump_requests();
                if let Some(w) = weak_timer.upgrade() {
                    let state = host_timer.state.borrow();
                    sync_vm(&w, &state);
                }
            }
        });
    }

    let result = window.run();
    drop(timer);
    result
}

/// Binds a seeded demo state onto an already-created `AppWindow` (host tooling
/// and screenshot harnesses). The real app entry point is [`run_app`].
pub fn bind_app(window: &AppWindow) {
    let state = Rc::new(RefCell::new(AppState::seeded()));
    sync_vm(window, &state.borrow());

    let weak = window.as_weak();
    let state_ref = Rc::clone(&state);
    window
        .global::<AppActions>()
        .on_action(move |name, arg, arg2, flag| {
            let mut s = state_ref.borrow_mut();
            s.dispatch(name.as_str(), arg.as_str(), arg2.as_str(), flag);
            if let Some(w) = weak.upgrade() {
                sync_vm(&w, &s);
            }
        });
}
