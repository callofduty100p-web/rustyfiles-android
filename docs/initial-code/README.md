# Initial code pass — status and handoff

**Mode:** code-first initial implementation for `docs/refactoring/MASTER_PROMPT.md` (P0–P14).
Per owner instruction, this pass **skips compilation/testing while writing**: all code is
written first, then verified in parts/whole through cloud CI, and failures are captured in
an error report for the next agent to fix. No refactoring phases from §9 are started.

**Base:** `repair/android-audit` @ `16f55ef` (draft PR #2). **Integration branch:**
`feat/prompt-initial`. Every branch and status note is pushed to origin so no context is lost.

## Workstreams (branches pushed to origin)

| Area | Branch | Worktree | Status |
|---|---|---|---|
| Lead integration | `feat/prompt-initial` | `rustyfiles-wt/prompt-initial` | merged all workstreams; cloud verification via PR #4 |
| Smooth scrolling UI (virtualized `ListView`) | `feat/init-finish` (folded in from `init-ui`/`init-finish`) | `rustyfiles-wt/finish` | done & merged @ `e947104` (not yet verified) |
| `rfa-docs` streaming readers (P8) | `feat/init-rfa-docs` | `rustyfiles-wt/init-docs` | done & merged @ `a953753` (not yet verified) |
| `rfa-index` search/analyzer/duplicates/cleanup (P5) | `feat/init-index-tools` | `rustyfiles-wt/init-search` | done & merged @ `d254b93` (not yet verified) |
| `rfa-preview` + `rfa-thumb` (P4/P7) | `feat/init-preview-thumb` | `rustyfiles-wt/init-preview` | done & merged @ `7f1dbdf` (not yet verified) |
| `rfa-ops` + `rfa-fs` operation center/trash/volumes (P1/P2) | `feat/init-ops-fs` | `rustyfiles-wt/init-ops` | done & merged @ `bb12876` (not yet verified) |
| `rfa-archive` P6 completion | `feat/init-finish` | `rustyfiles-wt/finish` | done & merged @ `e947104` (not yet verified) |
| Android platform adapters (P1/P8/P9/P11/P13) | `feat/init-finish` | `rustyfiles-wt/finish` | done & merged @ `e947104` (not yet verified) |
| `rfa-net` + transfer receiver (P12) | `feat/init-net-transfer` | `rustyfiles-wt/init-net` | done & merged @ `765cc9b` (not yet verified) |
| `rfa-vault` vault/backup/sync (P13) | `feat/init-vault-backup` | `rustyfiles-wt/init-vault` | done & merged @ `990e0bd`; first cloud compile fixes in `e947104` |
| Real search UI wiring (existing PR #3) | `feat/rfa-ui-real-search` | `rustyfiles-wt/ui-search` | rebased with `repair/android-audit` @ `9c61cd9`; cloud re-check |

> Retry note: subagents hitting the plan's concurrent-request limit are relaunched on
> fallback models instead of DeepSeek. Per owner instruction, future failed subagents use
> **Nemotron 3.5 Super VL** (`opencode/nemotron-3.5-super-vl-free`). The first retries
> (smooth-scrolling UI, archive, PR #3 search UI, Android platform, ops/fs) used Nemotron
> 3.5 Lightning (`tokens/nvidia/nemotron-3.5-lightning-free`); net/transfer was relaunched
> on `opencode/nemotron-3.5-lightning-free`. Both free Nemotron and free DeepSeek tiers then
> hit the provider free-usage limit, so ops/fs was relaunched on
> `tokens/deepseek/deepseek-v4.1-flash-1214` and preview/thumb on
> `nvidia/nvidia/nemotron-3.5-lightning-30b-a3b`.

## Lead integration work (`feat/prompt-initial`)

- `docs/refactoring/MASTER_PROMPT.md`: added explicit **Smooth scrolling** feature section
  (§4), P1/P3/P14 acceptance and `< 1% janky frames` target.
- `docs/AGENT_GUIDANCE.md`: added smooth-scrolling architecture rule.
- `crates/rfa-preview/src/viewer.rs` + `lib.rs` export: viewer registry
  `detect(name, first_bytes, mime) -> ViewerKind` (PDF, images, ZIP-based Office/EPUB,
  legacy OLE handoff, audio/video, markdown/html/code/text, hex fallback, MIME hints) with
  unit tests.
- `Cargo.toml` + `.github/workflows/android-apk.yml`: added P0 `[profile.release]`
  (`opt-level=3`, full LTO, `codegen-units=1`, `strip=true`, `panic="unwind"`); removed the
  workflow env profile overrides so the root profile is authoritative.

## Next steps (after subagents finish)

1. Merge each pushed subagent branch into `feat/prompt-initial` (resolve any conflicts;
   keep `rfa-preview` viewer registry + all new modules).
2. Push `feat/prompt-initial` and run a **single cloud verification pass** (Host Tests,
   Android Build Check, Android APK; in parts via GitHub Actions).
3. Write `docs/initial-code/ERROR-REPORT.md` with every compile/test failure, root cause and
   recommended fix for the next agent; do not hide skipped checks.
4. Merge PR #3 (`feat/rfa-ui-real-search`) when its tests are green, then merge
   `feat/prompt-initial` into `repair/android-audit` and continue toward PR #2 → `main`.
