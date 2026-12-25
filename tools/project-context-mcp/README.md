# rfa-project-context MCP server

Project memory for the **RustyFiles Pro → Rust + Slint rewrite** so a new or non-orchestrator agent can resume work without hallucinating.

- Transport: stdio (official `@modelcontextprotocol/sdk`, low-level API; no build step — plain ESM).
- Repo root: resolved as `../..` from this folder (override with env `RFA_REPO_ROOT`).
- Context docs live in [`context/`](context/): overview, progress, progress log, architecture, pitfalls, task board, decisions, build recipes, prototype map.
- The contract served by `get_contract` is the LIVE file `crates/rfa-ui/UI_CONTRACT.md`.

## Tools
| Tool | Purpose |
|---|---|
| `get_project_state` | **Start here.** Live git branch/head/recent commits, changed/untracked files, line-count inventory of `crates/rfa-ui/src` + `ui`, expected-file checklist, TODO markers, task counts + progress doc. |
| `get_handoff` | Full briefing for a resuming agent (overview + live state + progress + tasks + contract views/actions + pitfalls + build recipes). |
| `get_contract` | `UI_CONTRACT.md` (or section: `globals`, `types`, `widgets`, `views`, `actions`, `breakpoints`, `gotchas`). |
| `get_architecture`, `get_pitfalls`, `get_build_help`, `get_prototype_map`, `get_decisions` | The matching context docs. |
| `get_tasks` / `update_task` | Read task board / set status (`todo|doing|verify|blocked|done`), owner, note. |
| `log_progress` | Append dated entry to `context/01-progress-log.md`. |
| `read_file` | Read any repo file with line numbers (`.git`/`node_modules` blocked, 400 lines/call). |
| `list_files` | Inventory a subdir (default `crates/rfa-ui`) with sizes + line counts. |
| `search` | Case-insensitive literal search (`scope`: `all|context|ui|src|contract|<subdir>`). |

Resources: `rfa://overview`, `rfa://progress`, `rfa://progress-log`, `rfa://architecture`, `rfa://pitfalls`, `rfa://tasks`, `rfa://decisions`, `rfa://build`, `rfa://prototype-map`, `rfa://contract`.
Prompts: `resume-rustyfiles-work`, `record-handoff`.

## Register in OpenCode (user config `~/.config/opencode/opencode.jsonc`, under `"mcp": { "servers": { ... } }`)
```jsonc
"rfa-context": {
  "type": "local",
  "command": ["C:\\Program Files\\nodejs\\node.exe", "C:\\Users\\Sharif\\rf-rust\\tools\\project-context-mcp\\server.mjs"],
  "cwd": "C:\\Users\\Sharif\\rf-rust",
  "environment": { "RFA_REPO_ROOT": "C:\\Users\\Sharif\\rf-rust" }
}
```
Or in another MCP client (e.g. Claude Desktop / generic stdio):
```json
{ "mcpServers": { "rfa-context": { "command": "node", "args": ["C:/Users/Sharif/rf-rust/tools/project-context-mcp/server.mjs"], "env": { "RFA_REPO_ROOT": "C:/Users/Sharif/rf-rust" } } } }
```

## Install / test manually
```powershell
cd C:\Users\Sharif\rf-rust\tools\project-context-mcp
npm install
# quick protocol smoke test (initialize + tools/list + get_project_state)
node smoke-test.mjs
```
The server writes logs to stderr only; stdout is reserved for JSON-RPC.

## Maintaining the memory
- After meaningful work: `update_task` + `log_progress` (or edit `context/*.md`).
- Keep `context/01-progress.md` short and dated; put verbose history in `01-progress-log.md`.
- Add any newly verified Slint/environment facts to `context/03-pitfalls.md`.
- `get_project_state` always returns live git/file facts, so stale prose is detectable.
