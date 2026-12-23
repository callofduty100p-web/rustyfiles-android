# Task board

Statuses: `todo` · `doing` · `verify` (written, not yet compiled together) · `blocked` · `done`.
Update via the MCP tool `update_task` (or edit this table). Keep rows stable; add new IDs for new work.

| ID | Task | Status | Owner | Files | Notes |
|---|---|---|---|---|---|
| T1 | Rust data/logic port (model, seed, logic, ops) + 55 tests | done | RUSTFIX (Nemotron) | crates/rfa-ui/src/{model,seed,logic,ops}.rs, lib.rs | Compiles + tests pass in Codespace at 62bef4e |
| T2 | Generate ui/icons.slint (84 Lucide icons -> Slint paths) | verify | ICONS (Nemotron) | crates/rfa-ui/ui/icons.slint | Agent checked with cs-slint-check entry icons.slint; real file is 270 lines |
| T3 | Core kit: VM structs/globals + reusable widgets | verify | KIT (Nemotron) | crates/rfa-ui/ui/types.slint, widgets.slint | _kitcheck.slint temp file must be deleted before commit |
| T4 | Sidebar + phone bottom bar + top bar | verify | VIEWS-A (Nemotron) | ui/sidebar.slint, ui/topbar.slint | Contract actions only |
| T5 | Browser (dual pane, list/grid, selection) + Inspector | verify | VIEWS-B (Nemotron) | ui/browser.slint, ui/inspector.slint | BrowserPaneView takes pane prop |
| T6 | Home + Favorites/BigFiles/Search/Trash/Archives/Recent collections | verify | VIEWS-C (Nemotron) | ui/home.slint, ui/collections.slint | Might need action bigfiles-threshold; reconcile |
| T7 | Operations, Ferry, Remote, Settings views | verify | VIEWS-D (Nemotron) | ui/operations.slint, ui/ferry.slint, ui/remote.slint, ui/settings.slint | |
| T8 | Modals overlay + Quick preview overlay | verify | VIEWS-E (Nemotron) | ui/modals.slint, ui/preview.slint | Agent could not run gh; unverified compile |
| T9 | Shell integration ui/app.slint (routes, adaptive layout, overlays) | todo | unassigned | crates/rfa-ui/ui/app.slint | Replace placeholder; import all views |
| T10 | Rust state store + prototype handlers | todo | unassigned | crates/rfa-ui/src/store.rs | Port App.tsx handlers; uses ops.rs |
| T11 | VM builder AppState -> AppVm + thumbnails + color tokens | todo | unassigned | crates/rfa-ui/src/vm.rs | Follow UI_CONTRACT.md exactly |
| T12 | Action dispatcher + window glue + lib.rs wiring | todo | unassigned | crates/rfa-ui/src/app.rs, lib.rs | AppActions.on_action match; sync VM after mutation |
| T13 | main.rs desktop run + --screenshot mode (testing backend + PNG) | todo | unassigned | crates/rfa-ui/src/main.rs, Cargo.toml | Add host-only png encoder dep |
| T14 | Full crate compile + fix integration errors (cargo check --features desktop) | todo | unassigned | whole crate | Run in Codespace |
| T15 | Visual diff screenshots (1280x800, 412x915) vs proto-shots + polish | todo | unassigned | ui/*.slint | |
| T16 | Behavior pass: dialogs, bulk rename, conflict/picker, compress/extract, ferry, trash, undo/redo, settings | todo | unassigned | store.rs, app.rs, views | |
| T17 | Android target check (backend-android-activity-06) | todo | unassigned | Cargo.toml, src/main.rs | See WP-1/WP-9 notes |
| T18 | Final README, cleanup, commit, PR on rust-rewrite | todo | unassigned | README, repo | Do not touch main |
| T19 | Project context MCP server (tools/project-context-mcp) | done | orchestrator | tools/project-context-mcp/ | Registered/available; update docs as work advances |
