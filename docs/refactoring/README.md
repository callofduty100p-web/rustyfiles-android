# Refactoring program — docs map

**Status:** Stage 1 audit/design deliverables are drafted and awaiting owner review; Stage 2–3 are dormant. Do not start later stages or change APIs/schemas without explicit owner approval. The binding process is §9 of [`MASTER_PROMPT.md`](MASTER_PROMPT.md).

| File | Purpose | State |
|---|---|---|
| `MASTER_PROMPT.md` | Owner prompt: Part A build guide (P0–P14) + §9 refactor stages | Source |
| `README.md` | This map | Active |
| `PROGRESS.md` | Stage/phase status and owner decision log | Drafted |
| `AUDIT.md` | Stage 1 repo/Rust/boundary/Android/structure audit | Draft |
| `ARCHITECTURE.md` | Target design, dependency rules, diagrams | Draft |
| `MIGRATION.md` | Old-to-new map and ordered phases | Draft |
| `BASELINE.md` | Behavior to preserve, measurements, test plan | Draft |
| `RISKS.md` | Likelihood, impact, detection, mitigation, rollback | Draft |
| `REVIEW.md` | Stage 2 adversarial review | Template only |
| `PHASE_TEMPLATE.md` | Required fields for each Stage 3 phase/PR | Template |

## Refactor rules (summary)

- **Stage 1:** read-only audit/design; no production code or commits; fill the six docs above and wait for owner approval.
- **Stage 2:** fresh, read-only adversarial review; write `REVIEW.md`; wait for owner approval.
- **Stage 3:** only approved phases run; each gets branch `refactor/<phase>-<name>` and one draft PR (owner merges). Characterization tests first, move/extract before rewrite, baseline checks + affected benchmarks (median regression >5% blocks unless owner accepts), self-review, update `PROGRESS.md`, stop after each phase.
- Never force-push, rewrite history, merge, or push the default branch. Never print/commit secrets or signing keys.
- Before any storage-schema or internal-API break, ask whether testers hold data (favorites, trash, settings, transfer queue) that must survive and list cost + migration path.
- Parallel work: Stage 1 audit can be split read-only by Rust core, boundary, Android platform and build/CI; Stage 3 phases run in parallel only when approved, with no shared files or ordering dependency. One lead owns root build files, manifest/Gradle, shared interfaces and this directory.

Baseline facts, known gaps and measurements live in `BASELINE.md`, `docs/wp/WP-*.md`, `docs/repair/` and CI; do not duplicate them here.
