# MIGRATION — Stage 1 old-to-new map and ordered phases

*Stage 1 proposal · 2026-12-26 · **not approved, not started**. Stage 3 must not begin until the
owner approves Stage 1, Stage 2 adversarial review completes, and each phase is separately approved.
No phase below changes production code in Stage 1.*

Per MASTER_PROMPT: one approved phase per branch `refactor/<phase>-<name>` and one draft PR; owner
merges; stop after each phase. Each phase leaves the app working, adds characterization tests
first, moves/extracts before rewriting, and records before/after commands and benchmarks in the PR.
A median performance regression over 5% across repeated runs blocks a phase unless the owner accepts.

> **Base prerequisite (owner decision).** `refactor/stage1-audit` is at `4c5fbaf`, while local
> `rust-rewrite` is 4 commits ahead (`051a1b4`) and already removes the ignored `rfa-ui` release
> profile, gates `rfa-api` behind `rfa-net`'s `net` feature, and adds WP-9 parity tests **(verified)**.
> Rebase future phase branches onto `rust-rewrite` `051a1b4` (or explicitly choose `4c5fbaf`) before
> Phase 1; otherwise Phase 1 must redo `85c5799`.

## 1. Out-of-band bug/security/release tracks (NOT mixed into refactor phases)

Per MASTER_PROMPT rule 6 and "Release readiness" these are logged separately. They need explicit
owner approval and their own branches/PRs (preferred prefixes `fix/<id>-<name>` /
`release/<item>-<name>`), with regression/characterization tests first. **DL-1 is critical data
loss — do not distribute builds before it is fixed or mitigated.**

| Track | Items (see `AUDIT.md` §7, `RISKS.md`) | Why separate |
|---|---|---|
| `fix/dl-1-cross-volume-move-skip` | **DL-1**: cross-volume move + `Skip`/`KeepBoth` deletes source or verifies wrong destination (`rfa-ops/src/operations.rs:813-848`, `328-340`, `615-630`) | Data loss; urgent; do not fold into structural refactor |
| `fix/jni-saf-thread-safe` | **SEC-1** `Bridge.java` unsynchronized `SESSIONS`/`nextSession`; **BUG-1** `saf://` open_fd mismatch + missing document IDs; **BUG-7** SAF rename parent/returned URI, grant release flags, provider read-only mode | Boundary correctness/security; needs device/emulator verification |
| `fix/dl-2-undo-replace` | **DL-2** copy-undo deletes replaced destination without restoring original; **BUG-5** delete undo `trash_id`, hardcoded `BackendId(1)`, cancelled job state, lost job errors | Data-loss/undo correctness |
| `fix/fs-direct-cancel-deadlock` | **BUG-2** `DirectFs::fill_metadata` deadlock on cancelled large listing | Hang/ANR; timing-sensitive; add >1280-entry cancel test |
| `fix/index-load-bounds` | **BUG-3** unchecked section bounds/counts on index load; **BUG-9** non-atomic save, dead `persist` feature, roots placeholder | Malformed-file panic/OOM; persistence robustness |
| `fix/trash-restore-noreplace` | **BUG-4** trash restore check-then-rename race / symlink `exists()`; direct-only trash contract; JSON `.trashinfo` claim | Silent overwrite risk; needs no-replace rename |
| `fix/boundary-panic-strategy` | **BUG-6** no `catch_unwind` in JNI exports; `panic=abort` vs `EventBus::catch_unwind`; choose/verify panic strategy | Safety invariant; cross-cutting decision |
| `release/android-target-api-36` | targetSdk/compileSdk 35 → API 36; Play deadline; see `RISKS.md` official refs | Release readiness; separate approved phase |
| `release/android-16kb-pages` | NDK/AGP/linker 16 KB page flags + `zipalign -c -P 16`/`llvm-objdump` verification + 16 KB emulator/device check | Release readiness |
| `release/android-signing-r8-symbols` | Real release signing/Play App Signing config (no secrets in repo), R8/lint policy, `ndk.debugSymbolLevel`/symbol upload, Gradle cargo-ndk task + Linux CI build/APK/lint | Release readiness |
| `release/android-fgs-allfiles` | `dataSync` `onTimeout` + 6h/24h handling, notification update lifecycle/`POST_NOTIFICATIONS` runtime request, FGS start rules; `MANAGE_EXTERNAL_STORAGE` Play declaration/demo or side-load decision (G1.6) | Release readiness/policy |
| `feature/android-ui-wiring` | Wire Slint Android UI + `rfa-app` + `rfa-android` + live engines + SAF/Ferry/network integration (current Wave 2 gap; `MainActivity` only self-test) | Missing product feature/integration, not refactor |

## 2. Old-to-new map

| Existing | Action | Target | Rationale (evidence) |
|---|---|---|---|
| `crates/rfa-api` (traits/types/protocol) | KEEP (changes only by approved CR) | `rfa-api` | Frozen contracts; zero deps, `forbid(unsafe_code)`; all engine crates depend inward on it |
| `crates/rfa-core/src/{arena,sort,sink,pipeline,snapshot,tabs,memory}.rs` | KEEP | `rfa-core` | Focused platform-neutral crate with SoA/bench tests; no border changes needed; fix poison/overflow handling only if needed via bug track |
| `crates/rfa-fs/src/{direct,saf,volumes,util}.rs` | KEEP | `rfa-fs` | Separate backends; `DirectFs`/`SafFs` implement `FsBackend`; keep `watch.rs`; split `watch` internals only if a phase needs it; fix bugs out-of-band |
| `crates/rfa-fs/src/watch.rs` | KEEP | `rfa-fs::watch` | Inotify/poll watcher already isolated; no new crate |
| `crates/rfa-ops/src/operations.rs` duplicate `create_undo_action`/`create_redo_action` (lines 1038-1218) | REMOVE | `journal::{create_undo_action,create_redo_action}` | Dead duplicate; `lib.rs` re-exports journal versions; `#[allow(dead_code)]` verified |
| `crates/rfa-ops/src/conflict.rs` (`std::fs` resolve) | REFACTOR | `rfa-ops` over `FsBackend` | Uses `Path::exists`/`remove_dir_all` bypassing backend; SAF conflict policies broken; Phase 4 |
| `crates/rfa-ops/src/trash.rs` (`std::fs`, JSON `.trashinfo`) | ADAPT / KEEP explicit direct-only | `rfa-ops::Trash` documented direct-path capability; SAF returns `Unsupported` | Trash/journal are direct-host today; do not over-abstract; schema/format changes gated by tester-data policy |
| `crates/rfa-ops/src/journal.rs` (`PathBuf`, bincode v1) | ADAPT (conditional schema break) | Backend-aware `Location` entries + versioned migration | Undo/redo hardcode `BackendId(1)`; schema v2 only if owner approves/defines tester data migration; Phase 5 |
| `crates/rfa-ops/src/lib.rs OperationsEngine` | ADAPT | expose job result/error to `rfa-app` | Job thread discards `OpError`; Phase 4/`rfa-app` |
| `crates/rfa-archive/src/lib.rs` (5978 lines) | MOVE/EXTRACT (modules inside crate) | `rfa-archive/src/{api,list,stream,extract,compress,convert_paths,limits}.rs` (+ existing `own`, `parwrite`, `zipwrite`, `edit`, `convert`, `rar`, `iso`, `volume`, `names`, `timeconv`, `tr`) with unchanged public re-exports | 3000-line god production file mixes formats; pure module split preserves API/tests; Phase 6 |
| `crates/rfa-archive/src/{edit,zipwrite,convert,own,parwrite,pardeflate,volume,rar,iso,stream,names,limits,timeconv,tr}.rs` | KEEP | same paths | Separate concerns already; only move helpers as part of lib split; no behavior change |
| `crates/rfa-thumb/src/media_bridge.rs MediaBridgeExt` | KEEP (trait-only) | `rfa-thumb` | Video/audio/APK extraction is documented stub; implementing is feature work, not refactor; clean lock/unwrap panics in bug track/cleanup |
| `crates/rfa-thumb` caches/worker | KEEP; panic/poison cleanup via bug/cleanup | `rfa-thumb` | Bounded caches/pool already separated; no new crate |
| `crates/rfa-index` `persist` feature | REMOVE (or make default/gated consistently) | `rfa-index` | Declared feature unused; comment says default on; cleanup Phase 10 (or bug track) |
| `crates/rfa-index/src/{index,search,matchers,crawl,persist,watcher,build,types}.rs` | KEEP | `rfa-index` | Already modular; bounds/atomic-save fixes out-of-band |
| `crates/rfa-preview` | KEEP | `rfa-preview` | Focused bounded preview crate; depends on `rfa-archive` for listing (acceptable domain edge) |
| `crates/rfa-nearby` | KEEP | `rfa-nearby` | Upstream port isolated behind traits; no Android dependency; Android wiring is feature track |
| `crates/rfa-net` `AndroidKeystore` + `rfa-android` optional dep | EXTRACT / REFACTOR | `rfa-net` keeps `Keystore` trait + `FakeKeystore`; Android implementation moved to `rfa-android` adapter (behind feature, inward dependency on `rfa-net` trait) or injected via closure/trait; `rfa-net` has no dependency on `rfa-android` | Fixes wrong-way dependency `rfa-net → rfa-android`; Phase 3; feature `net` stays default-off |
| `crates/rfa-net` runtime-per-call / whole-file read | KEEP behavior in refactor; flag for later | `rfa-net` | Changing runtime/streaming is performance/behavior work, not needed for dependency inversion; record risk; do not silently rewrite |
| `crates/rfa-android/src/jni_backend.rs` exports + `NativeBackend` + `ShellBackend` | MOVE/EXTRACT | `rfa-android/src/jni/{mod,exports,refs,exception}.rs`; `platform/{mod,jni_backend,native}.rs`; `bridge.rs`, `shell.rs`, `codec.rs`, `events.rs`, `callbacks.rs` | Separate unsafe JNI ABI/panic guard from host-testable adapter logic; Phase 2; no wire/behavior change |
| `crates/rfa-android/src/jni_backend.rs` exports panic behavior | REFACTOR (safety) | `catch_unwind` guard at every export (panic strategy decision) | No panic across foreign boundary; **BUG-6**; may be merged with boundary phase only if owner treats safety invariant as part of it, otherwise separate track |
| `crates/rfa-android` `nativeShutdown` export | KEEP (confirm) | `rfa-android` | No Java declaration; JNI name lookup; comment says tools/tests; verify external use before removal |
| `android/app/src/main/java/**` Java shim (Bridge/MainActivity/JobService/RfaProvider) | KEEP (behavior); split/comments cleanup only | same paths | Current Java shim is ~304 lines; fixes in out-of-band tracks; wiring in feature track; do not rewrite to Kotlin |
| `android/build-native.ps1` | ADAPT (release track) | Gradle/cargo-ndk task usable on Linux/CI, pinned NDK, platform 29, 16 KB aware | Manual PowerShell-only build; release readiness track |
| `crates/rfa-ui/src/{store,vm,ops,seed,logic,model}.rs` | MOVE/EXTRACT | Phase 7: split each into submodules inside `rfa-ui`; Phase 8–9: move application state/reducer/domain operations into `rfa-app`, keep Slint view state/VM in `rfa-ui`; seeded fixture moves to `rfa-app` fixture backed by `rfa-mock` | 1345–1591-line god files; UI owns app logic + duplicates ops; needs UI→app boundary; behavior of seeded demo preserved |
| `crates/rfa-ui/ui/*.slint`, assets, `UI_CONTRACT.md` | KEEP | `rfa-ui/ui` | Presentation contract unchanged; verify `UI_CONTRACT.md` exclusions |
| `crates/rfa-ui` `desktop` feature + ignored `[profile.release]` | REMOVE | `crates/rfa-ui/Cargo.toml` | Redundant/dead config; profile warning verified; removal may already be on `rust-rewrite` (`85c5799`) once rebased |
| New `crates/rfa-app` | EXTRACT (new crate, one only) | `rfa-app` | Shared host-testable application layer for desktop + Android; owns state/jobs/services; strict inward deps; Phases 8–9 |
| `crates/rfa-mock` | KEEP; ADAPT seed fixture | `rfa-mock` | Dev/test only; provide deterministic fixture backend for seeded UI after extration |
| `ci/host-tests.yml`, `ci/android-build.yml` | REMOVE (owner confirm) | — | Stale duplicates not referenced by Actions; cleanup Phase 10 |
| `.github/workflows/{host-tests,android-build}.yml` | ADAPT | Keep workflows, add dependency-rule check, x86_64/workspace coverage, honest NDK/platform pin | Phase 1; no silent crate drop; no behavior change |
| `bench/`, `scripts/`, `design/`, `tools/` | KEEP | same | Dev tooling; `bench/rfa-bench` has own Cargo.lock; no refactor needed |
| `prototype/`, `spikes/` | KEEP pending owner decision (REMOVE/archive later possible) | — | Reference only; duplicate assets; not app code; do not delete without owner |

## 3. Ordered structural phases (each proposed; none started)

Common prerequisites for every phase: owner approval of Stage 1 + Stage 2 `REVIEW.md`; base commit
rebased per above; owner approval of that phase; `git status` clean; baseline checks recorded in PR.
Common baseline checks in every phase: `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`,
`cargo test -p rfa-net --features net`, release host bench (`cargo test --release -p rfa-core --test
bench -- --ignored`), `cargo deny check`, and for Android-touching phases `cargo check --target
aarch64-linux-android --workspace` + `x86_64-linux-android` and (once available) Gradle
`assembleDebug`/`lint`. Results are recorded per PR; this Stage 1 proposal has **no phase commands
run** (Stage 3 not authorized).

### Phase 1 — `01-ci-dependency-guardrails`

- **Objective:** Make the baseline reproducible and enforce architecture dependency rules before
  structural edits.
- **Prerequisites:** Owner approval; base commit decision; confirm historical CI run IDs or run
  fresh on branch.
- **Files / symbols:** `.github/workflows/host-tests.yml`, `.github/workflows/android-build.yml`,
  new small `scripts/check-deps.py` (or shell) reading `cargo metadata --no-deps`; `PROGRESS.md`.
  No production source files.
- **Characterization tests first:** Add dependency-rule check covering R1–R8 of current graph
  (including expected `rfa-net → rfa-android` currently allowed until Phase 3, then flip); assert
  no cycle. Add CI step for `cargo test -p rfa-android` if not already covered by workspace tests
  (verify in PR); ensure Android workflow checks both target triples or fails loudly when NDK is
  absent instead of silently dropping crates.
- **Changes:** CI/config only; pin NDK/linker API 29 consistently with `minSdk 29`/`build-native.ps1`;
  keep existing checks; no dependency upgrades.
- **Tests / baseline commands (pending Stage 3; record results in PR):** host checks above + new
  dependency check + Android `cargo check` both targets; expected all green on base.
- **Benchmarks / before-after numbers:** none affected; record that no benchmark change expected.
- **Acceptance criteria:** CI runs the full intended workspace/Android check set without silent
  fallback, dependency check fails on an injected forbidden edge, existing checks remain green, no
  production code diff.
- **Rollback:** revert CI/config commit; no runtime impact.
- **Risks:** CI runner lacks NDK/Slint Linux deps; keep timeout/disk limits; do not enable expensive
  emulator jobs in this phase.
- **Commit message:** `ci: add dependency-rule guardrails and align android checks`
- **`PROGRESS.md` update:** mark Phase 1 status per PR result; owner approval field.
- **Branch:** `refactor/01-ci-dependency-guardrails`

### Phase 2 — `02-android-boundary-split`

- **Objective:** Isolate the JNI ABI/unsafe boundary and panic guards from host-testable adapter
  code; no wire or Java behavior change.
- **Prerequisites:** Phase 1; owner decision on panic strategy (**BUG-6**: unwind + `catch_unwind` at
  every export vs audited abort). If safety invariant is owner-approved as separate track, keep this
  phase pure-move and merge panic guard from `fix/boundary-panic-strategy`.
- **Files / symbols:** `crates/rfa-android/src/lib.rs`, `jni_backend.rs`, `global_ref.rs`,
  `exception.rs`, `bridge.rs`, `shell.rs`, `codec.rs`, `events.rs`, `callbacks.rs`,
  `crates/rfa-android/tests/host_bridge.rs`; optional module moves under `src/jni/` and
  `src/platform/`; no Java file changes.
- **Characterization tests first:** Preserve all 19 existing `host_bridge.rs` tests and codec/
  exception/ref-count tests; add unit tests for any newly extracted pure functions (self-test
  report formatting over fake backend, panic-guard wrapper behavior without JVM where possible,
  `EventBus` listener isolation), golden codec vectors for escaped fields/page headers.
- **Changes:** Move JNI exports and `unsafe(no_mangle)` items into `jni/exports.rs`, refs into
  `jni/refs.rs`, Java exception mapping into `jni/exception.rs`; make every export a thin wrapper
  with catch-unwind guard if approved; keep `NativeBackend`/`ShellBackend` and `AndroidBridge`
  semantics identical; document SAF/wire invariants (bugs stay out-of-band).
- **Tests / baseline commands (pending):** host checks; `cargo test -p rfa-android`; clippy/fmt;
  `cargo check --target aarch64-linux-android -p rfa-android`; manual diff check for JNI symbol names
  (`Java_dev_rustyfiles_android_Bridge_*`) and signatures.
- **Benchmarks:** none affected; if `rfa-android` builds a bench later, record; state no host perf
  path changed.
- **Acceptance criteria:** same exported symbol names/signatures and Java method table; all tests
  and clippy/fmt pass; every `extern "system"` export has panic containment (if approved) and
  `// SAFETY:` for any new unsafe; no behavior change.
- **Rollback:** revert the phase commit; Java/native wire unchanged so APK still links.
- **Risks:** dashboard mismatch in JNI names; avoid renaming exports; confirm `jni` crate version
  pinned; `rfa-android` host tests don't exercise live JVM (manual device check remains).
- **Commit message:** `refactor(android): split JNI boundary and guard panic exits`
- **`PROGRESS.md` update:** log phase status, tests, branch/PR.
- **Branch:** `refactor/02-android-boundary-split`

### Phase 3 — `03-net-keystore-decouple`

- **Objective:** Remove `rfa-net`'s dependency on the Android adapter and make keystore injection
  inward-facing.
- **Prerequisites:** Phases 1–2; owner approves moving Android keystore implementation into
  `rfa-android` (adapter implementing `rfa-net::Keystore`, naming-only dependency on `rfa-net`
  default features) or adding a narrow `rfa-api` keystore trait by CR. Confirm no external callers
  of `AndroidKeystore` outside `rfa-net` tests (verified none in repo).
- **Files / symbols:** `crates/rfa-net/Cargo.toml`, `crates/rfa-net/src/lib.rs`,
  `crates/rfa-net/src/keystore.rs`, `crates/rfa-net/src/credentials.rs`; `crates/rfa-android/src/*`
  (new keystore adapter module, optional feature); `UPSTREAM.md` if any upstream-affecting note;
  `.github/workflows/host-tests.yml` dependency check expectation flip.
- **Characterization tests first:** Keep `rfa-net` feature-off compile test (`NET_FEATURE_ENABLED`
  false) and feature-on `FakeKeystore` round-trip/redaction tests; add a host test that a mock
  `Keystore` can be injected into `NetBackend`/credential resolution without Android types; assert
  `rfa-net` manifest has no `rfa-android` dependency.
- **Changes:** Move `AndroidKeystore<B: NativeBackend>` glue out of `rfa-net` into `rfa-android`
  (or implement `Keystore` over an injected bridge trait); keep `AndroidKeystore`'s stub behavior
  unchanged (errors explicit); no network protocol changes.
- **Tests / baseline commands (pending):** host checks incl. `cargo test -p rfa-net` and
  `--features net`; clippy both feature sets; dependency rule check; no Android behavior test
  available until real server/device.
- **Benchmarks:** none; note `net` remains default-off and binary-size diff still unmeasured.
- **Acceptance criteria:** dependency graph has no `rfa-net → rfa-android` edge; `net` feature
  still gates network symbols/deps; all tests pass; no secret leakage in Debug/Display tests.
- **Rollback:** revert commit; feature flag default off limits impact.
- **Risks:** rfa-android→rfa-net trait edge pulls credential types; ensure default `rfa-net`
  features don't pull tokio/russh into adapter; alternatively use CR keystore trait in rfa-api.
- **Commit message:** `refactor(net): inject keystore instead of depending on android adapter`
- **`PROGRESS.md` update:** record dependency rule change and commands.
- **Branch:** `refactor/03-net-keystore-decouple`

### Phase 4 — `04-ops-backend-neutral`

- **Objective:** Remove host `std::fs` decisions from backend-neutral operation/conflict paths and
  dead duplicate action builders, without changing on-disk journal/trash formats.
- **Prerequisites:** Phase 1; **DL-1 fix track merged or rebased first** (same files); owner confirms
  trash remains direct-only in refactor scope; no schema change in this phase.
- **Files / symbols:** `crates/rfa-ops/src/operations.rs` (remove duplicate `create_undo_action`/
  `create_redo_action`; route conflict policy through `backend.stat`/`remove`/rename; collect
  child names without lossy UTF-8 if safe), `crates/rfa-ops/src/conflict.rs`, `lib.rs` re-exports,
  `tests/{fault_injection,odd_names,kill_recover,bench}.rs`.
- **Characterization tests first:** Existing 67 non-ignored `rfa-ops` tests plus add tests for
  conflict policies on a fake non-`std::fs` `FsBackend`: Skip/KeepBoth/Ask/Replace do not call host
  `Path::exists`; trash returns `Unsupported` for non-direct backend; duplicate builder removal does
  not change re-exported API.
- **Changes:** `resolve_conflict` operates on `Location` + backend metadata (no `std::fs`);
  operations stop using `Path::exists`; `Trash`/`Journal` remain `std::fs` but gain explicit
  direct-path guard and documentation (no format change); remove duplicate functions; job error
  channel addition deferred to `rfa-app` phase to keep scope small.
- **Tests / baseline commands (pending):** workspace checks; `cargo test -p rfa-ops`; clippy/fmt;
  fault-injection and odd-name tests; dependency rule (rfa-ops stays rfa-api only).
- **Benchmarks:** `rfa-ops` copy/move host benchmark (ignored) before/after; >5% median regression
  blocks unless accepted.
- **Acceptance criteria:** no `std::fs` in conflict-resolution/operation decision paths; SAF-like
  fake backend conflict policies behave correctly; existing tests pass; journal v1 file unchanged.
- **Rollback:** revert commit; no on-disk format change.
- **Risks:** subtle behavior change for `Replace` staging with fake backend; preserve staging
  semantics and tests; avoid touching DL-1 logic beyond rebasing on its fix.
- **Commit message:** `refactor(ops): resolve conflicts through FsBackend and drop dead builders`
- **`PROGRESS.md` update:** log commands/benchmarks.
- **Branch:** `refactor/04-ops-backend-neutral`

### Phase 5 — `05-journal-location-schema` (conditional)

- **Objective:** Make journal/undo/redo backend-aware (`Location`/`BackendId`) instead of
  `PathBuf` + hardcoded `BackendId(1)`, with an explicit versioned migration or reset policy.
- **Prerequisites:** Phase 4; **owner answer to tester-data question**; approval of schema break
  cost/migration path; DL-2 fix track coordinated (undo semantics).
- **Files / symbols:** `crates/rfa-ops/src/journal.rs` (`JournalEntry`, `JOURNAL_VERSION`,
  `load_entries`, `persist`, `reconcile`), `crates/rfa-ops/src/operations.rs` (`execute_undo`,
  `execute_redo`, `create_*_action`), `tests/kill_recover.rs`, new v1 fixture test.
- **Characterization tests first:** Capture current v1 journal fixture/round-trip/kill-recovery;
  add tests reading a v1 journal after change, rejecting newer versions clearly, and routing undo
  to recorded backend id (fake backend id 7). Test no silent data loss on unsupported version.
- **Changes:** If testers hold data: bump `JOURNAL_VERSION` to 2, include backend id/Location in
  entries, implement v1→v2 migration (or keep v1 reader for direct/back-end-1 entries); if no
  tester data: document break and wipe/invalidate old journal on open; keep temp+rename atomic
  persist.
- **Tests / baseline commands (pending):** workspace checks; rfa-ops tests; clippy/fmt; migration
  fixture test.
- **Benchmarks:** replay journal persist/load timing before/after; no >5% median regression.
- **Acceptance criteria:** multi-backend undo routes to correct backend; v1 policy explicit and
  tested; kill_recover passes; no schema change without owner sign-off.
- **Rollback:** keep v1 reader; if format changed, revert commit (old build ignores/records
  unsupported version if implemented; document rollback data impact).
- **Risks:** tester data loss if migration wrong; require dry-run migration and backup copy in
  tests; do not combine with unrelated refactors.
- **Commit message:** `refactor(ops): store backend location in undo journal with migration`
- **`PROGRESS.md` update:** record owner schema decision and fixture results.
- **Branch:** `refactor/05-journal-location-schema`

### Phase 6 — `06-archive-lib-split`

- **Objective:** Split `rfa-archive/src/lib.rs` (~3000 production lines) into focused modules
  without changing public API or archive behavior.
- **Prerequisites:** Phase 1; owner accepts pure-move diff; DL-1 etc unaffected.
- **Files / symbols:** `crates/rfa-archive/src/lib.rs` (public types/functions/reexports),
  new modules e.g. `api.rs`, `detect.rs`, `list.rs`, `extract.rs`, `stream.rs`, `compress.rs`,
  `paths.rs` (`sanitize`, unique_path/unlinked helpers as appropriate), keeping existing modules
  (`own`, `parwrite`, `zipwrite`, `edit`, `convert`, `rar`, `iso`, `volume`, `names`, `limits`,
  `timeconv`, `tr`); move unit tests alongside the modules; `tests/archive_tests.rs`, `fixtures.rs`.
- **Characterization tests first:** Existing archive integration/unit tests incl. path traversal,
  symlink-in-destination, cancellation, malformed archives, limits; add golden public-API
  compile/list/extract tests if any format path lacks coverage; keep benchmark harness.
- **Changes:** Pure code movement and visibility adjustments (`pub(crate)`), no algorithm edits;
  if `unreachable!`/unwrap spots are touched, preserve behavior and log separately (BUG track).
- **Tests / baseline commands (pending):** workspace checks; `cargo test -p rfa-archive`; clippy/fmt
  all targets; `cargo bench -p rfa-archive` or existing `archive_bench` before/after.
- **Benchmarks:** archive list/extract/create/convert bench before/after; >5% median regression
  blocks unless accepted.
- **Acceptance criteria:** public API/reexports identical; all archive tests and benchmark parity;
  no new panics/unsafe; lib.rs reduced to facade/thin API (`forbid(unsafe_code)` preserved).
- **Rollback:** revert move commit (single commit/no behavior change).
- **Risks:** review diff size; if > one reviewable PR, Stage 2 may split into two mechanical PRs
  (list/extract then compress/convert); avoid touching format logic.
- **Commit message:** `refactor(archive): split lib.rs into format and extraction modules`
- **`PROGRESS.md` update:** record test/bench results.
- **Branch:** `refactor/06-archive-lib-split`

### Phase 7 — `07-ui-module-split`

- **Objective:** Split the 1345–1591-line `rfa-ui` files into cohesive submodules with pure moves;
  preserve every Slint action/VM field and seeded behavior.
- **Prerequisites:** Phase 1; baseline UI tests green; no live-engine wiring in this phase.
- **Files / symbols:** `crates/rfa-ui/src/{store,vm,ops,seed,logic,model}.rs` → module directories
  (`store/{mod,actions,modals,transfer,trash,archive}.rs` etc.; `vm/{mod,sidebar,browser,operations,
  collections,ferry,remote,settings}.rs`; `ops/`, `logic/`, `seed/`, `model/`); `lib.rs`
  re-exports; `UI_CONTRACT.md` unchanged; tests move with modules.
- **Characterization tests first:** Existing 57 UI tests (`store`, `vm`, `logic`, `ops`, `seed`)
  remain unchanged in behavior; add a small golden/serialization test of `build_app_vm` for seeded
  state and action-dispatch smoke for every global action id, to guard against field drift during
  moves.
- **Changes:** Pure module moves (`pub(crate)` visibility), no Slint property/logic changes, no
  dependency additions.
- **Tests / baseline commands (pending):** workspace checks; `cargo test -p rfa-ui`; clippy/fmt;
  manual desktop smoke (`cargo run -p rfa-ui` or existing screenshot flow) if display available;
  record unavailable display/device.
- **Benchmarks:** none; note UI host startup/scroll not benchmarked (no device).
- **Acceptance criteria:** module files smaller and single-responsibility; all tests for original 57
  pass; Slint build and `UI_CONTRACT.md` unchanged; no production behavior change.
- **Rollback:** revert pure-move commit.
- **Risks:** visibility churn; missing test for an action; keep diff mechanical.
- **Commit message:** `refactor(ui): split store, vm and ops into focused modules`
- **`PROGRESS.md` update:** log test results.
- **Branch:** `refactor/07-ui-module-split`

### Phase 8 — `08-app-crate-and-navigation`

- **Objective:** Create `rfa-app` as the single application layer and move navigation/listing/selection
  state & reducer there; `rfa-ui` depends on `rfa-app`, not on engine internals, while the seeded
  desktop demo behaves identically.
- **Prerequisites:** Phases 1, 7; Stage 2/owner approval that one new crate is justified; no live
  Android wiring; no behavior/features added.
- **Files / symbols:** new `crates/rfa-app/{Cargo.toml,src/lib.rs,state.rs,router.rs,commands.rs,
  events.rs,error.rs,fixture.rs}`; `crates/rfa-ui/Cargo.toml` (depend `rfa-app`, remove stray
  deps/features), `rfa-ui/src/{app,store,vm,lib}.rs`; `rfa-mock` fixture support if needed;
  `scripts/check-deps.py` rules update; `Cargo.lock`.
- **Characterization tests first:** Move/duplicate the UI dispatch tests for navigation/selection/
  tabs/view-mode into `rfa-app`; add `VmSnapshot` golden comparison proving old `build_app_vm` output
  equals new projection for seeded state; test dependency rule `rfa-ui → rfa-app` only.
- **Changes:** `rfa-app` owns session/tab/pane state and command/event reducer over a `Backend`
  interface; seeded demo uses deterministic `rfa-mock`/fixture data (no real filesystem/network);
  `rfa-ui` keeps only view state, view-model building and Slint callbacks translating actions to
  `rfa-app` commands; no Slint/JNI types in `rfa-app`; do not wire Android/live engines yet.
- **Tests / baseline commands (pending):** workspace checks; `cargo test -p rfa-app -p rfa-ui`;
  `cargo clippy --workspace --all-targets -- -D warnings`; dependency check; manual seeded desktop
  smoke if possible.
- **Benchmarks:** if UI action dispatch/VM build has a host microbench, compare; otherwise state
  no benchmark and avoid adding dependency/allocations in hot path; record measured sizes only if
  actually measured.
- **Acceptance criteria:** `rfa-ui` has no dependency on fs/ops/archive/thumbs/index/preview/
  nearby/net/android; seeded behavior preserved (tests + golden VM); `rfa-app` host-testable with
  fixture backend; architecture rules R1–R8 pass.
- **Rollback:** revert phase commit; dependency graph returns to standalone UI; no schema/persist
  changes.
- **Risks:** hidden coupling between UI VM and store fields; golden tests catch drift; avoid
  changing UI copy/layout; scope creep into live integration is forbidden.
- **Commit message:** `refactor(app): extract rfa-app and move navigation state from UI`
- **`PROGRESS.md` update:** log crate added, rules updated, test/bench evidence.
- **Branch:** `refactor/08-app-crate-and-navigation`

### Phase 9 — `09-app-operations-extract`

- **Objective:** Move the remaining in-memory copy/move/trash/archive/undo/transfer action semantics
  from `rfa-ui` into `rfa-app` behind repository/backend interfaces, leaving `rfa-ui` presentation
  only; keep behavior identical.
- **Prerequisites:** Phase 8; owner confirms no live engine wiring/feature addition; DL/ops bug
  tracks coordinated if `rfa-app` later delegates to `rfa-ops` (this phase stays fixture/in-memory).
- **Files / symbols:** `crates/rfa-app/src/{operations.rs,trash.rs,archive.rs,undo.rs,transfer.rs,
  fixture.rs}`, `crates/rfa-ui/src/{store,ops,logic,vm}.rs`, `crates/rfa-ui/Cargo.toml`,
  tests in both crates, `Cargo.lock`.
- **Characterization tests first:** Existing UI `ops` tests (22) and store E2E tests
  (`test_seeded_state_navigates_and_creates_folder_with_undo`,
  `test_e2e_navigate_select_copy_conflict_undo_redo`) moved/goldenized; add parity tests that
  in-memory action results (conflict policies, KeepBoth naming, trash restore conflict, compress/
  extract, undo/redo) match old behavior byte-for-byte on seeded fixture.
- **Changes:** Pure move of action/state logic; `rfa-ui` dispatch becomes command calls and VM
  projection; no UI layout/copy changes; no real I/O; no `rfa-ops`/`rfa-archive` behavior changes;
  diff must not add features.
- **Tests / baseline commands (pending):** workspace checks; `cargo test -p rfa-app -p rfa-ui`;
  clippy/fmt; dependency check; manual seeded smoke if available.
- **Benchmarks:** host action/VM test timing before/after if measured; no device numbers claimed.
- **Acceptance criteria:** `rfa-ui` has no domain mutation logic (only view state/VM/GLUE); all
  prior UI tests pass relocated; seeded output identical; dependency rules hold.
- **Rollback:** revert commit (fixture/demo behavior unchanged before/after).
- **Risks:** large move; split into two PRs if diff exceeds reviewability (trash/archive vs
  copy/transfer/undo), still behavior-preserving; golden tests essential.
- **Commit message:** `refactor(app): move demo file-operation actions out of UI`
- **`PROGRESS.md` update:** record tests and review decision if split.
- **Branch:** `refactor/09-app-operations-extract`

### Phase 10 — `10-cleanup-dead-config`

- **Objective:** Remove verified dead/contradictory configuration and documentation drift without
  touching behavior.
- **Prerequisites:** Phases 1–9 (or owner-approved subset); owner approval for deleting stale
  `ci/` and deciding `prototype/`/`spikes/` retention; rebase includes `rust-rewrite` cleanup if
  applicable.
- **Files / symbols:** `ci/host-tests.yml`, `ci/android-build.yml` (REMOVE if unused), `rfa-ui`
  `desktop` feature, `rfa-index` `persist` feature (REMOVE or implement correctly with tests),
  `rfa-ops` duplicate builders already removed in Phase 4, comments/doc drift (`WP-9` "merge ready"
  wording, `README` status, `docs/refactoring/README.md` dormant note if owner asks — owner prompt
  files are not silently rewritten), `NOTICE`/root `LICENSE` addition if owner approves licensing
  file, dead-code audit results; confirm JNI names/reflection before any removal.
- **Characterization tests first:** No behavior change; verify no CI workflow references `ci/`;
  grep/compile all targets ensures removed features have no `cfg` refs; keep a test for any feature
  intentionally retained.
- **Changes:** Dead config/doc cleanup only; do not delete `prototype/`/`spikes/` without explicit
  owner approval and separate decision; do not alter `MASTER_PROMPT.md`.
- **Tests / baseline commands (pending):** workspace checks; dependency check; fmt/clippy; verify
  CI YAML paths still valid.
- **Benchmarks:** none.
- **Acceptance criteria:** no unused feature declarations/workflows; docs accurately describe
  status; no behavior change; all tests pass.
- **Rollback:** revert cleanup commit.
- **Risks:** hidden external references to `ci/` or feature flags; grep and owner confirmation;
  keep `README`/owner prompt edits minimal.
- **Commit message:** `chore: remove stale CI duplicates and dead feature flags`
- **`PROGRESS.md` update:** log cleanup and owner approvals.
- **Branch:** `refactor/10-cleanup-dead-config`

## 4. Unresolved questions / approval gates

**Pre-production policy questions (owner must answer before any schema/API break):**

1. **Do testers currently hold data that must survive?** Specifically:
   - favorites/pinned files and settings from `rfa-ui` demo or any Android build;
   - trash entries (`.Trash-<uid>` + `.trashinfo` JSON from `rfa-ops`), undo/redo journal
     (`operations.journal` binary v1, bincode 1.3);
   - transfer queue / job state / paused jobs;
   - name index file (`RFAIDX01` v1) and thumbnails disk cache (regenerable);
   - Ferry nearby trust store/pairings (`state_dir`).
   If **no testers have persistent data**, schema breaks can be documented and old files
   invalidated/reset. If **yes**, each change needs version bump + migration/reader + backup/dry-run
   test + rollback plan. Approval is a hard gate for Phase 5 and any `rfa-api` contract change.
2. **Which schemas/APIs may break at all?** Candidates found: journal `JournalEntry` PathBuf →
   Location/BackendId (Phase 5); trash `.trashinfo` JSON vs freedesktop-compatible format (keep JSON
   unless migration approved); `rfa-index` `RFAIDX01` roots section completion / bounds format
   (compatible v1 reader preferred); `SafBridge`/`saf://` location and document-id contract
   (`rfa-api` CR) needed for SAF correctness; `rfa-archive` public `anyhow` API unchanged.
3. **Cosmetic/demo data**: seeded `rfa-ui` data is in-memory only; moving it into `rfa-app` fixture
   must not change IDs/names, and no persistence is introduced by refactor phases.
4. **`rfa-api` contract change requests**: any change to `SafBridge` (document id/tree vs content
   URI), `FsBackend` (metadata/list shape), `JobHost`/`JobResult`, or keystore trait needs a
   `docs/cr/` entry naming affected crates, cost, migration path, and owner approval.
5. **Owner questions on OSS/Play**: Play vs side-loading (G1.6), target API 36/16 KB timing,
   Slint Royalty-free attribution/legal review, root `LICENSE` addition, whether `prototype/` and
   `spikes/` stay in the repo.
6. **Stage 3 scope**: confirm refactor phases do not implement missing live integration/features;
   approve separate `feature/android-ui-wiring` if desired.
7. **Stage 2 gate**: after owner approval of Stage 1, a fresh reviewer/separate agent writes
   `REVIEW.md`; do not start any phase before that.
