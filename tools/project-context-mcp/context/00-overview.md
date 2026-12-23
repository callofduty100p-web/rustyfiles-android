# RustyFiles Pro — Rust + Slint rewrite: overview

> Read this first, then call `get_project_state`, `get_contract`, `get_pitfalls`, `get_tasks`.
> If you are NOT the orchestrator (you were spawned to do one piece), also read the "Rules for any agent" section at the bottom.

## Mission
- The React/Vite prototype in `prototype/` ("RustyFiles Pro", dark-first Material 3 file manager) is the **final product specification** — visual look and behavior.
- Rewrite it as a **Rust + Slint 1.19.1** app in crate `crates/rfa-ui`, on branch `rust-rewrite` of repo `callofduty100p-web/rustyfiles-android`.
- Start point: commit `f868bbe` (Rust Android workspace at `crates/rfa-*`: rfa-api, rfa-core, rfa-fs, rfa-index, rfa-mock, rfa-nearby, rfa-thumb, rfa-android). That backend is the long-term real backend, but the UI app currently uses the prototype's demo dataset + logic ported to Rust so the visual/behavioral result matches the prototype.
- **Do not touch `main`.** All work goes on `rust-rewrite` (in `C:\Users\Sharif\rf-rust` locally, mirrored at `/workspaces/rfa-android-src` in Codespace `shiny-spoon-r7r79q6479w435xg5`).

## User requirements (verbatim intent)
1. "the prototype is the final product. i want the protype written in rust." — visual fidelity first: "i just want the visual look will be like that prototype".
2. Rust owns state, logic and view-model; Slint files are pure presentation driven by one `AppVm` struct.
3. Use the Rust ecosystem freely (Slint 1.19.1, regex, etc.).
4. Subagent model policy: only **NVIDIA Nemotron** models via the `subagent` tool: `nvidia/nvidia/nemotron-3-ultra-550b-a55b` (default for everything), `nvidia/nvidia/nemotron-3-nano-omni-30b-a3b-reasoning` (tiny tasks). No kimi/glm/qwen/opencode models. User also said: "you wont be orchestrator always" — any agent must be able to resume from these docs.
5. Token economy: delegate mechanical work to Nemotron subagents with tight specs; keep the orchestrator's context small; subagents report compactly.

## Hard repo rules (from `docs/AGENT_GUIDANCE.md`, WP-1, WP-9)
- `#![forbid(unsafe_code)]` in `rfa-ui` (no unsafe anywhere in UI code).
- UI thread never does disk I/O, network or decoding directly in the real app; prototype demo data is in-memory. (Thumbnails are loaded through Slint's image loader; acceptable for the demo.)
- Slint pinned to `=1.19.1` (`default-features = false`), features listed in `crates/rfa-ui/Cargo.toml` (std, compat-1-18, image-default-formats, accessibility; desktop host adds backend-winit + renderer-femtovg + renderer-software; Android target uses backend-android-activity-06).
- Desktop/testing host deps (non-Android): `i-slint-core` (image-decoders), `i-slint-backend-testing` (=1.19.1, renderer-software) for headless screenshots via `slint::testing::init_integration_test_with_mock_time()` + `window.take_snapshot()`.
- Crate is auto-included in the workspace via `members = ["crates/*"]`.
- Local machine (Windows) has **no cargo/rustc**. Builds/tests run in the Codespace (see `06-build-and-verify.md`). Node 24 + npm are available locally.
- `prototype/` is reference only; don't "fix" it.

## Current architecture (short)
```
prototype/                     React source of truth (reference only, committed on rust-rewrite)
crates/rfa-ui/
  Cargo.toml  build.rs         slint-build compiles ui/app.slint
  UI_CONTRACT.md               authoritative Slint VM/global/action contract
  src/
    lib.rs                     include_modules!() + module declarations + theme/viewport consts
    model.rs seed.rs logic.rs ops.rs   pure Rust port of prototype lib/*.ts (DONE, 55 tests)
    vm.rs store.rs app.rs      (TO WRITE) state, AppState -> AppVm, action dispatcher, thumbnail loading
    main.rs                    (TO WRITE) desktop entry + --screenshot mode
  ui/
    theme.slint                Theme global: full M3 palette + token(name) resolver
    icons.slint                IconPaths + AppIcon (84 Lucide icons -> Slint path commands)
    types.slint                VM structs + globals VmStore / Assets / AppActions
    widgets.slint              RfButton, IconButton, RfTextField, ToggleSwitch, Segmented, FileChip, SectionLabel, Badge, EmptyState
    sidebar.slint topbar.slint browser.slint inspector.slint home.slint collections.slint
    operations.slint ferry.slint remote.slint settings.slint modals.slint preview.slint
    app.slint                  AppWindow shell (still the placeholder until integration agent replaces it)
  assets/images/*.jpg          the 8 prototype photos
tools/project-context-mcp/     this MCP server (project memory)
scripts/cs-slint-check.ps1     sync ui/ to Codespace + compile it in an isolated minimal Slint crate
```

Data flow: `store.rs` (mutable state) → `vm.rs::build_vm(&AppState) -> AppVm` → `ui.global::<VmStore>().set_vm(vm)`; thumbnails → `ui.global::<Assets>().set_thumbs(...)`; Slint views call `AppActions.action(name, arg, arg2, flag)` (single global callback) → `src/app.rs` dispatcher mutates state, pushes undo/journal, sets snackbar, then re-syncs the VM.

## Rules for any agent (including non-orchestrator)
1. **Ground truth = files + git.** Call `get_project_state` and read the actual files you will touch; docs may be a few minutes stale.
2. **Only edit files you own** (see your task / `get_tasks` ownership). Never edit another agent's file; if a shared file must change, report it as a needed change instead.
3. **Never run `git push` unless you hold the push lock** (the orchestrator grants it; multiple concurrent pushes cause non-fast-forward). Commit with explicit paths only (`git add <paths>`), never `git add -A` (other agents write concurrently).
4. **Verify, don't assume.** Slint: run `powershell -ExecutionPolicy Bypass -File scripts\cs-slint-check.ps1 -Entry <file>.slint -Tail 100` from the repo root (it syncs `crates/rfa-ui/ui` to the Codespace and runs `cargo check`). Rust: commit explicit paths, push (if you hold the lock), then run the Codespace cargo command in `06-build-and-verify.md`.
5. **Contract is authoritative**: view files only read `VmStore.vm` (plus their own props where the contract allows, e.g. `BrowserPaneView.pane`), only emit `AppActions.action(...)` names listed in `UI_CONTRACT.md`. If you need a new field/action, add it to `UI_CONTRACT.md` in the same change (or report it).
6. **No hallucinated Slint syntax or APIs** — see `03-pitfalls.md` (verified facts from slint 1.19.1 source). When unsure, prefer the simplest construct that compiles and check with the script.
7. **No secrets, no invented facts about the real Android crates.** rfa-ui is standalone demo-fidelity.
8. Report back compactly: files + line counts, compile/test status (actual output), deviations, open issues.
