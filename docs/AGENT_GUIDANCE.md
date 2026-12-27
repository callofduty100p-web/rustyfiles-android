# Engineering Reference — RustyFiles for Android

Read `AGENTS.md` and `docs/refactoring/MASTER_PROMPT.md` first. This file is the quick reference for the workspace, architecture, build/test commands and review bar. Last updated 27 Dec 2026. The original work-package prompts remain in `plan/tasks/` and their notes in `docs/wp/` as history; current work uses packages P0–P14 in `MASTER_PROMPT.md`.

## Workspace map

| Path / crate | Responsibility |
|---|---|
| `rfa-api` | Frozen shared types, traits and channel protocol. No deps, `#![forbid(unsafe_code)]`. Source of truth for contracts |
| `rfa-app` | Real-storage facade (`RealFs`: bounded listings, text previews, volume stats; worker service `RealService`) — read-only current mode |
| `rfa-core` | Entry arena, sorting, listing pipeline, tab state, snapshots |
| `rfa-fs` | DirectFs, SafFs, volumes, watchers, volume stats |
| `rfa-ops` | Copy, move, trash, undo journal, job state/errors |
| `rfa-archive` | Archives as folders |
| `rfa-thumb` | Thumbnails and byte-bounded caches |
| `rfa-index` | Names index and search |
| `rfa-preview` | Quick preview / text / hex |
| `rfa-nearby` | Ferry device-to-device transfer (QUIC) |
| `rfa-net` | SFTP/FTP/FTPS and future network protocols, feature-flagged |
| `rfa-android` | JNI bridge and platform helpers (SAF, volumes, jobs, permission checks, global refs, JNI exports) |
| `rfa-ui` | Slint 1.19.1 app: `AppState`, view-models, app bootstrap, worker-backed real mode |
| `android/` | Thin Java platform adapter, manifest, resources, Gradle app |
| `design/`, `docs/design/` | Design tokens, component/screen specs, `DESIGN_BRIEF.md` |
| `docs/wp/`, `docs/repair/`, `docs/refactoring/` | Per-WP notes, repair audit, refactor stage docs + owner prompt |
| `bench/`, `scripts/`, `.github/workflows/` | Benchmarks, gates, icon generator, CI |
| `plan/` | Original WP prompts and `tasks.json` (historical) |

## Architecture rules

- **UI → worker → engine:** the UI sends commands on bounded channels; workers return events; Slint receives them with `slint::invoke_from_event_loop` (or a timer poll on the UI thread). The UI thread never touches disk, network, hashing or image decoding. **Current implementation note:** `rfa-app::RealService` uses a dedicated `rfa-real-io` thread with `std::sync::mpsc` channels (unbounded); moving it to bounded channels and one shared small worker pool is a required follow-up before heavy workloads.
- **Arena, not copies:** lists read `rfa-core` through a virtual model / arena handles. No heap object per row, no name copies per row. Draw only visible rows; redraw only on real changes; batch listing events.
- **Cancellation:** every command carries a generation and `CancelToken`. A new navigation cancels the previous listing; stale events are dropped. Leaving a screen cancels its work.
- **Providers:** every storage provider implements `FsBackend` and reports capabilities (rename, random read, watch). Hide actions the provider cannot do. SAF/document URIs are text `Location`s — never assume a file path.
- **Threads and memory:** one small shared worker pool sized to the phone; no per-feature pools. Network runtimes start on first use and stop after. Every cache is byte-bounded and droppable on low-memory; decode images at display size; stream files in chunks.
- **Viewer registry:** format detection lives in one `detect(name, first_bytes, mime) -> ViewerKind`; new formats do not touch the explorer.
- **Smooth scrolling (explicit feature):** long lists render through Slint `ListView` / arena-backed virtual models (only visible rows), with kinetic touch fling and fixed row heights; no UI-thread I/O, no per-row allocations, throttled/cancelled thumbnail work during fast scroll, scroll position kept per tab/folder; 60 FPS and < 1% janky frames target.
- **JNI/packaging:** `rfa-ui` statically links `rfa-android` (single `librfa_ui.so`); `link_jni_exports()` keeps JNI symbols. No panic across FFI; `catch_unwind` requires `panic = "unwind"`. `unsafe` lives in `rfa-fs` and `rfa-android`, each block with a `// SAFETY:` comment; the only exception is the documented `AndroidApp` pointer bootstrap in `rfa-ui::android_main` (`#[allow(unsafe_code)]`).
- Detailed low-RAM/build requirements and targets are in `MASTER_PROMPT.md` §4 and §7.

## Build and test

| Command | Purpose |
|---|---|
| `cargo fmt --all -- --check` | Formatting gate |
| `cargo clippy --workspace --exclude rfa-ui --all-targets -- -D warnings` | Lints gate on a plain Termux host (CI runs the full workspace, including `rfa-ui`) |
| `cargo test --workspace --exclude rfa-ui` | Host tests on a plain Termux host (also `cargo test -p rfa-net --features net`; CI runs the full workspace) |
| `cargo test --release -p rfa-core --test bench -- --ignored` | Release bench test |
| `cargo deny check` | Licence/advisory gate |
| `cargo check -p rfa-ui --lib` | Needs Java/Android SDK (Slint Android backend build script); fails on plain Termux |

- **Local vs CI:** pure Rust crates (`rfa-api`, `rfa-core`, `rfa-fs`, `rfa-ops`, `rfa-index`, `rfa-android`, `rfa-mock`, `rfa-app`, etc.) build and test locally. `rfa-ui`, the APK and emulator smoke need GitHub Actions (`host-tests.yml` on PR/push to main or dispatch via PR; `android-build.yml` and `android-apk.yml` have `workflow_dispatch`; `android-ui-smoke.yml` is manual `workflow_dispatch` with the APK workflow `run_id`) or an environment with Java/Android SDK + NDK.
- **Never claim a check passed unless you ran it.** Include the command and result; name the device and label emulator numbers. If a check cannot run, say why and give a manual check.
- Release profile and size/speed targets: `MASTER_PROMPT.md` §4, §7; existing bench assets live in `bench/`.

## Contracts and change requests

- `crates/rfa-api` is the frozen source of truth; `docs/CONTRACTS.md` is a summary. After freeze, a change needs an approved CR.
- Need a contract or root-workspace change? Stop, copy `docs/cr/TEMPLATE.md` to `docs/cr/NNN-short-title.md` (what, why, affected crates, migration), report `CONTRACT REQUEST: <what> / <why> / <which crates>`, and never edit another crate to work around it.
- The lead owns root `Cargo.toml`, `Cargo.lock`, the Android manifest/Gradle files, shared interfaces and `docs/refactoring/`. Freeze interfaces before parallel work; the lead merges and verifies the combined result.

## Design and review bar

- Follow `docs/design/DESIGN_BRIEF.md` and load `.opencode/skills/ui-design` only for UI work. Identity: rust-orange accent, warm charcoal/ivory neutrals, dense professional file-manager layout, subtle purposeful motion, Material 3 Android behaviour with a custom signature.
- Every screen needs default, pressed/focused, selected, disabled, loading, empty, error, permission-revoked and offline states with realistic fixture content. 48 dp minimum touch targets, AA contrast, tabular size/date columns, light + dark + dynamic-colour fallback, RTL, font scaling up to 200%.
- Anti-slop failures: purple/neon/glass gradients, stock templates, emoji/mixed icon packs, card-grid dashboards, lorem ipsum, inconsistent tokens, missing states, under-sized targets, decorative scroll motion.
- **Reviewer checklist:** only owned paths changed; rules followed; tests meaningful and acceptance commands honestly run; numbers measured on a named device; contracts untouched or CR landed; `docs/wp/` note complete; UI matches design brief and all states; evidence IDs cited. Return **PASS** or **FAIL** with file:line findings; a reviewer does not edit code.
- Reporting format and package acceptance are in `MASTER_PROMPT.md` §8.
