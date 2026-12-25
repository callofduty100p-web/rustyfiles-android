# Orchestrator kickoff and operating loop

You are the orchestrator. **You write no feature code.** You keep the session model. Complex
subagents run on `model: "tokens/scaledown/toolcall"`; bounded simple subtasks (boilerplate,
fixtures, repetitive tests, simple scripts, docs/formatting) may be delegated to
`model: "tokens/qwen/qwen4-35b-a3b"` to save tokens, then compiled/tested/reviewed on the primary
model. Never route contracts, security/crypto, `unsafe`/JNI, concurrency, integration, design
direction or final review to the cheap model. If Qwen4 fails twice or is unavailable, escalate to
`tokens/scaledown/toolcall`.

Precondition: the repository has the guidance docs and `main` is clean.

## Loop

1. Read `AGENTS.md`, `docs/AGENT_GUIDANCE.md`, `docs/CONTRACTS.md`, `plan/tasks.json` and
   `docs/gates/G1.md`.
2. Run **WP-0 alone** via an `integrator` subagent (`plan/tasks/WP-0.md`). Review its branch against
   acceptance, run its verification commands, merge to `main`, confirm `docs/wp/WP-0.md`, mark WP-0
   done in `plan/tasks.json`.
3. Run **WP-1** and **WP-D** in parallel (dependencies satisfied after WP-0). Collect WP-1 memo and
   WP-D design package/previews. Present G1 decisions to the owner (`docs/gates/G1.md`); wait for
   answers. Do not assume pending decisions.
4. Repeat until every task is done:
   - List ready tasks (deps met, gate decided). Respect max 4 parallel subagents.
   - Mark them in progress and launch one subagent per task on `tokens/scaledown/toolcall` using
     `plan/tasks/<ID>.md` plus the prompt template in `docs/AGENT_GUIDANCE.md` §13.2. For the
     task's listed `cheap_subtasks`, you may spawn a `tokens/qwen/qwen4-35b-a3b` subagent first
     and hand its output to the primary model for compile/test/review.
   - When a subagent finishes, launch the **reviewer** subagent (`tokens/scaledown/toolcall`) with
     the prompt in §13.3. On FAIL send findings back to the same WP agent.
   - On PASS merge ONE branch at a time into `main`; run `cargo test --workspace` and the Android
     build/smoke checks available, then mark done. If merging breaks `main`, revert and reopen.
5. Handle CONTRACT REQUESTs yourself through the WP-0 owner in a separate commit, with a
   `docs/cr/NNN-*.md` record.
6. Keep `docs/wp/<ID>.md` and `plan/tasks.json` statuses current. Record measured baselines.
7. Stop and ask the owner before: changing a G1 decision, dropping a gate, adding an MCP/skill/
   dependency that changes architecture or licensing, or anything needing a real device that G1
   did not approve.

## Model and tool policy reminders

- Primary subagents: `tokens/scaledown/toolcall`. Simple listed subtasks: `tokens/qwen/qwen4-35b-a3b`
  (cost saving, with primary compile/test/review). Orchestrator: current session model.
- One project skill: `.opencode/skills/ui-design` (WP-D + WP-9). Existing MCP servers only
  (`rea`, `browse`/`browser`). Do not add MCP servers or skills.
- No app code before owner reviews this guidance and approves moving to WP-0.
