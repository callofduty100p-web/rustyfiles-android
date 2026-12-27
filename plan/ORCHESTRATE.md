# Orchestrator notes

Read `AGENTS.md` and `docs/refactoring/MASTER_PROMPT.md` first. The original WP-0…WP-13 prompts in `plan/tasks/` and `plan/tasks.json` are historical; current work follows packages P0–P14.

## Rules

- **Models:** coding/implementation subagents use DeepSeek; read-only research/review subagents use GPT Luna (`tokens/openai/gpt-6-luna`) only; the session model orchestrates and never silently switches.
- **Parallelism:** at most 4 subagents at once, only for work with no shared files or ordering dependency, each in its own worktree/branch (§10 of the master prompt). Freeze interfaces first.
- **Lead ownership:** the lead alone changes root `Cargo.toml`/`Cargo.lock`, Android manifest/Gradle files and shared interfaces. Contract changes need a `docs/cr/NNN-*.md` record and merge separately.
- **Before merging a branch:** run fmt, clippy `-D warnings`, workspace tests, the relevant Android/emulator checks, and the package accept checks; verify claims against output. Never merge or push to `main` without owner approval; never force-push.
- **Review:** read-only reviewer returns PASS/FAIL with file:line findings. On FAIL, send findings back to the owner of that work.
- **Stop and ask the owner** for gate decisions, architecture/licensing changes, dropping a requirement, or device actions not yet approved. Never guess.
- **Keep records current:** update `docs/refactoring/PROGRESS.md` during refactor work and `docs/wp/` notes for package work; record measured numbers with device names.
