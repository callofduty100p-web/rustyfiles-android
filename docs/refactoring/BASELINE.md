# BASELINE — Stage 1 behavior to preserve, measurements, test plan

*Stage 1 baseline · 2026-12-26 · recorded before any refactor. Never claim a command passed unless
run; this file separates commands actually run in Stage 1 from attributed historical CI/doc evidence
and explicitly unavailable device/release measurements.*

## 1. Environment

- **Host**: GitHub Codespace `shiny-spoon-r7r79q6479w435xg5`, Linux (x86_64), Android device/emulator
  **not available**.
- **Repo/worktree**: `/workspaces/wt-refactor`, branch `refactor/stage1-audit`, commit `4c5fbaf`
  (clean working tree at start; note local `rust-rewrite` is 4 commits ahead at `051a1b4` — verified
  by `git merge-base`/`git log`).
- **Toolchain**: `rustc 1.100.1 (20ddd0179 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`
  (`rust-toolchain.toml` pins 1.100.1, targets `aarch64-linux-android`, `x86_64-linux-android`).
- **Build cache/disk**: shared `CARGO_TARGET_DIR=/workspaces/rfa-android-src/target` (~13 GB existing
  artifacts); disk headroom during Stage 1 was tight (~1.0–2.6 GB free); no `cargo clean`, no
  background jobs started. This constrained running heavy workspace builds/lints.
- **Android SDK/NDK/Gradle/device**: no APK built or installed here; Gradle not run; no emulator.
  `gh` CLI unauthenticated so CI run logs/open issues/PRs were not queried.
- **Date of record**: 2026-12-26.

## 2. Commands and results

### 2.1 Commands actually run in Stage 1 (verified)

| Check | Command | Result | Notes / existing failures |
|---|---|---|---|
| Formatting | `CARGO_TARGET_DIR=/workspaces/rfa-android-src/target cargo fmt --all -- --check` | **PASS** (exit 0) | Ran on `4c5fbaf`; no formatting diff |
| Metadata/deps | `cargo metadata --no-deps --format-version 1` | **exit 0**, warning | `warning: profiles for the non root package will be ignored` for `crates/rfa-ui/Cargo.toml` (its `[profile.release]` is ignored); removed on `rust-rewrite` `85c5799` |
| Unit tests (lightweight) | `CARGO_TARGET_DIR=/workspaces/rfa-android-src/target cargo test -p rfa-api --offline` | **PASS**: 11 passed, 0 failed, 0 ignored, 0 doc tests (exit 0) | 7.57 s compile; warm target dir |
| Git/worktree | `git status --short --branch`; `git log`; `git merge-base`; `git diff --stat 4c5fbaf..rust-rewrite` | Informational | Branch clean; `rust-rewrite` ahead by 4 commits (`85c5799`, `31a66c4`, `a3ac93b`, `051a1b4`); diff touches README, rfa-net/rfa-ui manifests, rfa-ui store/tests, WP docs |
| Tree counts | `grep -rn "#\[test\]" crates`; `grep -rn "#\[ignore" crates` | Informational | 581 `#[test]` occurrences, 12 `#[ignore]` occurrences (includes tests after `f7e25a8`; not executed here) |
| Lockfile duplicates | Python parse of `Cargo.lock` | Informational | 820 packages, 66 duplicated crate names (examples in AUDIT) |

### 2.2 Not run in Stage 1 (why + manual check)

| Check | Command (manual check) | Why not run | Existing documented result (attributed, NOT re-verified) |
|---|---|---|---|
| Workspace clippy | `cargo clippy --workspace --all-targets -- -D warnings` | Heavy build/disk headroom on shared target; Stage 1 read-only baseline | README/PROGRESS: passed on `f7e25a8` (host CI run `51846762836`); do not treat as current-tree proof |
| Workspace tests | `cargo test --workspace` | Same; 581 test markers across crates/Slint build | README/PROGRESS historical: 545 passed, 0 failed, 13 ignored on `f7e25a8`; current tree has additional WP-9 tests, not run here |
| Net feature tests | `cargo test -p rfa-net --features net` | Same | Historical README/WP-13: passed on earlier branch, not re-run here |
| Release bench core | `cargo test --release -p rfa-core --test bench -- --ignored` | Heavy release build/disk | Historical README: passed on `f7e25a8`; no Linux baseline file in `bench/baselines/` (only `host-windows-x86_64.json`); CI gate has no `host-linux-x86_64.json` |
| Dependency audit | `cargo deny check` | Not installed/network+disk not risked; config read only | Historical README/PROGRESS says passed on `f7e25a8`; `deny.toml` has 4 documented advisory ignores and `multiple-versions = "warn"` |
| Android cross-check | `cargo check --target aarch64-linux-android --workspace` and `--target x86_64-linux-android --workspace` | No NDK setup in Stage 1; disk | Historical README: Android Build Check run `51846762849` on `f7e25a8`; workflow silently falls back to six pure crates if NDK absent |
| Android build + lint | `cd android && ./gradlew assembleDebug lint` (or `:app:assembleDebug :app:lintDebug`) after `cargo ndk ...` native build | No Android SDK/NDK/APK workflow; Gradle not run; no device | `docs/wp/WP-8.md` historical Windows debug APK 12.4 MB and debug `.so` sizes; release host build failed; current tree has no built APK |
| Firebase Test Lab | Dry run then owner-approved `--execute` (see `docs/FIREBASE_TESTLAB.md`) | Deferred; requires APK and owner quota approval | None (deferred) |

> **Existing failure/warning baseline:** `cargo fmt --all -- --check` passes; `cargo metadata` emits
> the ignored non-root profile warning at `4c5fbaf`; code audit logs urgent bugs separately (DL-1
> data loss, SEC-1 JNI HashMap race, BUG-1..10 in `AUDIT.md` §7). Later phases must add no new
> failures or warnings and must preserve or fix (via approved bug tracks) existing ones.

## 3. Performance / memory / size baseline

All device/release measurements below are **UNAVAILABLE in Stage 1** (no APK, no emulator/device,
no release build performed). Do not invent numbers. Use the manual checks to establish them on a
named device/emulator with a release build before comparing phases.

| Metric | Stage 1 result | Manual check instructions |
|---|---|---|
| Cold start time | **Unavailable** (no APK/device) | Build release APK (`android/build-native.ps1 -Profile release` or future Gradle task) and install on named device/emulator; `adb shell am force-stop dev.rustyfiles.android && adb shell am start -W dev.rustyfiles.android/.MainActivity` (repeat ≥5, record median and device/OS/build type) |
| Idle memory (PSS) | **Unavailable** | With app open/idle: `adb shell dumpsys meminfo dev.rustyfiles.android` (capture total PSS + native heap; record device/OS) |
| Peak memory (PSS) | **Unavailable** | Run heavy listing/copy then `dumpsys meminfo`; on rooted/emulator use `adb shell am dumpheap`/Android Studio profiler if available; record scenario and build type |
| APK / AAB size | **Unavailable in Stage 1**; historical WP-8 note: debug APK 12,981,592 bytes (12.4 MB) on Windows host, not re-measured | `ls -l android/app/build/outputs/apk/debug/app-debug.apk` and release AAB/APK after build; record build variant/hash |
| Native library size per ABI | **Unavailable in Stage 1**; historical WP-8 debug `.so`: arm64-v8a 6,487,448 B, x86_64 6,453,496 B (Windows host) | Build debug+release native libs for `arm64-v8a`/`x86_64`; `ls -l` each `librfa_android.so`; compare per ABI and build type |
| 10,000-file folder listing | **Unavailable** (no device; host bench not re-run) | Create 10k-file dir (e.g. emulator `adb shell` loop or host fixture), time `rfa-core` pipeline/listing on device via app/bench harness, record p50/p95 over ≥5 runs; host proxy: `cargo test --release -p rfa-core --test bench -- --ignored` |
| Large tree scan (search/index) | **Unavailable** | Generate deep/large tree on device, trigger index scan, record wall time/entries/peak RSS via `dumpsys meminfo`; host `cargo test --release -p rfa-index --test ...` if present (check benchmarks available) |
| Large file copy | **Unavailable**; host `rfa-ops` bench exists but ignored | Copy e.g. 1–2 GB generated file in disposable dir on device, record throughput and peak PSS, verify cancellation/resume; host `cargo test --release -p rfa-ops --test bench -- --ignored` |
| Scroll jank on long lists | **Unavailable** (no UI on Android APK; desktop UI not benchmarked) | After Android Slint wiring exists: `adb shell dumpsys gfxinfo dev.rustyfiles.android framestats` while scrolling 10k list; record janky frames/percentile; or host visual check of desktop UI only (not a substitute) |
| Host baseline JSON | No Linux baseline committed; `bench/baselines/host-windows-x86_64.json` exists (977 B) | Run host harness (`bench/rfa-bench`) on Linux and commit baseline only via owner-approved phase; `ci/host-tests.yml` gate expects `bench/baselines/host-linux-x86_64.json` |

**Manual device/emulator check prerequisites (for every Stage 3 PR claiming UI/Android behavior):**
named AVD/device model + Android version; release/debug build mode explicitly labeled; APK hash;
`adb logcat` saved for crashes/ANRs; destructive file operations only on generated fixtures in a
disposable directory/emulator; record commands and results in the PR. Firebase Test Lab remains a
completion-stage, quota-consuming check requiring explicit owner approval (see
`docs/FIREBASE_TESTLAB.md`); its Robo test cannot verify Slint UI, SAF picker, MANAGE_EXTERNAL_STORAGE,
scoped storage or operation correctness.

## 4. Behavior to preserve / test plan

### 4.1 Preserved behaviors (target: unchanged unless owner-approved)

- **Listing/navigation/sorting**: progressive batched listing, metadata fill, cancellation of
  superseded generations, arena ordering/natural sort/Turkish collation, tabs/dual-pane UI state,
  snapshots (`rfa-core`, `rfa-api` specs).
- **File operations**: copy/move/delete/rename/mkdir, conflict policies (`Ask` default, `Replace`
  staged swap, `Skip`, `KeepBoth`), pause/resume/cancel, progress throttle, cross-volume verification
  before source delete (behavior flawed in DL-1 — fix in separate track; preserve intended contract),
  journal success/failure/reconcile, undo/redo actions.
- **Trash**: per-volume trash move/restore/list/empty/capacity; restore never silent overwrite (BUG-4
  fix track); preserve metadata fields unless schema approved.
- **Archives**: streaming list, open entry, extract with path sanitization (zip-slip/symlink
  destination safe), compress/convert/edit, limits/password/cancel; preserve `Format` and public
  error behavior.
- **Thumbnails**: bounded image decode, byte-bounded memory/disk caches with checksums, atomic disk
  writes, priority/coalescing/cancel, low-memory release, placeholder visuals.
- **Index/search**: SoA name index, Turkish/Unicode matching, glob/prefix/substring/fuzzy ranking,
  bounded results, incremental crawl/watcher, `RFAIDX01` persistence (v1 compatibility or approved
  migration).
- **Preview**: bounded image/text/code window, encoding detection, line tokenization, archive
  summary, `ExternalHandoff` classification.
- **Ferry/nearby**: protocol v1 semantics, TLS 1.3 mutual auth, trust/pairing, loopback protocol
  behavior, `Platform`/`JobHost` hooks.
- **Network**: feature-gated `rfa-net` read/list/stat/rename/remove/mkdir, explicit Unsupported for
  writes/pubkey/FTPS, zeroized/redacted credentials.
- **Seeded desktop UI**: all navigation/selection/modals/bulk-rename/compress/archive/trash/undo/
  redo/ferry/remote/settings actions and `AppVm` projection (WP-9 tests; golden VM once added).
- **Android shim**: JNI symbol names/signatures, SAF/volume/permission/keyboard/clipboard/FGS/
  provider behavior (bug fixes separate; no wire break in refactor phases).

### 4.2 Existing tests by crate (evidence: files verified; not all run in Stage 1)

| Area | Existing test files / count markers | Stage 1 status |
|---|---|---|
| `rfa-api` | unit tests in `src/lib.rs` (11 tests) | **Ran**: 11 passed |
| `rfa-core` | `tests/{alloc_budget,bench,pipeline,property_sort,snapshot}.rs` | Not run in Stage 1 (historical CI green claim) |
| `rfa-fs` | `tests/{bench,direct,odd_names,saf,volumes,watch}.rs` | Not run |
| `rfa-ops` | `tests/{bench,fault_injection,kill_recover,odd_names}.rs` + unit tests | Not run |
| `rfa-archive` | `tests/archive_tests.rs`, `fixtures.rs`, `benches/archive_bench.rs` + ~3000 lines unit tests in `lib.rs` | Not run |
| `rfa-thumb` | `tests/bench.rs` + unit tests in modules | Not run |
| `rfa-index` | unit/property tests (crawl/search/persist etc.) | Not run |
| `rfa-preview` | unit tests (encoding/highlight/image_view/lib/text; WP-11 reports 12) | Not run |
| `rfa-nearby` | `tests/loopback.rs` + unit tests (WP-10 reports 18 total) | Not run |
| `rfa-net` | unit tests (1 default; 23 with `net` per WP-13) | Not run |
| `rfa-android` | `tests/host_bridge.rs` (19 `#[test]` markers) + module tests | Not run |
| `rfa-ui` | unit tests in store/vm/logic/ops/seed (WP-9 reports 57; `rust-rewrite` adds parity tests) | Not run |

### 4.3 Characterization tests to add first (per phase; before move/rewrite)

1. **CLI/CI dependency guard** (Phase 1): assert allowed/forbidden path edges and no cycles over
   `cargo metadata`.
2. **JNI boundary** (Phase 2): golden codec vectors, self-test report over fake backend, panic-guard
   unit tests, export symbol/signature diff check; keep all 19 host bridge tests.
3. **Net/keystore** (Phase 3): feature-off compiles without net deps; mock Keystore injection;
   secret redaction/zeroize tests; no `rfa-android` in `rfa-net` metadata.
4. **Ops conflicts/trash** (Phase 4): conflict policies over fake non-`std::fs` backend; direct-only
   trash error; API re-export parity; keep fault/odd-name/kill-recover tests.
5. **Journal schema** (Phase 5): v1 journal fixture round-trip/kill-recovery; version rejection;
   multi-backend undo routing fake backend id 7.
6. **Archive split** (Phase 6): public API/reexport compatibility, path traversal/symlink-destination
   tests, malformed fixtures, cancellation, limits; archive list/extract/compress benchmarks.
7. **UI module split** (Phase 7): golden `build_app_vm` for seeded state; dispatch smoke for every
   action; keep 57 UI tests relocated.
8. **`rfa-app` extraction** (Phases 8–9): copied UI tests + golden VM equality + seeded fixture
   byte/ID parity; dependency rules; no live I/O in fixture.
9. **Bug tracks**: regression tests reproducing DL-1 (Skip/KeepBoth file+dir cross-volume), SEC-1
   concurrency stress (if host-testable), BUG-1 SAF URI/doc-id mapping with fake bridge, BUG-2
   >1280-entry cancel, BUG-3 malformed index bounds, BUG-4 restore race/no-replace, DL-2 undo-replace,
   BUG-6 panic guard — written **before** each bug fix in its separate branch.

### 4.4 Gate rule

Later phases must add none of: new compiler/clippy warnings, failing tests, ignored tests without
reason, new panics/unsafe without `SAFETY`, dependency-rule violations. Median performance regression
>5% across repeated runs on an affected path blocks the phase unless the owner accepts it in writing.
For every phase/PR record: branch, commit, files, commands with actual results, before/after numbers
(or explicit "not measured — why"), risks, rollback, and `PROGRESS.md` update. Until an Android
build/device check exists in CI, device verification remains a manual, explicitly named check.
