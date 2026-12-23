# Progress snapshot (human-maintained; `get_project_state` adds live git/file truth)

_Last updated: 2026-12-23 (UTC) by orchestrator session (DeepSeek V4.1 Flash) while 8 Nemotron subagents were still finishing._

## Branch / commits
- Local: `C:\Users\Sharif\rf-rust`, branch `rust-rewrite` (does NOT touch `main`).
- Remote: `origin` = `https://github.com/callofduty100p-web/rustyfiles-android.git`, branch `rust-rewrite`.
- Commits: `40d5c0a` scaffold + theme + prototype copy; `62bef4e` "rfa-ui: model/seed/logic/ops port" (RUSTFIX agent, compiled + tests in Codespace).
- Codespace build clone: `/workspaces/rfa-android-src` (build-only, reset --hard to origin/rust-rewrite).

## DONE
1. Prototype analyzed & copied to `prototype/`; 15 reference screenshots at `%TEMP%\opencode\proto-shots\`; 8 photos in `crates/rfa-ui/assets/images/`.
2. Crate `crates/rfa-ui` scaffold (`Cargo.toml`, `build.rs`, `src/lib.rs`, `src/main.rs` stub), `ui/theme.slint` (full palette + `token()`, light/dynamic variants).
3. Rust data/logic port (Nemotron ultra subagent, fixed & tested by RUSTFIX agent in Codespace): `src/model.rs`, `seed.rs`, `logic.rs`, `ops.rs` — 55 tests, `cargo test -p rfa-ui --lib` passes at commit `62bef4e`.
4. `crates/rfa-ui/UI_CONTRACT.md` (authoritative VM structs, globals VmStore/Assets/AppActions, widgets API, view files, action names, ownership).
5. `scripts/cs-slint-check.ps1` (local `ui/` → Codespace isolated Slint compile; `-Entry <file.slint>`).
6. Project memory MCP server: `tools/project-context-mcp/` (this server).

## WRITTEN, VERIFICATION STATUS UNKNOWN (written in parallel by Nemotron subagents; check actual state + compile)
- `ui/icons.slint` (ICONS agent; generated from lucide-static v1.95.0, 84 icons; stub replaced).
- `ui/types.slint`, `ui/widgets.slint` (KIT agent; `_kitcheck.slint` temp file may still exist — it must be deleted before commit).
- Views: `ui/sidebar.slint`, `ui/topbar.slint` (A); `ui/browser.slint`, `ui/inspector.slint` (B); `ui/home.slint`, `ui/collections.slint` (C); `ui/operations.slint`, `ui/ferry.slint`, `ui/remote.slint`, `ui/settings.slint` (D); `ui/modals.slint`, `ui/preview.slint` (E).
- Known: VIEWS-E reported it could not run `gh` (not on PATH in its shell) → modals.slint/preview.slint are definitely UNVERIFIED. Possibly others too. Run `cs-slint-check.ps1 -Tail 120` after app.slint imports all of them.
- None of these are committed yet (as of writing). `ui/app.slint` is still the 8-line placeholder (no imports of views).

## NEXT (in order)
1. Collect subagent reports; delete `ui/_kitcheck.slint`; commit `UI_CONTRACT.md`, `scripts/`, `tools/`, `ui/*.slint` (explicit paths).
2. Write `ui/app.slint` shell (AppWindow): window 1280x800 default; root row Sidebar (if width >= 768) | column [ TopBarView (if vm.show-outer-topbar) | content Row [ route views (`if vm.route == "home" : HomeView { ... }` etc.) | InspectorView ] ] ; overlays: ModalsView, PreviewView, PhoneBottomBarView (if width < 768px and not hide-phone-nav); bind background Theme.bg(); forward nothing (views call AppActions directly). Add `in-out property` only if needed (e.g. window title).
3. Write Rust glue: `src/store.rs` (AppState + every prototype handler), `src/vm.rs` (AppState → AppVm; thumbnails to Assets; token names → colors), `src/app.rs` (AppWindow setup, AppActions.on_action dispatcher, sync), `src/main.rs` (desktop run + `--screenshot` mode using testing backend; add host PNG encoder dep like `png`), update `src/lib.rs`.
4. Full crate compile in Codespace (`cargo check -p rfa-ui --features desktop`), tests, fix drift between views and contract/VM.
5. Screenshot every route at 1280x800 and 412x915; compare to proto-shots; polish spacing/colors/layout.
6. Behavior pass: modals, bulk rename, conflict/picker, compress/extract, ferry, trash, undo/redo, settings, snackbar.
7. Android target check (`--target aarch64-linux-android` via WP-1 notes / `cargo check -p rfa-ui --target ...`), README, final commit, PR (do not merge to main unless asked).

## Open risks
- Slint files written blind may not compile together; budget time for integration fixes (expect errors in widgets/types first, then views, then app.slint).
- Contract drift: view agents may have used actions/fields not in `UI_CONTRACT.md` (e.g. VIEWS-C planned `bigfiles-threshold`, SimpleCollectionView props; VIEWS-E noted `number-position` handling and `preview-toggle-info`). Reconcile in contract/types/vm/app.
- `i-slint-backend-testing` + `take_snapshot()` screenshot path not yet proven with a PNG encoder.
- Views expect specific icon names; verify all names used exist in `IconPaths.path` (returns "" for unknown → invisible icon, no error).

## Agent/session history (this run)
- ses_d5f32dff0ffeTMMfoW4dpsWyGG — data/logic port (Nemotron ultra) — COMPLETED, report received.
- RUSTFIX — compiled/tested model layer, committed `62bef4e` (in progress/complete at time of writing; verify).
- Then 8 agents launched in parallel (see task board owners): ICONS `ses_d5f239775ffeez5or0qUTVlU7P`, RUSTFIX `ses_d5f239771fferG936Hz6n00QOS`, KIT `ses_d5f239769ffe4CkzoiDJcViD9R`, VIEWS-A `ses_d5f239752ffexauRm5W31btVa0`, VIEWS-B `ses_d5f23974bffe88C8iRVgPC1s4a`, VIEWS-C `ses_d5f239744ffehppmYAjsrQWycR`, VIEWS-D `ses_d5f23973fffet8E6764Y0YDSNz`, VIEWS-E `ses_d5f23973affeQ0JFDJs16Z5S4o` (COMPLETED first, 997+640 lines, unverified).

## 2026-12-23 update — subagent wave outcome
- Most parallel Nemotron subagents hit provider HTTP 429 AFTER writing their files: RUSTFIX (ses_d5f239771fferG936Hz6n00QOS; commit 62bef4e already pushed), KIT (types.slint 568 lines, widgets.slint written, _kitcheck.slint removed), VIEWS-A (sidebar 577, topbar 192), VIEWS-C (home 736, collections 1449), VIEWS-D (operations 432, ferry 667, remote 351, settings 372). VIEWS-E completed without verification. ICONS + VIEWS-B were still running at time of writing.
- => Treat ALL ui/*.slint view files as WRITTEN-BUT-UNVERIFIED-TOGETHER. Next step: compile them together (temporary _allcheck.slint importing every view + instantiating each) via scripts/cs-slint-check.ps1, fix errors, then write ui/app.slint + Rust glue.
- MCP server tools/project-context-mcp is working (smoke test passed) and registered in ~/.config/opencode/opencode.jsonc as "rfa-context".
