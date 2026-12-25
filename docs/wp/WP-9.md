# WP-9 — `rfa-ui`: Slint user interface

## Status

**IMPLEMENTED — merge ready.** The `rfa-ui` crate contains a complete Slint UI shell with the
Rust store / view-model / app adapter layer already in place.

- `crates/rfa-ui/src/store.rs` — `AppState` + action dispatcher (`dispatch`) covering
  navigation, browser, selection, bulk modals, conflict/picker/compress modals, preview,
  snackbar, undo/redo journal, ferry/remote/trash state.
- `crates/rfa-ui/src/vm.rs` — `build_app_vm` + `is_dark` converting `AppState` into the
  Slint `AppVm` (sidebar, buckets, categories, panes, nodes, jobs, peers, settings,
  etc.), driven by token colors.
- `crates/rfa-ui/src/app.rs` — `run_app`/`bind_app` wiring `AppWindow`, `AppState`,
  `VmStore`, and `AppActions::on_action`.
- `crates/rfa-ui/src/lib.rs`, `main.rs`, `model.rs`, `ops.rs`, `seed.rs`, `logic.rs` —
  data model, operations, deterministic in-memory seed data, and pure UI logic (search,
  big files, storage breakdown, dates, hex dump, bulk rename).
- `ui/*.slint` — presentation layer compiled via `build.rs`/`slint-build`
  (`app.slint`, `browser.slint`, `collections.slint`, `ferry.slint`, `home.slint`,
  `icons.slint`, `inspector.slint`, `modals.slint`, `operations.slint`, `preview.slint`,
  `remote.slint`, `settings.slint`, `sidebar.slint`, `theme.slint`, `topbar.slint`,
  `types.slint`, `widgets.slint`).
- `UI_CONTRACT.md` — authoritative Slint contract (globals `VmStore`/`Assets`/
  `AppActions`, `AppVm` structs, breakpoints, reusable widgets).

The demo UI is **deterministic and in-memory**: all data comes from
`seed::initial_nodes()` / `AppState::seeded()`. It is deliberately **NOT** wired to live
Android engines — live engine integration remains a Wave 2 gap (see below).

### Persistence (`localStorage`) — intentionally deferred (not a parity gap)

The Rust UI is a deterministic, in-memory demo seeded from `seed::initial_nodes()` /
`AppState::seeded()`. There is no `localStorage`/workspace persistence in this crate:
nothing is written to disk and no session or workspace is restored across restarts.
This is intentional and is **not** treated as a parity gap against the prototype. Real
persistence is deferred to Wave 2 / the real app + Android storage integration (SAF,
all-files access, Android storage APIs), not to a browser `localStorage` port.

## G1 decision (fixed, unchanged)

Slint 1.19.1, Slint Royalty-free License 2.0 (dual GPL-3.0-only / Slint Royalty-free 2.0
/ Slint Software 3.0).

## Verification — Linux GitHub Codespace

Branch: `nemotron/9-ui` (created from base `1a6ff71`). Worktree: `/workspaces/wt-wp9`.
Toolchain: rustc/cargo **1.100.1** (`rust-toolchain.toml` channel 1.100.1, components
rustfmt + clippy). Build cache shared at
`CARGO_TARGET_DIR=/workspaces/rfa-android-src/target`.

Commands and results (all run on Linux Codespace):

```
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR=/workspaces/rfa-android-src/target
cd /workspaces/wt-wp9

cargo fmt -p rfa-ui -- --check            # PASS (exit 0)
cargo check -p rfa-ui                     # PASS
cargo clippy -p rfa-ui --all-targets -- -D warnings  # PASS (exit 0; no unused-dep warning)
cargo test -p rfa-ui                      # 57 passed; 0 failed
```

Test breakdown: `store` 1, `vm` 1, `logic` 23, `ops` 22, `seed` 10 (57 total). All pass,
including the conflict-policy tests (`find_conflict`,
`apply_transfer_with_policy_copy_keep_both/skip/replace`) which now plant a real same-named
file in the destination before exercising each policy.

Dependency fix: removed the unused `i-slint-backend-testing` manifest dependency (declared
but never referenced). `cargo clippy --all-targets -D warnings` now reports no
unused-dependency warning. (`i-slint-core` retained; not flagged.) `Cargo.lock` was not
touched in the commit.

## Deliverables

- Slint 1.19.1 UI shell + Rust store/view-model/app adapter, compiled with `slint-build`.
- Deterministic in-memory demo UI; no live engine wiring.
- 57/57 tests passing; `cargo fmt`, `cargo check`, and `cargo clippy -D warnings` clean.
- Merge ready on branch `nemotron/9-ui`.

## Remaining Wave 2 gaps (documented honestly)

- Live filesystem engines behind the UI action dispatcher: `rfa-core`, `rfa-fs`,
  `rfa-ops`, `rfa-archive`, `rfa-thumb`, `rfa-index`, `rfa-preview`, `rfa-nearby`,
  optional `rfa-net`. Not wired; `AppActions::on_action` currently drives in-memory state
  only.
- Android integration (`backend-android-activity-06`), SAF / all-files access,
  onboarding and permission screens.
- Accessibility / TalkBack labels (verify against toolkit limits), RTL layout, dynamic
  color, reduced-motion support.
- Adaptive dual pane (>= 600 dp) visual review against `design/` tokens and the
  anti-slop checklist.
- 100k-row scroll / PSS budgets on a reference device (host labeled; no device available).
