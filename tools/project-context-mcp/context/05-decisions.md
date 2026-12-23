# Decisions log (append-only; newest at bottom)

- 2026-12-22 — **Branch strategy**: base `rust-rewrite` on `f868bbe` (Android Rust workspace); copy `main`'s prototype into `prototype/` for reference; never touch `main`.
- 2026-12-22 — **Slint version**: pin `=1.19.1` everywhere (matches WP-1/WP-9 spikes). Use `default-features = false` + explicit features.
- 2026-12-22 — **Architecture**: Rust owns state/logic/view-model; Slint is pure presentation via single `AppVm` struct. Globals `VmStore`, `Assets`, `AppActions` avoid property threading; one global `action(name, arg, arg2, flag)` callback is the only view→Rust channel.
- 2026-12-22 — **Icons**: Lucide (ISC) SVG path data → `IconPaths.path(name)` + `AppIcon inherits Path`. File-type thumbnails are text chips (label/bg/fg from VM) or photos via `Assets.thumbs`.
- 2026-12-22 — **Data**: port prototype demo dataset/logic to Rust (`seed.rs`, `logic.rs`, `ops.rs`) rather than wiring the unfinished Android backend; real backend integration is a later step. `compute_sha256_hex` uses prototype's FNV-1a fallback (not real SHA-256).
- 2026-12-22 — **Testing/screenshots**: use `i-slint-backend-testing` with `renderer-software` and `take_snapshot()` headlessly for visual diff against `proto-shots`.
- 2026-12-23 — **Subagents**: only NVIDIA Nemotron models (`ultra-550b-a55b` default). Orchestrator writes the contract + coordinates; subagents implement + verify via `scripts/cs-slint-check.ps1` and Codespace builds. Only one agent holds the push lock at a time; commits stage explicit paths.
- 2026-12-23 — **Codespace build loop**: local Windows has no Rust; each build = local commit+push → Codespace `git fetch && git reset --hard origin/rust-rewrite && cargo ...`. For Slint-only iteration use `cs-slint-check.ps1` (no push).
- 2026-12-23 — **Project memory**: MCP server `tools/project-context-mcp` holds overview/architecture/pitfalls/tasks/decisions/progress; next agent must call `get_project_state` first and update tasks/progress when done.

- 2026-12-23 - **Icons generator**: `scripts/gen-icons.mjs` regenerates `ui/icons.slint` from lucide-static SVGs (79 icons; pure `path()`; AppIcon inherits Path's built-in stroke-width). Reason: hand-written agent output had multi-line strings / impure function / stroke-width override that failed Slint compile.
- 2026-12-23 - **View files need real Slint rewrite/cleanup**: Nemotron-written views are JSX-like pseudo-Slint and fail compile; next model should fix mechanically or rewrite per prototype component + proto-shots, compiling per file (`cs-slint-check.ps1 -Entry <file>.slint`). Do not trust subagent "verified" claims.
- 2026-12-23 - **Handoff snapshot**: all remaining work and gotchas written into `01-progress.md` so a new model can resume without the old chat.
