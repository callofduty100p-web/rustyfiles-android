# RustyFiles for Android (working title)

A file manager for Android written in Rust, in the spirit of
[gelenmedya/rustyfiles](https://github.com/gelenmedya/rustyfiles): it never waits on the disk.
Priorities, in order: **(1) low memory use, (2) fast response, (3) complete features**.

Repository: `https://github.com/callofduty100p-web/rustyfiles-android` (private).
WP-0 through WP-13 are implemented on `rust-rewrite` with host checks green; Android APK/emulator
validation and completion-stage Firebase Test Lab checks remain in progress (see
`docs/FIREBASE_TESTLAB.md` and current CI runs).

## Start here

| Document | What it is |
|---|---|
| [AGENTS.md](AGENTS.md) | Short binding rules every agent reads first |
| [docs/refactoring/MASTER_PROMPT.md](docs/refactoring/MASTER_PROMPT.md) | Owner's binding build guide (P0–P14) and owner-gated refactor stages |
| [docs/AGENT_GUIDANCE.md](docs/AGENT_GUIDANCE.md) | Engineering reference: workspace map, architecture, commands, review bar |
| [docs/CONTRACTS.md](docs/CONTRACTS.md) | Summary of the frozen `rfa-api` contracts (source of truth: `crates/rfa-api`) |
| [docs/gates/G1.md](docs/gates/G1.md) | Gate G1 owner decisions (decided) |
| [docs/design/DESIGN_BRIEF.md](docs/design/DESIGN_BRIEF.md) | Design direction and anti-"AI slop" quality bar |
| [docs/refactoring/README.md](docs/refactoring/README.md) | Map of the Stage 1 refactor documentation |
| [docs/CASE_STUDY_RUSTYFILES.md](docs/CASE_STUDY_RUSTYFILES.md) | Upstream case study (reference only) |
| [docs/FIREBASE_TESTLAB.md](docs/FIREBASE_TESTLAB.md) | Firebase Test Lab smoke-check setup and rules |
| [plan/tasks/](plan/tasks/) | Historical WP prompts (WP-0 … WP-13, WP-D) and `plan/tasks.json` |
| [docs/cr/TEMPLATE.md](docs/cr/TEMPLATE.md) | Change-request template |

## Models and tools

- Coding/implementation subagents: **DeepSeek**.
- Read-only research/review subagents: **GPT Luna (`tokens/openai/gpt-6-luna`) only**.
- Orchestrator stays on the session model. Full rules: [AGENTS.md](AGENTS.md).
