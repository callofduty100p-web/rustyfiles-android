# Pre-production refactoring program

**Status: Stage 1 draft ready for owner review; Stages 2–3 dormant.** The Stage 1
audit/design deliverables in this directory were drafted by the delegated DeepSeek
subagent and are now on `main` for owner review. No production code was changed by the
Stage 1 audit; DL-1 (found during Stage 1) was fixed separately on `rust-rewrite` commit
`4590a4c` and is present on `main`. Do not start Stage 2, Stage 3, or any schema/API
change until the owner explicitly approves.

Source process: [`MASTER_PROMPT.md`](MASTER_PROMPT.md), copied from the owner's
`Master Prompt Rust Android Refactor (Pre-Production).md`.

## How the future refactor must run

Follow `MASTER_PROMPT.md` exactly. Summary of the gates:

1. **Stage 1 — Audit and design (no production code changes, no commits).**
   Fill `AUDIT.md`, `ARCHITECTURE.md`, `BASELINE.md`, `MIGRATION.md`, `RISKS.md`, and
   `PROGRESS.md`. Stop and wait for owner approval.
2. **Stage 2 — Adversarial review.** A fresh reviewer / separate agent challenges the
   Stage 1 plan, simplifies it, and writes `REVIEW.md` with rejected proposals,
   corrections, open uncertainties, and a readiness verdict. Stop and wait for owner approval.
3. **Stage 3 — Incremental refactor.** Only owner-approved phases run. Each phase gets
   its own `refactor/<phase>-<name>` branch and one draft PR; the owner merges. Stop
   after every phase.

Stage 3 phase workflow: update baseline check, add characterization tests first, move or
extract before rewriting (keep temporary adapters if needed), run all baseline checks plus
affected-path benchmarks, self-review for unrelated changes, update `PROGRESS.md`, open the
PR, and stop. A median performance regression over 5% across repeated runs blocks the phase
unless the owner accepts it. Never force-push, rewrite history, merge, or push to the
default branch. Never print or commit secrets/signing keys.

Before any storage-schema or internal-API break, ask the owner whether testers hold data
(favorites, trash, settings, transfer queue) that must survive; list cost and migration path.

## Parallel sub-agents

- Stage 1 audit work may run in parallel, read-only, split by Rust core, boundary, Android
  platform, and build/CI.
- Stage 3 implementation runs in parallel only for approved phases with no shared files
  and no ordering dependency, each in its own worktree and branch.
- One lead owns `Cargo.toml`, `Cargo.lock`, the manifest, Gradle files, shared interfaces,
  and `docs/refactoring/`. Freeze interfaces before splitting work; the lead verifies the
  combined result.

## File map

| File | Purpose | State |
|------|---------|-------|
| `MASTER_PROMPT.md` | Owner's binding refactor prompt | Source |
| `README.md` | This gate/process overview | Active |
| `PROGRESS.md` | Stage/phase status and owner decision log | Stage 1 drafted, awaiting approval |
| `AUDIT.md` | Stage 1 repository/Rust/boundary/Android/structure audit | Stage 1 draft |
| `ARCHITECTURE.md` | Stage 1 target design, dependency rules, Mermaid diagrams | Stage 1 draft |
| `MIGRATION.md` | Stage 1 old-to-new KEEP/MOVE/EXTRACT/MERGE/ADAPT/REFACTOR/REMOVE map + phases | Stage 1 draft |
| `BASELINE.md` | Stage 1 behavior to preserve, measurements, test plan | Stage 1 draft |
| `RISKS.md` | Stage 1 likelihood/impact/detection/mitigation/rollback | Stage 1 draft |
| `REVIEW.md` | Stage 2 adversarial review and readiness verdict | Not started (template only) |
| `PHASE_TEMPLATE.md` | Required fields for each Stage 3 phase/PR | Template |

Stage 1 deliverables contain a snapshot audit/design draft with verified/assumed labels;
`REVIEW.md` and `PHASE_TEMPLATE.md` remain templates. Stage 1 is not approved and no
Stage 3 phase is authorized.

## Current baseline snapshot before Stage 1 (informational, not an audit substitute)

- `main` matches the latest Rust implementation; host CI green on `4590a4c`: Host Tests
  run `51854331896`, Android Build Check run `51854331900`.
- Host test baseline: 550 passed, 0 failed, 13 ignored; rustfmt, workspace clippy
  (`-D warnings`), `rfa-net --features net`, release bench, and `cargo deny check` passed.
- Android is cross-compile checked only in CI; no APK is built/verified in this repo
  snapshot, and Firebase Test Lab is deferred until an APK exists and the owner approves a
  quota-consuming run.
- Known gaps are recorded in `docs/wp/WP-*.md` and `docs/FIREBASE_TESTLAB.md`; Stage 1 must
  re-verify and label every feature implemented/partial/stubbed/spec only with evidence.
- Refactoring must not add features, redesign UI, migrate language/framework, or upgrade
  dependencies inside refactor phases; log bugs separately and stop immediately for any
  data-loss or security bug.
