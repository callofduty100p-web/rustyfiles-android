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
