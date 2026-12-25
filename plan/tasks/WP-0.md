# WP-0 — Contracts, scaffolding and upstream feasibility

- **Agent role:** integrator (run alone, serial in Wave 0)
- **Model (primary):** `tokens/scaledown/toolcall`
- **Cheap-model subtasks (optional):** `tokens/qwen/qwen4-35b-a3b` for workspace stub
  boilerplate, sample fixture data in `rfa-mock`, and docs/formatting; contracts/workspace design
  and feasibility judgement stay on primary.
- **Depends on:** nothing
- **Owns:** root `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `.gitignore`, `crates/rfa-api/`,
  `crates/rfa-mock/`, `UPSTREAM.md`, `NOTICE`, `docs/wp/WP-0.md`
- **Read:** `AGENTS.md`, `docs/AGENT_GUIDANCE.md`, `docs/CONTRACTS.md`,
  `docs/CASE_STUDY_RUSTYFILES.md`
- **Skills/MCP:** none required; `rea` only if you inspect an artifact (cite Evidence IDs)

## Do

1. Create the Rust workspace (`resolver = "3"`, edition 2024 unless blocked) with members for the
   full planned crate list as empty/stub crates or placeholders as appropriate, and `.gitignore`.
   Pin the toolchain in `rust-toolchain.toml`.
2. Make the workspace build for host and add the `aarch64-linux-android` target setup notes.
   Note: the machine currently has no `cargo`/`rustc` in PATH — report installation as a
   prerequisite if still missing; do not fake build output.
3. In a scratch workspace outside the repo, run `cargo check --target aarch64-linux-android` on
   upstream `rf-core`, `rf-archive`, `rf-convert` and `rf-nearby` (clone at commit
   `2fab328136c265ca2cedc6781af96cbe281e33af` or record your commit). Record every failure per
   crate. The case study notes the upstream 1.3.1-beta.1 already has some non-Windows branches
   (`rf-archive` names/timeconv/volume/lib rename_new, `rf-core` textload) and that `rf-archive`
   pulls `rarchive`/`hadris-*` — verify actual failures rather than relying on the draft.
4. Recommend how to bring crates in (fork into `crates/` with `UPSTREAM.md` tracking, or rewrite).
   Draft `UPSTREAM.md` and `NOTICE` with MIT attribution for upstream `gelenmedya/rustyfiles`.
5. Freeze `rfa-api` from `docs/CONTRACTS.md`: write real Rust code/types/traits/errors, document
   every deviation from the proposal in `docs/wp/WP-0.md`. Keep it minimal and dependency-light.
6. Write `rfa-mock`: synthetic backends/folders of 1k, 10k, 100k and 1M entries with realistic
   names, types, sizes, long/Unicode names, and predictable latencies for cancellation tests, so
   UI work can start immediately. Provide host-test fakes for bridge traits too.
7. Write `docs/wp/WP-0.md` (decisions, verification commands/results, feasibility matrix).

## Verify / Accept

- Workspace builds on host (`cargo build` / `cargo test --workspace`); Android target check status
  recorded accurately (pass or exact failure).
- Contracts reviewed by the orchestrator; `docs/CONTRACTS.md` deviations documented.
- `rfa-mock` serves 100k entries with a test proving count and cancellation; 1M optionally smoke.
- Note lists port feasibility per upstream crate with exact commands and errors.
- Commit on branch `wp/0-scaffolding`, report per `docs/AGENT_GUIDANCE.md` §13.4.
