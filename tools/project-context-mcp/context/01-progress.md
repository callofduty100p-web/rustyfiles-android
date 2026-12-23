# Progress snapshot (human-maintained; `get_project_state` adds live git/file truth)

_Last updated: 2026-12-23 (UTC) — handoff snapshot written by the orchestrator session (DeepSeek V4.1 Flash) before stopping. A new model should be able to finish the rewrite from this file + `02-architecture.md` + `UI_CONTRACT.md` + `03-pitfalls.md` + `06-build-and-verify.md`._

## TL;DR for the next model
- Branch `rust-rewrite` (local `C:\Users\Sharif\rf-rust`, remote `origin` = `callofduty100p-web/rustyfiles-android`). **Never touch `main`.**
- Rust data/logic layer (`src/model,seed,logic,ops.rs`) is ported, compiled and tested (55 tests) in the Codespace.
- ALL Slint files exist: `theme.slint`, `icons.slint` (now regenerated cleanly, see below), `types.slint`, `widgets.slint` + 12 view files. They have **NOT yet compiled together** — the first joint compile failed inside `icons.slint` before reaching any other file. Next step is to re-run the joint compile and fix errors file by file.
- `ui/app.slint` is still the 8-line placeholder. `src/{store,vm,app}.rs` do not exist yet; `src/main.rs` and `src/lib.rs` are still minimal. **That is the whole remaining implementation.**
- Full instructions below under "Remaining work — detailed".

## Repo state at handoff (verify with `get_project_state`)
- Commits on `rust-rewrite` (newest first): `757061d` fix theme.slint pure function for bg(); `9b0fe1f` Slint views kit + project-context MCP server; `62bef4e` model/seed/logic/ops port; `40d5c0a` scaffold + theme + prototype copy; `f868bbe` base.
- Working tree (uncommitted at the time of writing; this doc is committed together with them unless noted):
  - `crates/rfa-ui/ui/icons.slint` — **regenerated** by `scripts/gen-icons.mjs` from `%TEMP%\lucide-dl\package\icons\*.svg` (lucide-static v1.95.0). 79 icons, single-line path data, `public pure function path(...)`, `AppIcon` no longer re-declares `stroke-width` (it inherits Path's built-in property; views set `stroke-width:` on AppIcon instances and that is fine).
  - `scripts/gen-icons.mjs` — deterministic generator; add a name to `ICONS` and re-run to add icons.
  - `crates/rfa-ui/ui/_allcheck.slint` — TEMPORARY joint compile entry (imports every view + instantiates each inside `AllCheck inherits Window`). **Delete before committing app.slint.** Run check with `-Entry _allcheck.slint`.
  - `crates/rfa-ui/src/logic.rs` — subagent compile fixes: made `get_extension`, `split_name_and_ext`, `natural_compare`, `apply_case`, `sanitize_archive_path` `pub`, added `pub fn is_archive_name`, fixed `String` vs `&str` in `chip_meta`. **Not yet re-tested in Codespace.**
  - `crates/rfa-ui/src/seed.rs` — subagent compile fixes: `const fn d/is_leap` → `fn` (uses `&&`/loop), raw-string `"#` collision in embedded JSON sample fixed by prefixing a space (`" #F5F1EA"`). **Not yet re-tested in Codespace.**

## DONE and verified
1. Prototype analyzed & copied to `prototype/`; 15 reference screenshots in `C:\Users\Sharif\AppData\Local\Temp\opencode\proto-shots\`; 8 photos in `crates/rfa-ui/assets/images/`.
2. Crate `crates/rfa-ui` scaffold: `Cargo.toml` (Slint `=1.19.1`, features `desktop`, host deps `i-slint-core`, `i-slint-backend-testing`, android dep `backend-android-activity-06`), `build.rs` (`slint_build::compile("ui/app.slint")` + rerun-if-changed=ui), `src/lib.rs` (include_modules + theme + viewport consts + 4 modules), `src/main.rs` stub.
3. `ui/theme.slint` — full palette + light/dynamic variants + `token(name)` resolver (note `bg()` is `pure`; keep it pure).
4. `src/model.rs`, `seed.rs`, `logic.rs`, `ops.rs` — pure Rust port (55 tests green at `62bef4e`; see uncommitted fixes above).
5. `crates/rfa-ui/UI_CONTRACT.md` — authoritative VM structs/globals/widgets/views/actions.
6. `scripts/cs-slint-check.ps1` — local `ui/` → Codespace `/tmp/slintcheck` isolated Slint compile (no git push).
7. `scripts/gen-icons.mjs` + regenerated `ui/icons.slint` (79 icons).
8. `tools/project-context-mcp/` — this MCP server (14 tools, 10 resources, 2 prompts), registered in `~/.config/opencode/opencode.jsonc` as `rfa-context`; smoke test `node smoke-test.mjs` passed.

## WRITTEN but NOT verified together (expect compile errors; fix iteratively)
All of these were written by Nemotron subagents against `UI_CONTRACT.md`; many errored with HTTP 429 after writing files, so treat style/assumptions as unverified:
- `ui/types.slint` (568 lines): structs + globals `VmStore`, `Assets`, `AppActions` (matches contract).
- `ui/widgets.slint` (~14 KB): `RfButton`, `IconButton`, `RfTextField`, `ToggleSwitch`, `Segmented`, `FileChip`, `SectionLabel`, `Badge`, `EmptyState`.
- `ui/sidebar.slint`: `SidebarView`, `PhoneBottomBarView`.
- `ui/topbar.slint`: `TopBarView`.
- `ui/browser.slint` (65 KB): `BrowserPaneView` (props `pane`, `dual`, `is-active`), `BrowserView`.
- `ui/inspector.slint`: `InspectorView`.
- `ui/home.slint` (38 KB): `HomeView`.
- `ui/collections.slint` (73 KB): `FavoritesView`, `BigFilesView`, `SearchView`, `TrashView`, `ArchivesView`, `RecentView`, `SimpleCollectionView`.
- `ui/operations.slint`, `ui/ferry.slint` (22 KB), `ui/remote.slint`, `ui/settings.slint`.
- `ui/modals.slint` (43 KB): `ModalsView`; `ui/preview.slint` (31 KB): `PreviewView`.

### Compile history (important)
- First joint compile (`-Entry _allcheck.slint`, commit `9b0fe1f` files) failed in `ui/icons.slint` ONLY (build script aborts on first file errors):
  - `Cannot override property 'stroke-width'` on `AppIcon inherits Path` → fixed (removed re-declaration; Path has built-in `stroke-width`, default `2px`; views pass `stroke-width:` to AppIcon instances, still valid).
  - ~15 `Newline in string literal` from multi-line strings emitted by ICONS agent → fixed by regenerating.
  - `Call of impure function 'path'` → fixed (`pure function`).
- Because the build script stopped at `icons.slint`, **no other file has been compile-checked in run #1**.
- The Codespace SSH tunnel is flaky: twice it dropped mid-run and wiped `/tmp/slintcheck` (`cp: cannot stat '/tmp/slintcheck-ui.b64'` / `scp.exe: dest open '/tmp/slintcheck/ui.b64'`). Just re-run the script; it recreates the project (first run after wipe re-downloads crates, ~2-5 min). If it keeps failing, run the same compile via a git push + Codespace `cargo check` instead (see `06-build-and-verify.md`).

### Compile run #2 (after icons regenerated) — CRITICAL FINDING
`cs-slint-check.ps1 -Entry _allcheck.slint` now gets past `icons.slint`, and reports that **the subagent-written Slint files (`types.slint`, `widgets.slint`, and all 12 view files) are pseudo-Slint: they use React/JSX-like syntax that Slint rejects**. This is NOT a few typos; budget a real cleanup/rewrite pass. Observed errors (exact):
1. `types.slint`: `Unknown type 'number'` at every `number` field (15 occurrences: percent/progress/zoom/rotation in `HomeVm`, `BucketVm`, `JobVm`, `IncomingVm`, `SettingsVm`, `PreviewVm`). Slint's type is **`float`**, not `number` (also in `UI_CONTRACT.md` — fix the contract too). `Unknown type 'AppVm'` at line 4 is a cascade of the broken `AppVm` struct parse. Fixing `number`→`float` should clear these.
2. Every view/widget file: hundreds of `Syntax error: expected ';'` cascades caused by things like:
   - `border-right: 1px solid Theme.divider();` / `border: 1px solid ...` — Slint `Rectangle` has no `solid` shorthand and no `;` terminators. Use `border-width`/`border-color` (and `border-*-width`/`border-*-color` — verify which side props exist in 1.19.1, or use nested rectangles) and remove semicolons on property bindings.
   - Trailing `;` on property lines: ~3,600 lines end with `;` across `browser/collections/ferry/home/inspector/modals/operations/preview/remote/settings/sidebar/topbar/widgets.slint` (many inside `clicked => { ...; }` blocks are legal, but bare property lines are not). A mechanical pass stripping `;` at end of property/assignment lines + splitting `Npx solid C` borders is needed first, then re-run the check per file.
   - `property <number>` in views (home.slint 11, collections.slint 2, modals.slint 10, preview.slint 1) → `float`.
   - Hyphenated ids (`id: content-column`, 26 cases) — Slint ids must be identifiers; use camelCase or remove.
   - `===` (8 in browser.slint), `math.max(...)` / bare `max(...)` with non-Slint forms (`home.slint`, `collections.slint`), JS methods `.starts-with(...)`/`.toLowerCase()`/`.slice(...)` etc. (collections/inspector), template backticks (modals/preview), spread `...` (collections), `folder.backend` (not a `NodeVm` field — contract has `is-*` flags only; either add a field to contract/types or derive from existing fields).
   - `alignment: stretch` / `alignment: Qt.AlignHCenter` style placeholders, etc. — expect more once the first syntax layer is fixed.
3. `_allcheck.slint: Unknown element 'BrowserView' / No exported type called 'BrowserView'` — cascade because `browser.slint` failed to parse (`Parse error` at EOF).
4. `inspector.slint:88`, `preview.slint:540+` etc. — same cascade from earlier unmatched `{`/missing `;`.

**Recommended strategy for the next model** (choose based on how bad the next compile is):
- Option A (mechanical fix): regex-fix the common patterns repo-wide (`\bnumber\b`→`float` in ui + contract; `(\w+):\s*(\d+px) solid ([^;]+);`→`\1-width: \2; \1-color: \3` (or nested rect); strip trailing `;` from property lines; `===`→`==`; `id: kebab-case`→camelCase; replace JS string/array helpers with `if`/`slice` Slint builtins or precomputed VM fields), then compile per-file with `-Entry <file>.slint` or joint `_allcheck.slint` and fix the residual errors. Expect 2-4 iterations per file.
- Option B (rewrite cleanly, likely more reliable for big files): treat the agent-written views as *content specs* (they got layout, sizes, texts, action names and palette from the prototype) and rewrite each view in real Slint, testing each file with `-Entry <file>.slint` as you go, starting with `widgets.slint` then `sidebar/topbar`, `browser/inspector`, `home/collections`, `operations/ferry/remote/settings`, `modals/preview`.
- Either way: **compile after every file**; don't wait for the joint check. The reference for exact look/behavior is `prototype/src/components/*.tsx` + `proto-shots/*.png`, and `ui/theme.slint` / `ui/types.slint` / `UI_CONTRACT.md` for API.
- `scripts/gen-icons.mjs` + `icons.slint` are already clean (79 icons, verified past the icons stage of run #2 — no icons errors were reported).

## Action-name reconciliation already observed (fix in views or contract/vm/app)
The full list of `AppActions.action(...)` calls used by views (extracted mechanically) matches the contract EXCEPT:
- `bigfiles-threshold` (used by `collections.slint`, args: `arg = threshold id` e.g. "100", "500", "1024") — **not in UI_CONTRACT.md**; add to contract + dispatcher (state: selected threshold id; drives `BigFilesVm.files/count-label/...`). Known threshold ids: `model::BIG_FILE_THRESHOLDS` in `logic.rs`.
- `sel-rename`: views call it as `("sel-rename", id, "", false)` (rename single node id) or `("sel-rename", "", "", true)` / `("sel-rename", "", "", pane.items.length > 1)` where **flag = bulk** (bulk-rename modal over selection) or `("sel-rename", "", "", false)` on the selection bar (single selected item → rename prompt). Treat `arg` non-empty → single rename of `arg`; else flag true → bulk; else single rename of the single selected node.
- `select`: args `(nodeId, "", additive)`; `toggle-select`: `(nodeId, "", false)`; `select-all`: `arg = paneId` ("primary"|"secondary"); `clear-selection`: no args (clear both panes). `sel-rename`/`sel-properties` sometimes carry `arg = pane.items[0].id` (the currently selected/only node).
- `select` rows in views often call `select` with `arg = node.id, flag = additive`; check `browser.slint` lines ~410-430 for the exact modifier logic.
- `preview-*`: `preview-close`, `preview-zoom` ("in"|"out"|"reset"), `preview-rotate` ("cw"|"ccw"), `preview-next`, `preview-prev`, `preview-extract`, `preview-open-archive`. (VIEWS-E also mentioned a possible `preview-toggle-info` — grep for it; if present add to contract or replace with no-op.)
- `setting-set` args: field in `theme|density|defaultSort|ferryVisibility|trashRetention|cacheBudget`, arg2 = option id.
- `setting-toggle`: arg in `dynamicColor|showHidden|thumbnails|nameIndex|remoteEnabled`, flag = new value.
- `remote-toggle`: flag = enabled. `bulk-set`: fields seen: `pattern`, `replacement`, `transform`, `number-position` ("prefix"|"suffix"), `start-number`, `padding`, `template` (arg2 = value). `bulk-toggle-regex`: flag. `compress-set`: `format`, `name`. `conflict-set-policy`: policy id; `conflict-apply-all`: flag; `conflict-confirm`/`conflict-cancel`. `picker-select`: option nodeId; `picker-confirm`; `picker-cancel`.
- Unknown actions must be ignored silently (dispatcher `_ => {}`), but log them to stderr in debug builds so drift is visible.

## Remaining work — detailed (in order)

### Step 1. Joint Slint compile fix loop (no git push needed)
```powershell
cd C:\Users\Sharif\rf-rust
powershell -ExecutionPolicy Bypass -File scripts\cs-slint-check.ps1 -Entry _allcheck.slint -Tail 160
```
- Fix errors in this order: `types.slint` / `widgets.slint` first (everything depends on them), then `sidebar/topbar`, `browser/inspector`, `home/collections`, `operations/ferry/remote/settings`, `modals/preview`.
- Typical errors to expect: property names that don't exist on widgets (compare with `UI_CONTRACT.md` widget API / `widgets.slint` actual `in property` declarations), `for x[i] in model` syntax, `if` inside layouts, `pure` missing on helper functions called from bindings, functions modifying globals not allowed from pure, ternary syntax, `Path` property names, missing imports, duplicate ids, `@children`, `FlexboxLayout` availability, struct field kebab-case in `.slint` (`thumb-index`, `show-badge`).
- If a view needs a new VM field, update `UI_CONTRACT.md` + `types.slint` + remember `vm.rs` must fill it.
- When `_allcheck.slint` compiles clean, **delete `_allcheck.slint`** (do not commit it).

### Step 2. Write `crates/rfa-ui/ui/app.slint` shell
Replace placeholder. Reference prototype: `prototype/src/App.tsx` lines 625-1135 (render section).
- `import { Theme } from "theme.slint"; import { AppIcon } from "icons.slint"; import { VmStore, Assets, AppActions } from "types.slint";` + every view.
- `export component AppWindow inherits Window { title: "RustyFiles"; width: 1280px; height: 800px; min-width: 320px; min-height: 480px; background: Theme.bg(); ... }`
- No top-level property needed by Rust except default ones; `VmStore.vm` drives `vm.route`, `vm.show-outer-topbar`, `vm.dark`, `vm.dynamic`, etc. Also sync `Theme.dark = VmStore.vm.dark; Theme.dynamic = VmStore.vm.dynamic;` (Theme has `in-out property <bool> dark/dynamic`; set from Rust globals too — setting in app.slint binding `Theme.dark: VmStore.vm.dark;` may work since both are globals; verify compile).
- Layout:
  - root `HorizontalLayout` (or `Rectangle` + manual x/y) filling window:
    - `if root.width >= 768px : SidebarView { width: 220px; }`
    - `VerticalLayout { HorizontalLayout { ... } }`:
      - `if VmStore.vm.show-outer-topbar : TopBarView { height: 56px; }`
      - content `HorizontalLayout`:
        - route views via `if VmStore.vm.route == "home" : HomeView { ... } else if ...` (or `visible:` bindings). Routes: `home`, `favorites`, `browser`→`BrowserView`, `trash`, `recent`, `archives`, `large`→`BigFilesView`, `search`, `operations`, `ferry`, `remote`, `settings`.
        - `if root.width >= 1024px && VmStore.vm.inspector.visible && VmStore.vm.route == "browser" : InspectorView { ... }` (prototype shows InspectorPanel only when `route==='browser' && !dualPane`; InspectorVm.visible from Rust should encode this; check prototype `App.tsx` lines 859-876).
  - Overlays (z-order last, fill window): `ModalsView { }`, `PreviewView { }` (it reads `VmStore.vm.preview.visible`), snackbar is inside `ModalsView` per contract.
  - Phone bottom bar: `if root.width < 768px && !hide-phone-nav : PhoneBottomBarView { height: 64px; }` where `hide-phone-nav = VmStore.vm.route == "browser" && VmStore.vm.browser.primary.selected-count > 0` (prototype `hidePhoneNav`). Place it at bottom of the column (below content).
- View widths: check what each view's root expects (`width: 100%; height: 100%` or fixed). Views were written to fill their parent (`Rectangle`). If a view sets fixed width/height, wrap or fix the view.

### Step 3. Write Rust glue (the main remaining work; ~2.5-3k lines total)
Read first: `prototype/src/App.tsx` lines 1-625 (state + handlers), `crates/rfa-ui/UI_CONTRACT.md`, `src/model.rs` structs, `src/ops.rs` + `src/logic.rs` + `src/seed.rs` signatures (grep `^pub fn`), and each prototype component that defines what strings the VM fields hold (`prototype/src/components/*.tsx`).

Suggested modules (add `pub mod store; pub mod vm; pub mod app;` to `src/lib.rs`):
1. `src/store.rs` — `pub struct AppState` holding everything the prototype keeps in React state:
   - `nodes: Vec<FsNode>`, `settings: AppSettings`, `undo_stack: Vec<JournalEntry>`, `redo_stack: Vec<JournalEntry>`, `remotes: Vec<RemoteConnection>`, `pinned_ids: Vec<String>`, `incoming: Vec<IncomingTransfer>`, `route: AppRoute`.
   - browser: `dual_pane: bool`, `active_pane: PaneId` ("primary"|"secondary"), `primary: PaneState`, `secondary: PaneState`, `tabs: Vec<TabState>`, `active_tab: String`, `view_mode: ViewMode`, `sort_field: SortField`, `sort_dir: SortDir`, `inspected_id: Option<String>`.
   - jobs: `Vec<JobEntry>`, `ferry_queue: Vec<FsNode>`, `ferry_selected_peer: Option<String>`, `ferry_pairing: Option<String>` (prototype `FerryView` has local pairing state — move into store if views read `FerryVm.pairing/pairing-pin/pairing-peer`), `snackbar: Option<Snackbar>` (message + undoable flag + expiry), modals: `preview: Option<PreviewState>` (node id, zoom, rotation, page, ...), `properties_node: Option<String>`, `prompt: Option<PromptState>` (kind "mkdir"|"rename", value, error, target), `bulk_targets: Vec<String>` + bulk options, `compress_targets: Vec<String>` + compress name/format/error, `transfer_request: Option<(TransferMode, Vec<String>)>`, `conflict_queue: Option<ConflictQueue>`, `search_query: String`, `search_filter: SearchFilter`, `bigfiles_threshold_id: String`, trash selection `Vec<String>`, `inspector_checksum: Option<String>`/computing.
   - Methods mirroring `App.tsx` handlers (lines 245-608): `notify`, `push_journal`, `enqueue_job`, `navigate_pane`, `step_history`, `handle_global_navigate`, `handle_undo/redo`, `handle_mkdir`, `handle_rename_single`, `handle_bulk_rename_apply`, `execute_transfer`, `handle_confirm_destination`, `handle_resolve_conflict`, `handle_trash`, `handle_create_archive`, `handle_extract_archive`, `handle_send_ferry_to_peer`, `handle_copy_path`, `handle_toggle_favorite`, `handle_respond_transfer`, plus `tick_jobs` (progress +25 every 320ms; status→done at 100) and `tick_incoming` (+12 every 550ms) — drive from a Slint `Timer` in `app.rs` or `slint::Timer` calling `store.tick_*` then re-sync VM.
   - `now_ms()`: use `std::time::SystemTime` ms; ops functions take `now_ms: i64`.
   - Note `ops.rs` signatures: `create_folder(nodes, parent_id, name, now_ms) -> Result<(Vec<FsNode>, JournalEntry), String>`; `rename_node(...)` same; `bulk_rename_nodes(nodes, &[(id,new_name)], now_ms)`; `trash_nodes(nodes, ids, now_ms) -> Result<...>`; `restore_trashed_nodes(nodes, ids, now_ms) -> (Vec<FsNode>, Option<JournalEntry>, usize)`; `delete_permanently(nodes, ids) -> Vec<FsNode>`; `find_conflict(nodes, source_ids, target_parent, mode) -> Option<PendingConflict>` (only first — for the queue, call repeatedly / or re-run `find_conflict` after each policy application; prototype `detectConflicts` returns all, ops.rs only exposes first: acceptable to loop or extend ops.rs); `apply_transfer_with_policy(nodes, source_ids, target_parent, mode, policy: ConflictPolicy, now_ms) -> Result<(Vec<FsNode>, JournalEntry), String>`; `compress_nodes(nodes, ids, archive_name, format, parent_id, now_ms) -> Result<...>`; `extract_archive(nodes, archive_id, target_parent_id, now_ms) -> Result<...>`; `apply_undo/apply_redo(nodes, &entry) -> Vec<FsNode>`; `collect_descendant_ids`; `make_pane(loc)`; `toggle_pinned(&mut Vec<String>, id)`.
   - `logic.rs`: `format_bytes`, `format_short_date`, `format_short_date_day_month`, `format_date_time`, `format_full_date`, `format_duration`, `get_file_category`, `chip_meta(name, kind) -> ChipMeta {label,type_label,bg_token,fg_token}`, `compute_preview_digest`, `compute_sha256_hex` (FNV-1a fallback), `window_text_lines`, `format_hex_dump`, `tokenize_code_line`, `search_nodes(nodes, show_hidden, query, filter) -> Vec<SearchHit{node_id,parent_path}>`, `indexed_count(nodes, show_hidden)`, `bulk_rename_preview(targets, opts, sibling_names) -> BulkRenamePreview{rows, regex_error, has_errors, change_count}`, `BIG_FILE_THRESHOLDS`, `big_files(nodes, min_bytes, show_hidden)`, `summarize_big_files`, `storage_breakdown(nodes) -> StorageBreakdown{total_bytes,total_files,local_bytes,trash_bytes,buckets}`, `favorite_nodes(nodes, pinned_ids)`, `update_incoming_transfer(transfers, id, status, progress)`, `get_display_path`, `get_slash_path`, `get_breadcrumbs`, `count_direct_children`, `list_archive_subdir`.
   - `ops.rs::list_children(nodes, parent_id, show_hidden, sort_field, sort_dir) -> Vec<FsNode>` for browser pane items. For archive virtual browsing in a pane (`PaneState.archive_sub_path`), check how `BrowserPane.tsx` builds items from `list_archive_subdir` and build equivalent `NodeVm` items (see prototype component).
   - `seed.rs`: `initial_nodes()`, `default_settings()`, `initial_pinned_ids()`, `initial_ferry_peers()`, `initial_remotes()`, `initial_incoming_transfers()`, `initial_jobs()`, `initial_tabs()`, `NOW_MS`.
   - Initial state per `App.tsx`: route home; panes `dir:reports` / `dir:download`; tabs tab:1 Reports `dir:reports`, tab:2 Downloads `dir:download`; active tab tab:1; inspected `f:rep_q3`; sort from settings.default_sort/dir; jobs empty; ferry queue empty. (No persistence needed; prototype localStorage not required for the demo — optional.)
2. `src/vm.rs` — `pub fn build_vm(state: &AppState, thumbs: &ThumbMap) -> AppVm` (or `crate::AppVm`). Fill every field of every struct in `types.slint` exactly (snake_case in Rust). Key helpers:
   - `to_node_vm(node, ctx)` → `NodeVm`: `id, name, parent-id, path = get_slash_path(nodes, Some(id)), parent-path`, `detail-label`, `size-label = format_bytes(size)` (dirs: child count or "—" per prototype), `type-label` from `chip_meta`, `modified-label = format_short_date(modified_at)`, `modified-full-label = format_date_time(...)`, `deleted-label` (trash: format date of trashed_at), `trashed-from` (display path of trashed_from_parent_id), `dimensions-label` ("1920 × 1080" from `dimensions`), `duration-label` (`format_duration`), `child-count-label`, `sha256` (compute_sha256_hex(content or id)), `mime-label`, `chip-label/chip-bg/chip-fg` from `chip_meta` (`chip-bg = token_color(bg_token)`), `thumb-index` = index into `Assets.thumbs` for `image_url` basename (or -1), `is-dir/archive/image/video/audio/text/hidden/selected/focused/favorite` + `match-label` (search only — check prototype search result row for its format). Use the prototype components as the spec for label formats (`BrowserPane.tsx`, `SecondaryViews.tsx`, `InspectorPanel.tsx`, `QuickPreviewModal.tsx`, `Modals.tsx`).
   - Color tokens: `theme.slint::Theme.token(name)` resolves `--chip-*-bg/fg`, `--m3-secondary`, `--m3-tertiary`, `--rf-accent`, `--rf-ink`, etc. In Rust map those names to `slint::Color` using the same dark/light/dynamic palette values (put a `token_color(name, dark, dynamic)` helper in vm.rs mirroring `ui/theme.slint`; or `Theme` global only exists inside the UI instance — either compute in Rust and put in VM, or expose via binding. Simpler: Rust computes per `settings.theme`==Dark and `dynamic_color`). Chart bucket colors in `StorageBreakdown.buckets[i].color` are hex strings from `StorageBucketKey::meta()` (`#FF9800`, `#9C27B0`, `#00C853`, `#FB8C00`, `#5E6E82`, `#7E57C2`, `#8E8A94`, `#D32F2F`) → parse hex to `slint::Color`.
   - Thumbnails: `Assets.thumbs: [image]` — collect unique image files from `assets/images` (8 jpgs; seed `image_url` is like `/src/assets/images/<file>.jpg`), load once at startup via `slint::Image::load_from_path` (or `load_from_embedded` via `slint::include_images!` — check `Cargo.toml`/build.rs; `load_from_path` is simplest for desktop, path relative to crate or exe; compute the assets dir from `CARGO_MANIFEST_DIR` at compile time via `env!("CARGO_MANIFEST_DIR")` for desktop, or embed with `include_bytes!`). Keep a stable `Vec<String> filenames` → index map; `thumb-index` = index if node.image_url basename matches, `-1` if no thumb or if `settings.thumbnails_enabled == false`/view is a list row that shouldn't show thumbs? (Views decide via `has-thumb`; prototype shows thumbnails only when `thumbnailsEnabled` — encode by setting `-1` when disabled.)
   - `AppVm`: `route`, `title` (topBarTitle mapping from `App.tsx` lines 618-637), `show-outer-topbar` (`route != home/browser/ferry/settings`), `dark` (true — theme is always dark per prototype; or settings.theme == Dark), `dynamic` (settings.dynamic_color), `sidebar-locations` (Internal storage → route "browser" location `root:internal` active when home or browser@root; SD card disabled; Cloud and network → route remote if remote_enabled else settings), `sidebar-pinned` (pinned folders limited to 5: `favorite_nodes(nodes, pinned_ids).filter(kind==Dir)`), `storage-percent = 68`, `storage-label = "41.2 GB free"` (see `ProNavigation.tsx` / `SidebarView`), `storage-side-title = "Internal"`, `pending-transfers = count(incoming.status==Pending)`, `remote-enabled`, `modal-any` = any of prompt/bulk/conflict/picker/compress/properties visible.
   - Sub-VMs per contract: `HomeVm` (storage card, legend, categories, tools, recent, buckets/breakdown — spec in `SecondaryViews.tsx` HomeView), `FavoritesVm`, `BigFilesVm` (thresholds from `BIG_FILE_THRESHOLDS` + active id + files via `logic::big_files` + summary), `SearchVm` (filters All/Folder/Image/Document/Code/Archive/Media, results via `search_nodes`), `TrashVm`, `ArchivesVm` (kind==Archive && backend!=Trash), `RecentVm` (local files !hidden sorted modified_at desc), `BrowserVm` (`dual`, `primary`/`secondary` `BrowserPaneVm` via a pane builder: tabs on primary only (`has-tabs`), crumbs from `get_breadcrumbs`, items from `list_children` (+ archive subdir case), view-mode/density/sort/show-hidden, selected counts/labels (`"3 selected · 1.2 MB"`, check `BrowserPane.tsx`), status-left/right, empty-title/detail, can-* flags, page index/count for phone pagination), `InspectorVm` (visible only when `route==browser && !dual` on desktop; `has-node`, `node`, `props: [PropertyVm{label,value,mono}]`, checksum, computing, section-title), `OperationsVm`, `FerryVm`, `RemoteViewVm`, `SettingsVm`, `SnackbarVm`, `PromptVm`, `BulkVm`, `ConflictVm`, `PickerVm` (folder options: all non-trash dirs with depth + selection, `selected-id`/`selected-path`, confirm-label "Copy here"/"Move here"), `CompressVm`, `PropsVm` (rows + digest via `compute_preview_digest`), `PreviewVm` (kind: image/text/code/hex/archive/folder/... spec in `QuickPreviewModal.tsx`; `lines`, `hex-rows` via `format_hex_dump`, `archive-rows`, zoom/rotation/page/labels, `error-label`).
   - Default/empty values for structs when hidden: always construct full structs (no Option) — e.g. `NodeVm` empty default with `thumb-index: -1`, colors `transparent`.
3. `src/app.rs` — UI glue:
   - `pub fn run_desktop() -> Result<(), slint::PlatformError>`: `let ui = AppWindow::new()?;` build `Rc<RefCell<AppState>>` + `Rc<Vec<slint::Image>>` thumbs (load once); `sync(&ui, &state, &thumbs)`: `ui.global::<VmStore>().set_vm(vm); ui.global::<Assets>().set_thumbs(ModelRc::new(VecModel::from(thumbs))); ui.global::<Theme>().set_dark(...); ...set_dynamic(...)`.
   - `let ui_weak = ui.as_weak(); ui.global::<AppActions>().on_action(move |name: SharedString, arg: SharedString, arg2: SharedString, flag: bool| { ... mutate state; sync(ui_weak.unwrap(), ...); });` — note `sync` must run on the UI thread (callback already runs there).
   - `snackbar-action` → undo + dismiss; `snackbar-dismiss` → hide. Timers: `slint::Timer` every ~320ms ticking jobs + incoming when active, plus snackbar auto-dismiss after 5s; call `sync` only when something changed.
   - `on_close_requested`, window title etc. optional.
   - Keep the dispatcher as a single `match name.as_str()` covering every action in `UI_CONTRACT.md` + `bigfiles-threshold`; unknown → `eprintln!` in debug.
4. `src/main.rs` — `fn main() -> Result<(), slint::PlatformError>`: default desktop `rfa_ui::app::run_desktop()` (behind `#[cfg(feature = "desktop")]` or always since host builds use desktop feature; on android see WP-9 notes — for now keep a `#[cfg(target_os = "android")]` stub or `slint::android::` entry if trivial). Also plan a `--screenshot <route> <out.png> [--width W --height H] [--light] [--modal <kind>] [--view grid] [--select <id>]` mode: `i_slint_backend_testing::init_integration_test_with_mock_time()` (API in `i-slint-backend-testing` 1.19.1; verify: `slint::testing::init_integration_test_with_mock_time()` is re-exported by the `slint` crate when the testing backend is enabled — check the crate source in `~/.cargo/registry` in Codespace or docs), construct `AppWindow`, apply state overrides, `sync`, `window.show()?`, process events, `let snap = window.take_snapshot()?;` → `SharedPixelBuffer<Rgba8Pixel>` → encode PNG with the `png` crate (add `[target.'cfg(not(target_os = "android"))'.dependencies] png = { version = "0.17", default-features = false }` or `image` with png only) → write file. This mode is needed for visual diff; it is **not yet implemented or proven**.
5. `src/lib.rs` — add `pub mod vm; pub mod store; pub mod app;` (order matters only for name resolution; `include_modules!()` is already at crate root).

### Step 4. Compile + test in Codespace (full crate)
```powershell
git add <explicit paths>   # never git add -A; delete ui/_allcheck.slint first
git commit -m "rfa-ui: ..."
git push origin rust-rewrite
```
Then in Codespace (script template in `06-build-and-verify.md`):
`cargo test -p rfa-ui --lib` (55+ tests) and `cargo check -p rfa-ui --features desktop` / `cargo build -p rfa-ui --features desktop --bin rustyfiles`.
Note: `build.rs` compiles `ui/app.slint` so `cargo check` now covers all Slint files too (the isolated script is faster for Slint-only iteration).
Fix Rust compile errors (expect: Slint generated struct fields require ALL fields in Rust initializers — `..Default::default()` works for Slint-generated structs; `ModelRc` construction; `SharedString::from(String)` / `.into()`; `slint::Color`; callback closure `move` captures; `Rc<RefCell<...>>` borrow conflicts when calling `sync` inside a borrow — scope borrows carefully).

### Step 5. Visual diff
- Screenshot each route at 1280x800 and 412x915; compare with `proto-shots/*.png` (15 refs: `r1-desktop-list.png`, `r1-desktop-grid-dark.png`, `r1-desktop-dual-pane.png`, `r2-desktop-dual-pane.png`, `r2-desktop-preview.png`, `r2-mobile-home.png`, `pro_phone_home.png`, `pro_phone_selection.png`, `pro_phone_settings.png`, `pro_phone_transfers.png`, `pro_tablet_workspace.png`, `m3_home_light.png`, `m3_big_files.png`, `r3-settings-chart-dark.png`, `r3-settings-chart-light.png`).
- Polish spacing/colors; never introduce raw hex in views (except VM-provided chart colors).

### Step 6. Behavior pass
Modals (mkdir/rename prompts, bulk rename preview/apply, conflict policy queue, folder picker copy/move, compress/extract, properties), ferry (pairing/accept/decline/queue/send), trash (restore/delete/empty), undo/redo, settings toggles, search, big-files threshold, snackbar with UNDO, job pause/resume/cancel.

### Step 7. Wrap-up
- Android target check (`cargo check -p rfa-ui --target aarch64-linux-android` if NDK available — see WP-1/WP-9; otherwise note as unverified).
- README for `crates/rfa-ui`, cleanup, final commit, open PR on `rust-rewrite` (do NOT merge to `main`).

## Things that already went wrong (learn from this)
- Parallel Nemotron subagents hit HTTP 429 after writing files; files were written but unverified. Do not trust "done" without compiling. Do not rely on subagent `gh` PATH; orchestrator runs the checks.
- `icons.slint` from the agent was broken (multi-line strings, impure function, overriding Path's `stroke-width`). Now generated by `scripts/gen-icons.mjs`; don't hand-edit it.
- `theme.slint` needed `pure` on `bg()` for use in bindings (commit `757061d`). Any global helper function called from a property binding must be `pure` and must not modify globals.
- `cs-slint-check.ps1` runs the compile through the Codespace SSH tunnel, which has dropped twice; if it hangs/fails on upload, re-run (or push + compile in CodeSpace directly).
- `crates/rfa-ui/src/logic.rs` + `seed.rs` currently carry uncommitted compile fixes (see top); re-run `cargo test -p rfa-ui --lib` after the next push to confirm they compile.
- The MCP server's `get_project_state` lists `expectedFiles` (vm.rs/store.rs/app.rs present? app.slint still placeholder? `_allcheck.slint` left behind? main.rs mentions screenshot?) — use it as a quick go/no-go checklist.
