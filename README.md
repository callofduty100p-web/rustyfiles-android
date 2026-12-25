# RustyFiles for Android (working title)

A file manager for Android written in Rust, in the spirit of
[gelenmedya/rustyfiles](https://github.com/gelenmedya/rustyfiles): it never waits on the disk.
Priorities, in order: **(1) low memory use, (2) fast response**.

> **Status: WP-0 through WP-13 implemented on `rust-rewrite`; host checks pass
> (547 workspace tests passed, 0 failed, 13 ignored; clippy, fmt, `rfa-net --features net`,
> release bench and cargo-deny checks pass; GitHub Actions Host Tests and Android Build
> Check are green on `rust-rewrite`).**
> Android APK build, on-device validation, and the completion-stage Firebase Test Lab
> Robo check remain pending (see `docs/FIREBASE_TESTLAB.md`).

## Start here

| Document | What it is |
| --- | --- |
| [AGENTS.md](AGENTS.md) | Short binding rules every agent reads first. |
| [docs/AGENT_GUIDANCE.md](docs/AGENT_GUIDANCE.md) | The complete guidance, architecture, conventions and orchestration rules. |
| [docs/CONTRACTS.md](docs/CONTRACTS.md) | Proposed `rfa-api` contracts for WP-0 to finalize. |
| [docs/CASE_STUDY_RUSTYFILES.md](docs/CASE_STUDY_RUSTYFILES.md) | REA + source case study of RustyFiles 1.3.1-beta.1. |
| [plan/ORCHESTRATE.md](plan/ORCHESTRATE.md) | Orchestrator kickoff prompt and operating loop. |
| [plan/tasks.json](plan/tasks.json) | Machine-readable work packages, owners and dependencies. |
| [plan/tasks/](plan/tasks/) | One complete prompt per subagent work package (WP-0 … WP-13 + WP-D). |
| [docs/design/DESIGN_BRIEF.md](docs/design/DESIGN_BRIEF.md) | Design direction and anti-"AI slop" quality bar. |
| [docs/gates/G1.md](docs/gates/G1.md) | Gate G1 owner decisions (decided). |
| [docs/FIREBASE_TESTLAB.md](docs/FIREBASE_TESTLAB.md) | Completion-stage Firebase Test Lab Robo smoke-check setup (Termux) and rules. |
| [docs/refactoring/README.md](docs/refactoring/README.md) | Dormant pre-production refactoring process and staged gates (per owner master prompt). |
| [docs/cr/TEMPLATE.md](docs/cr/TEMPLATE.md) | Change request template for contract changes. |

## Source of truth

1. `AGENTS.md` and `docs/AGENT_GUIDANCE.md`
2. `docs/CONTRACTS.md` (WP-0 freezes it into `crates/rfa-api`)
3. `plan/tasks/<WP>.md` for the work package you own
4. `docs/CASE_STUDY_RUSTYFILES.md` for upstream facts and caveats
5. `docs/gates/G1.md` for owner decisions

The older Kotlin + Jetpack Compose + UniFFI plan (`D:\Download\rustyfiles-multiagent`) was deleted;
this repository follows the all-Rust + Slint direction from the "RustyFiles for Android — Sub-Agent
Work Packages" draft.

## Model policy (cost-aware)

- Complex/tool-heavy subagents: **`tokens/scaledown/toolcall`** (`tokens/scaledown/toolcall`).
- Simple, well-specified subtasks/code: **`tokens/qwen/qwen4-35b-a3b`** (cheap Qwen4) to save
  token cost — fixtures, boilerplate, repetitive tests, docs/formatting, simple scripts. Never
  for contracts, security/crypto, `unsafe`/JNI, concurrency, integration or final review.
- Orchestrator stays on the session model. Full rules: `docs/AGENT_GUIDANCE.md` §1.2.

## GitHub

Target private repository: `callofduty100p-web/rustyfiles-android` (not created or pushed yet).
