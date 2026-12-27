# Refactor progress

**Current status:** **Stage 1 deliverable draft on `main` — awaiting owner approval.** Owner
delegated the Stage 1 audit/design to a DeepSeek subagent on 2026-12-26; the six deliverables under
`docs/refactoring/` were drafted docs-only and merged onto `main` for owner review. The Stage 1
audit changed no production code, build config, Cargo files, or tests. Stage 2 and Stage 3 have
**not** started and are not authorized. `docs/refactoring/README.md` reflects this status.

## Stage status

| Stage | Deliverable(s) | Status | Owner approval |
|-------|----------------|--------|----------------|
| 1 — Audit and design | `AUDIT.md`, `ARCHITECTURE.md`, `MIGRATION.md`, `BASELINE.md`, `RISKS.md`, `PROGRESS.md` | **DRAFTED — awaiting owner approval** (templates replaced with evidence-backed Stage 1 content) | **Pending — not approved** |
| 2 — Adversarial review | `REVIEW.md` | NOT STARTED (still template) | Pending Stage 1 approval |
| 3 — Incremental refactor | `refactor/<phase>-<name>` branches + draft PRs | NOT STARTED (phases proposed in `MIGRATION.md` only) | Per-phase approval required; none granted |

## Stage 1 deliverable status

| File | Stage 1 state | Notes |
|------|---------------|-------|
| `AUDIT.md` | Drafted | Repository/CI/licensing, Rust runtime/concurrency/errors/panics/unsafe/deps, JNI boundary, Android platform, structure/dead-code, feature status, bug register, decisions needed; Mermaid diagrams; verified/assumed labels |
| `ARCHITECTURE.md` | Drafted | Target boundaries, module responsibilities/interfaces/state/errors, dependency rules R1–R9, target tree, crates-vs-modules decision (`rfa-app` only new crate proposed), rejected alternatives, Mermaid diagrams |
| `MIGRATION.md` | Drafted | Old-to-new KEEP/MOVE/EXTRACT/MERGE/ADAPT/REFACTOR/REMOVE map; separate bug/security/release tracks; 10 proposed structural phases (one PR each, PHASE_TEMPLATE fields); pre-production schema/tester-data questions |
| `BASELINE.md` | Drafted | Environment, commands actually run (fmt PASS, metadata warning, rfa-api 11 tests PASS), historical CI attribution, unavailable device/release measurements with manual checks, preserved behaviors/test plan |
| `RISKS.md` | Drafted | Likelihood/impact/detection/mitigation/rollback register, data-loss/security issues (DL-1 etc. logged separately), release-readiness gaps with official doc references checked 2026-12-26, top five risks |
| `PROGRESS.md` | Updated | This file; status DRAFTED awaiting approval; no phase approved/started |

## Stage 1 evidence recorded (summary)

- **Commands actually run (verified):** `cargo fmt --all -- --check` → PASS (exit 0);
  `cargo metadata --no-deps --format-version 1` → exit 0 with non-root `rfa-ui` profile warning;
  `cargo test -p rfa-api --offline` → 11 passed, 0 failed, 0 ignored. Full clippy/tests/net/deny/
  Android build/device runs unavailable in this session (tight disk / no device / no gh auth) and are
  recorded with manual checks in `BASELINE.md`; historical CI evidence is explicitly attributed.
- **Base resolved:** the Stage 1 draft was authored against `4c5fbaf`; it is now merged into `main`
  alongside later cleanup, WP-9 parity, LRU and DL-1 fixes. Stage 3 phases should branch from the
  then-current `main` after owner approval.
- **Key finding:** Android APK is a JNI self-test `TextView`; `rfa-ui` is a standalone in-memory
  seeded Slint demo with no engine dependencies; domain crates are host-tested but unwired. Wiring
  live engines/Android UI is missing feature/integration work, not a pure refactor.
- **Urgent bug logged separately (no fix in Stage 1):** **DL-1** cross-volume move + `Skip` can
  delete source without copying (`rfa-ops/src/operations.rs`); see `AUDIT.md` §7 and `RISKS.md`.
  Other logged items: SEC-1 JNI `HashMap` race, DL-2 undo-replace, BUG-1 SAF URI/ID mismatch,
  BUG-2 cancel deadlock, BUG-3 index load bounds, BUG-4 trash restore race, BUG-5–10.

## Phase log

Only **proposed** phases from `MIGRATION.md` §3 are listed; none are approved, branched or started.
Bug/security/release tracks in `MIGRATION.md` §1 are also proposed only.

| Phase | Branch | PR | Status | Commands/evidence | Owner approval |
|-------|--------|----|--------|-------------------|----------------|
| 1 — CI/dependency guardrails | `refactor/01-ci-dependency-guardrails` | — | PROPOSED — not started | None run; see `BASELINE.md` | Pending |
| 2 — Android boundary split | `refactor/02-android-boundary-split` | — | PROPOSED — not started | None run | Pending |
| 3 — Net/keystore decouple | `refactor/03-net-keystore-decouple` | — | PROPOSED — not started | None run | Pending |
| 4 — Ops backend-neutral | `refactor/04-ops-backend-neutral` | — | PROPOSED — not started | None run | Pending |
| 5 — Journal location schema (conditional) | `refactor/05-journal-location-schema` | — | PROPOSED — conditional on owner data decision | None run | Pending |
| 6 — Archive lib split | `refactor/06-archive-lib-split` | — | PROPOSED — not started | None run | Pending |
| 7 — UI module split | `refactor/07-ui-module-split` | — | PROPOSED — not started | None run | Pending |
| 8 — App crate + navigation | `refactor/08-app-crate-and-navigation` | — | PROPOSED — not started | None run | Pending |
| 9 — App operations extract | `refactor/09-app-operations-extract` | — | PROPOSED — not started | None run | Pending |
| 10 — Cleanup dead config | `refactor/10-cleanup-dead-config` | — | PROPOSED — not started | None run | Pending |
| Out-of-band bug/release tracks | `fix/*`, `release/*`, `feature/*` | — | PROPOSED — separate owner approval; **DL-1 urgent** | None run | Pending |

## Owner decision log

| Date | Decision | Notes |
|------|----------|-------|
| 2026-12-26 | Defer refactoring; set up future process only | Owner asked to skip refactoring for now and create a future path based on `MASTER_PROMPT.md`. No production code changes. |
| 2026-12-26 | Stage 1 has not been approved to start | A future agent must wait for explicit owner approval before beginning the Stage 1 audit. |
| 2026-12-26 | Stage 1 delegated to subagent (handoff, not approval) | Owner delegated the Stage 1 audit/design to a subagent; subagent drafted the six deliverables only. No owner approval of Stage 1, any phase, or any schema/contract change has been given. |

## Stage 1 handoff — decisions needed from owner (not yet decided)

1. Confirm base commit: rebase Stage 3 onto `rust-rewrite` `051a1b4` or keep `4c5fbaf`.
2. Escalate **DL-1** data-loss bug (and SEC-1/BUG-1/2/3/4) to urgent separate fix tracks before any
   distribution; confirm bugs are handled outside refactor phases.
3. Answer the pre-production tester-data/schema question in `MIGRATION.md` §4 (favorites, trash,
   settings, transfer queue, journal, index, trust store) and approve any schema/API break cost +
   migration path.
4. Confirm Stage 3 scope: structure/tests/boundaries only; live Android/engine UI wiring is separate
   feature work.
5. Approve/reject target architecture (`ARCHITECTURE.md`): one `rfa-app` crate, keep existing domain
   crates, invert `rfa-net → rfa-android` keystore dependency, dependency rules R1–R9.
6. Decide release path: Play (API 36 target, 16 KB pages, all-files declaration, Play signing,
   native symbols) vs side-load; Slint Royalty-free legal/attribution review; root `LICENSE`.
7. Approve cleanup permissions (stale `ci/` duplicates, dead `persist`/`desktop` features,
   duplicate undo/redo builders, `prototype/`/`spikes/` retention).

## Next gate

**Stage 1 approval is pending.** After owner review/approval, a fresh reviewer/separate agent must
perform **Stage 2** and write `REVIEW.md`; stop. Do not begin any Stage 3 phase, branch, commit, or
production change until Stage 2 is complete and the owner approves the specific phase.

## Pre-Stage-1 repo snapshot (historical context only)

- Host CI documented green on `f7e25a8`: Host Tests `51846762836`, Android Build Check `51846762849`
  (not re-verified in this Stage 1 session; see `BASELINE.md` for attribution and unavailable checks).
- Historical workspace tests: 545 passed, 0 failed, 13 ignored (README/PROGRESS snapshot); current
  tree has 581 `#[test]`/12 `#[ignore]` markers not run in Stage 1.
- No APK built/verified here; Firebase Test Lab deferred. Prototype parity audit context remains
  documented; Stage 1 established its own verified audit/baseline before any phase is approved.


## Post-audit orchestrator note (2026-12-26)

- **DL-1 fixed separately** on commit `4590a4c` (present on `main`): cross-volume move now verifies the actual copied destination and leaves the source intact when `Skip` produces no copy; regression tests cover file/dir Skip and KeepBoth. Workspace verification passed (550 tests, 0 failed, 13 ignored; clippy/fmt pass; Host Tests `51854331896` and Android Build Check `51854331900` green). Other findings (SEC-1, DL-2, BUG-1..10) remain open and are not fixed by this audit.

## Repair branch work outside §9 phases (2026-12-27/28)

- Stage 2 adversarial review and Stage 3 refactor phases remain **NOT STARTED**; the work below happened on `repair/android-audit` (PR #2 to `main`) as bug fixes plus read-only real-storage feature work, not as refactor phases.
- Engine/security fixes landed (commits `fd02f5e`, `c252cf4`, `efa75b8`, `aa65216`, `71a5acf`/merge `53d0357`, `2a392d5`/merge `96786b8`): SEC-1 JNI cursor-map synchronization, BUG-2 cancel deadlock, BUG-3 index load bounds/atomic save, BUG-4 trash restore no-replace, BUG-5 cancel/error, SEC/panic guards in `rfa-android`; DL-2 copy-with-replace undo now restores the replaced original via a journaled backup (`JournalEntry::replaced_backup`, journal v2 with v1 compatibility; `crates/rfa-ops/tests/dl2_copy_undo.rs`); BUG-10 panic hardening in `rfa-thumb`/`rfa-core` (poisoned locks, saturating clocks, disabled cache fallback, fallible arena pushes and `ListingError` on overflow, pipeline poison recovery). Remaining: BUG-1, BUG-7, BUG-8, move-with-replace undo, hardcoded `BackendId(1)` in undo/redo.
- Feature integration: `repair/autonomous-qa` merged into `repair/android-audit` (`7b78555`), plus worker-backed **read-only** real-storage mode in new `rfa-app` crate (`12ba480`) and bounded cancellable real-file search (`0342e75`, merged `00f9a39`; UI wiring in progress). Mutations remain blocked in real mode until device validation.
- Docs: prompt/guidance minimized and reviewed (`051fd43`, `25d8807`); branding/logo assets and adaptive/monochrome launcher icons added (`fd02f5e`, `ca06f53`).
- Verification is cloud-only (owner request due to phone heating): GitHub Actions `Host Tests`, `Android Build Check`, `Android APK`; `docs/repair/final-report.md` and `progress.md` log run IDs and pending checks.
