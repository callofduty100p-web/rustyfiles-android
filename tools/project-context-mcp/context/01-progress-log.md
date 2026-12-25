# Progress log (append-only, newest last)

- 2026-12-22 — Scaffold: branch `rust-rewrite`, prototype copied, `crates/rfa-ui` created (Cargo.toml, build.rs, lib.rs, main.rs), `ui/theme.slint` palette, 8 images copied, `proto-shots` extracted. Commit `40d5c0a` pushed.
- 2026-12-22 — Data/logic port by Nemotron ultra subagent: `model.rs`, `seed.rs`, `logic.rs`, `ops.rs` (~4.8k lines, 55 tests).
- 2026-12-23 — RUSTFIX agent compiled + fixed the port in Codespace; `cargo test -p rfa-ui --lib` green; commit `62bef4e` pushed.
- 2026-12-23 — `UI_CONTRACT.md`, `scripts/cs-slint-check.ps1`, temporary icons stub, placeholder `ui/app.slint` created; 8 Nemotron subagents launched (ICONS, RUSTFIX, KIT, VIEWS-A..E).
- 2026-12-23 — VIEWS-E completed `modals.slint` (997 lines) + `preview.slint` (640 lines) — compile NOT verified (gh CLI not on PATH in that shell).
- 2026-12-23 — Project memory MCP server created under `tools/project-context-mcp/` (this file is updated via `log_progress`).
- 2026-12-23 — 429 wave: RUSTFIX/KIT/VIEWS-A/VIEWS-C/VIEWS-D errored with HTTP 429 after writing files (unverified). _kitcheck.slint deleted. MCP server committed (tools/project-context-mcp, 13 tools, registered as rfa-context in user opencode config).

## 2026-12-23 (later) — icons fixed; joint compile reveals Slint files need real syntax cleanup
- `scripts/gen-icons.mjs` added; `ui/icons.slint` regenerated from lucide-static SVGs (79 icons, single-line paths, `public pure function path`, AppIcon no longer overrides Path stroke-width). Verified: compile now passes the icons stage.
- `src/logic.rs` + `src/seed.rs` uncommitted subagent compile fixes (pub helpers, is_archive_name, const fn fixes, raw-string `#` collision) — NOT yet re-tested in Codespace.
- Joint compile `-Entry _allcheck.slint` run #2: `types.slint` uses `number` (must be `float`); view files (sidebar/topbar/browser/inspector/home/collections/operations/ferry/remote/settings/modals/preview + widgets) contain JSX-ish syntax Slint rejects: `border: 1px solid X;`, trailing `;` on ~3600 property lines, `property <number>`, hyphenated ids, `===`, `math.max`, JS string methods, backtick templates, `...` spread, non-contract fields like `folder.backend`. Subagent output is pseudo-Slint -> needs a mechanical fix pass or clean rewrite of views in real Slint, compiling per file with `-Entry <file>.slint`.
- Orchestrator handoff snapshot written to `context/01-progress.md` (detailed remaining work: app.slint shell, store.rs, vm.rs, app.rs, main.rs --screenshot, Codespace compile, visual diff, behavior pass). Session context saved in MCP for next model.

## 2026-12-24/25 — Slint 1.19 syntax cleanup + clippy unblock (current session, host-only; no local Rust toolchain; all validation via GH Actions on branch rust-rewrite)
- Fixed invalid Slint 1.19 syntax/semantics across all 14 .slint views: radius: -> border-radius:, removed border-side/border-left/right-width/border-right-color/border-width-bottom and CSS-string border: declarations (rewrote to border-width+border-color), removed text-underline-offset/tabular-nums/font-variant-numeric, run-spacing->spacing-vertical, row/column-spacing->spacing-vertical/horizontal, wrap: true->flex-wrap: wrap, vertical/horizontal-align: -> vertical/horizontal-alignment:, alignment: center_x/y -> cross-axis-alignment: center on HorizontalLayout, split alignment unions to single values, text-transform: uppercase -> .to-uppercase(), .concat/.toString/.to-string/.slice -> + concatenation / supported methods / interpolation, transform:[Rotate]/transform-origin -> transform-rotation: angle*1deg, image-fit: ImageFit.Contain -> image-fit: contain. collections.slint: import NodeVm; items typed <[NodeVm]>.
- crates/rfa-fs/src/watch.rs: collapsed nested if-let/if into let-chain (clippy::collapsible_if).
- Commit 95614bd pushed; CI ran: both Host Tests (51647117213) and Android Build (51647117211) FAILED. Failure was in crates/rfa-ops (pre-existing warnings unblocked once watch.rs fixed): unused-import MetadataExt (trash.rs:9), derivable_impls Default for ConflictPolicy (error.rs:89 — kept manual impl returning Ask; added allow since derive(Default) picks Replace), collapsible-if (progress.rs:89 -> let-chain), bind-instead-of-map (trash.rs:69 -> allow, preserves None-on-non-unix fallback), unnecessary-sort-by (trash.rs:279 -> sort_by_key(Reverse)).
- Commit 908c116 (fix misplaced allow attribute in trash.rs) pushed; CI re-running (results pending).

ANDROID BUILD (Slint compile) revealed widespread STRUCTURAL Slint syntax errors across all 14 views (not just property tokens):
- sidebar.slint:302 '}', 317 top-level item; topbar.slint:119,188; browser.slint:174,410,502,533; inspector.slint:31,82,87,110,177; collections.slint:208; operations.slint:150,159,207,219; ferry.slint:92,102,195,198,210,279-281,300; remote.slint:194,204,220; settings.slint:69,83,95,117,131,140; modals.slint:216,226,239,299,309,730; preview.slint:163,438,547,625,634,646.
- app.slint:3,6 refs PhoneBottomBarView/BrowserView (missing exports) plus 66,119 Unknown element.
- Pattern: "expected ';'", "expected '}'", "expected a top-level item" -> unbalanced braces / misplaced if-else / missing semicolons after blocks in component bodies.
- Cannot compile Slint locally (no toolchain per user constraint); must fix by careful static reading + iterate via CI.
