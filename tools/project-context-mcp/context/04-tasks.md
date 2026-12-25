# Task board

Statuses: `todo` · `doing` · `verify` (written, not yet compiled together) · `blocked` · `done`.
Update via the MCP tool `update_task` (or edit this table). Keep rows stable; add new IDs for new work.

| ID | Task | Status | Owner | Files | Notes |
|---|---|---|---|---|---|
| T1 | Rust data/logic port (model, seed, logic, ops) + 55 tests | done | RUSTFIX (Nemotron) | crates/rfa-ui/src/{model,seed,logic,ops}.rs, lib.rs | Compiles + tests pass in Codespace at 62bef4e. Uncommitted later fixes in logic.rs/seed.rs (pub helpers, is_archive_name, const fn, raw-string `#`) need re-test |
| T2 | Generate ui/icons.slint (Lucide icons -> Slint paths) | done | orchestrator + ICONS | crates/rfa-ui/ui/icons.slint, scripts/gen-icons.mjs | REGENERATED from lucide-static SVGs by scripts/gen-icons.mjs: 79 icons used by views, single-line paths, `public pure function path`, AppIcon inherits Path (no stroke-width override). Passed compile in run #2 |
| T3 | Core kit: VM structs/globals + reusable widgets | doing | KIT (Nemotron) -> needs fix | crates/rfa-ui/ui/types.slint, widgets.slint | types.slint: replace `number` with `float` (also in UI_CONTRACT.md). widgets.slint is pseudo-Slint (trailing `;`, `1px solid`, etc.) -> fix or rewrite; compile `-Entry widgets.slint` until clean |
| T4 | Sidebar + phone bottom bar + top bar | doing | VIEWS-A (Nemotron) -> needs fix | ui/sidebar.slint, ui/topbar.slint | Pseudo-Slint syntax (trailing `;`, `1px solid`, hyphen ids) -> fix/rewrite; compile per file |
| T5 | Browser (dual pane, list/grid, selection) + Inspector | doing | VIEWS-B (Nemotron) -> needs fix | ui/browser.slint, ui/inspector.slint | browser.slint has 816 lines ending `;`, 24 `Npx solid`, 8 `===`, JS-isms; inspector similar. Fix/rewrite; compile |
| T6 | Home + Favorites/BigFiles/Search/Trash/Archives/Recent collections | doing | VIEWS-C (Nemotron) -> needs fix | ui/home.slint, ui/collections.slint | `number`, `1px solid`, hyphen ids, `math.`, `folder.backend` (not in NodeVm), `.starts-with`; add `bigfiles-threshold` action to contract+dispatcher. Fix/rewrite; compile |
| T7 | Operations, Ferry, Remote, Settings views | doing | VIEWS-D (Nemotron) -> needs fix | ui/operations.slint, ui/ferry.slint, ui/remote.slint, ui/settings.slint | Pseudo-Slint syntax -> fix/rewrite; compile per file |
| T8 | Modals overlay + Quick preview overlay | doing | VIEWS-E (Nemotron) -> needs fix | ui/modals.slint, ui/preview.slint | `property <number>`, backticks, trailing `;`, `1px solid` -> fix/rewrite; compile per file |
| T9 | Shell integration ui/app.slint (routes, adaptive layout, overlays) | todo | unassigned | crates/rfa-ui/ui/app.slint | Replace placeholder; see 01-progress.md Step 2. Delete ui/_allcheck.slint before commit |
| T10 | Rust state store + prototype handlers | todo | unassigned | crates/rfa-ui/src/store.rs | Port App.tsx handlers; uses ops.rs/logic.rs; see 01-progress.md Step 3 |
| T11 | VM builder AppState -> AppVm + thumbnails + color tokens | todo | unassigned | crates/rfa-ui/src/vm.rs | Fill every field exactly; see 01-progress.md Step 3 |
| T12 | Action dispatcher + window glue + lib.rs wiring | todo | unassigned | crates/rfa-ui/src/app.rs, lib.rs | AppActions.on_action match; sync VM after mutation; timers for jobs/incoming/snackbar |
| T13 | main.rs desktop run + --screenshot mode (testing backend + PNG) | todo | unassigned | crates/rfa-ui/src/main.rs, Cargo.toml | Add host-only png encoder dep |
| T14 | Full crate compile + fix integration errors (cargo check --features desktop) | todo | unassigned | whole crate | Run in Codespace |
| T15 | Visual diff screenshots (1280x800, 412x915) vs proto-shots + polish | todo | unassigned | ui/*.slint | 15 refs in %TEMP%\opencode\proto-shots |
| T16 | Behavior pass: dialogs, bulk rename, conflict/picker, compress/extract, ferry, trash, undo/redo, settings | todo | unassigned | store.rs, app.rs, views | |
| T17 | Android target check (backend-android-activity-06) | todo | unassigned | Cargo.toml, src/main.rs | See WP-1/WP-9 notes |
| T18 | Final README, cleanup, commit, PR on rust-rewrite | todo | unassigned | README, repo | Do not touch main |
| T19 | Project context MCP server (tools/project-context-mcp) | done | orchestrator | tools/project-context-mcp/ | Registered/available; update docs as work advances |
| T20 | Fix uncommitted logic.rs/seed.rs compile fixes: re-run cargo test -p rfa-ui --lib | todo | unassigned | crates/rfa-ui/src/logic.rs, seed.rs | Changed after 62bef4e; commit + verify in Codespace |
| T21 | Reconcile view actions/fields with contract (bigfiles-threshold, sel-rename flag semantics, NodeVm.backend, etc.) | todo | unassigned | UI_CONTRACT.md, types.slint, views, app.rs | See 01-progress.md "Action-name reconciliation" |
