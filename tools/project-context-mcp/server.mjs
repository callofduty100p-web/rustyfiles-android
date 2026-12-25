#!/usr/bin/env node
// rfa-project-context MCP server — live project memory for the RustyFiles Pro Rust+Slint rewrite.
// Transport: stdio (JSON-RPC). Logs go to stderr only.
import { Server } from "@modelcontextprotocol/sdk/server/index.js";
import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";
import {
  CallToolRequestSchema,
  ListToolsRequestSchema,
  ListResourcesRequestSchema,
  ReadResourceRequestSchema,
  ListPromptsRequestSchema,
  GetPromptRequestSchema,
} from "@modelcontextprotocol/sdk/types.js";
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(process.env.RFA_REPO_ROOT || path.join(__dirname, "..", ".."));
const CTX_DIR = path.join(__dirname, "context");
const CONTRACT_PATH = path.join(REPO_ROOT, "crates", "rfa-ui", "UI_CONTRACT.md");
const TASKS_PATH = path.join(CTX_DIR, "04-tasks.md");
const PROGRESS_LOG_PATH = path.join(CTX_DIR, "01-progress-log.md");
const SKIP_DIRS = new Set(["node_modules", "target", ".git", "dist", "build", "proto-shots"]);
const TEXT_EXT = new Set([".rs", ".slint", ".md", ".toml", ".json", ".jsonc", ".ts", ".tsx", ".js", ".mjs", ".css", ".html", ".txt", ".yml", ".yaml", ".ps1", ".sh", ".lock", ".gitignore"]);
const MAX_READ_CHARS = 60000;

function ctx(name) {
  try {
    return fs.readFileSync(path.join(CTX_DIR, name), "utf8");
  } catch (e) {
    return `(missing context file ${name}: ${e.message})`;
  }
}
function readMaybe(p) {
  try { return fs.readFileSync(p, "utf8"); } catch { return ""; }
}
function clip(text, n = MAX_READ_CHARS) {
  if (text.length <= n) return text;
  return text.slice(0, n) + `\n\n...[truncated ${text.length - n} chars]`;
}
function git(args) {
  try {
    return execFileSync("git", args, { cwd: REPO_ROOT, encoding: "utf8", timeout: 8000, stdio: ["ignore", "pipe", "ignore"] }).trim();
  } catch {
    return "";
  }
}
function safeResolve(rel) {
  const p = path.resolve(REPO_ROOT, rel);
  const root = path.resolve(REPO_ROOT);
  if (p !== root && !p.startsWith(root + path.sep)) throw new Error(`path escapes repo root: ${rel}`);
  const relNorm = path.relative(root, p).replaceAll("\\", "/");
  if (relNorm === ".git" || relNorm.startsWith(".git/") || relNorm.includes("/node_modules/") || relNorm.startsWith("node_modules/")) {
    throw new Error(`path not allowed: ${rel}`);
  }
  return p;
}
function walk(dir, out = [], depth = 0, maxDepth = 8) {
  if (depth > maxDepth) return out;
  let entries = [];
  try { entries = fs.readdirSync(dir, { withFileTypes: true }); } catch { return out; }
  for (const ent of entries) {
    if (ent.name.startsWith(".") && depth === 0 && ent.isDirectory() && ent.name !== ".opencode") continue;
    if (SKIP_DIRS.has(ent.name)) continue;
    const full = path.join(dir, ent.name);
    if (ent.isDirectory()) walk(full, out, depth + 1, maxDepth);
    else if (ent.isFile()) out.push(full);
  }
  return out;
}
function lineCount(p) {
  try {
    const buf = fs.readFileSync(p);
    if (buf.length > 2_000_000) return -1;
    let n = 0;
    for (let i = 0; i < buf.length; i++) if (buf[i] === 10) n++;
    return n + 1;
  } catch { return -1; }
}
function inventory(subdir, maxDepth = 4) {
  const base = safeResolve(subdir);
  const files = walk(base, [], 0, maxDepth);
  return files
    .map((f) => {
      const rel = path.relative(REPO_ROOT, f).replaceAll("\\", "/");
      const ext = path.extname(f).toLowerCase();
      const st = fs.statSync(f);
      return { path: rel, bytes: st.size, lines: TEXT_EXT.has(ext) ? lineCount(f) : null };
    })
    .sort((a, b) => a.path.localeCompare(b.path));
}
function liveState() {
  const status = git(["status", "--porcelain=v1"]).split(/\r?\n/).filter(Boolean);
  const state = {
    repoRoot: REPO_ROOT,
    generatedAt: new Date().toISOString(),
    branch: git(["rev-parse", "--abbrev-ref", "HEAD"]),
    head: git(["log", "-1", "--format=%h %ad %s", "--date=iso"]),
    recentCommits: git(["log", "-8", "--format=%h %ad %s", "--date=short"]).split(/\r?\n/).filter(Boolean),
    workingTree: { changed: status.filter((l) => !l.startsWith("??")), untracked: status.filter((l) => l.startsWith("??")) },
    remotes: git(["remote", "-v"]).split(/\r?\n/).filter(Boolean),
    contractPresent: fs.existsSync(CONTRACT_PATH),
    rfaUiSrc: inventory("crates/rfa-ui/src"),
    rfaUiUi: inventory("crates/rfa-ui/ui"),
    expectedFiles: {
      "src/vm.rs": fs.existsSync(safeResolve("crates/rfa-ui/src/vm.rs")),
      "src/store.rs": fs.existsSync(safeResolve("crates/rfa-ui/src/store.rs")),
      "src/app.rs": fs.existsSync(safeResolve("crates/rfa-ui/src/app.rs")),
      "ui/app.slint is placeholder": readMaybe(path.join(REPO_ROOT, "crates/rfa-ui/ui/app.slint")).length < 400,
      "_kitcheck.slint left behind (should be deleted)": fs.existsSync(safeResolve("crates/rfa-ui/ui/_kitcheck.slint")),
      "src/main.rs mentions screenshot": /screenshot/i.test(readMaybe(path.join(REPO_ROOT, "crates/rfa-ui/src/main.rs"))),
    },
    markers: {},
  };
  // TODO/FIXME/placeholder markers in rfa-ui
  const marks = [];
  for (const f of [...state.rfaUiSrc, ...state.rfaUiUi]) {
    const ext = path.extname(f.path).toLowerCase();
    if (![".rs", ".slint"].includes(ext)) continue;
    const text = readMaybe(path.join(REPO_ROOT, f.path));
    text.split(/\r?\n/).forEach((line, i) => {
      if (/\b(TODO|FIXME|XXX|placeholder|not implemented|unimplemented!|todo!)\b/i.test(line)) {
        marks.push(`${f.path}:${i + 1}: ${line.trim().slice(0, 140)}`);
      }
    });
  }
  state.markers = marks.slice(0, 40);
  return state;
}
function contractSection(section) {
  const doc = readMaybe(CONTRACT_PATH);
  if (!doc) return "(UI_CONTRACT.md missing)";
  const s = (section || "all").toLowerCase();
  if (s === "all") return clip(doc);
  const lines = doc.split(/\r?\n/);
  const idx = lines.findIndex((l) => l.startsWith("## "));
  if (idx < 0) return clip(doc);
  const sections = [];
  let cur = null;
  for (let i = 0; i < lines.length; i++) {
    if (/^## /.test(lines[i])) {
      if (cur) sections.push(cur);
      cur = { title: lines[i], body: [lines[i]] };
    } else if (cur) cur.body.push(lines[i]);
  }
  if (cur) sections.push(cur);
  const matchers = {
    globals: /global/i,
    types: /VM structs|AppVm/i,
    structs: /VM structs|AppVm/i,
    vm: /VM structs|AppVm/i,
    widgets: /widget/i,
    views: /View components/i,
    actions: /Action names/i,
    breakpoints: /Breakpoint/i,
    gotchas: /gotcha/i,
  };
  const re = matchers[s] || new RegExp(s, "i");
  const hit = sections.filter((x) => re.test(x.title)).map((x) => x.body.join("\n")).join("\n\n");
  return clip(hit || `(no section matching '${section}'; available: ${sections.map((x) => x.title.replace(/^## /, "")).join(" | ")})`);
}
function searchRepo(query, scope, maxResults) {
  if (!query) throw new Error("query required");
  const q = query.toLowerCase();
  let bases;
  switch ((scope || "all").toLowerCase()) {
    case "context": bases = [CTX_DIR]; break;
    case "ui": bases = [safeResolve("crates/rfa-ui/ui")]; break;
    case "src": bases = [safeResolve("crates/rfa-ui/src")]; break;
    case "contract": bases = [CONTRACT_PATH]; break;
    case "all": bases = [safeResolve("crates/rfa-ui"), CTX_DIR, safeResolve("scripts")]; break;
    default: bases = [safeResolve(scope)]; break;
  }
  const results = [];
  for (const base of bases) {
    let files = [];
    try {
      const st = fs.statSync(base);
      files = st.isDirectory() ? walk(base) : [base];
    } catch { continue; }
    for (const f of files) {
      const ext = path.extname(f).toLowerCase();
      if (!TEXT_EXT.has(ext) && path.basename(f) !== "Cargo.toml") continue;
      if (f.includes(`${path.sep}node_modules${path.sep}`)) continue;
      let text;
      try {
        const st = fs.statSync(f);
        if (st.size > 1_500_000) continue;
        text = fs.readFileSync(f, "utf8");
      } catch { continue; }
      if (!text.toLowerCase().includes(q)) continue;
      const lines = text.split(/\r?\n/);
      for (let i = 0; i < lines.length; i++) {
        if (lines[i].toLowerCase().includes(q)) {
          results.push(`${path.relative(REPO_ROOT, f).replaceAll("\\", "/")}:${i + 1}: ${lines[i].trim().slice(0, 200)}`);
          if (results.length >= maxResults) return results;
        }
      }
    }
  }
  return results;
}
function taskRows() {
  const doc = readMaybe(TASKS_PATH);
  return doc.split(/\r?\n/).filter((l) => /^\|\s*T\d+\s*\|/.test(l));
}
function taskSummary() {
  const counts = {};
  for (const row of taskRows()) {
    const cells = row.split("|").map((c) => c.trim());
    const status = (cells[3] || "").toLowerCase();
    counts[status] = (counts[status] || 0) + 1;
  }
  return counts;
}

const TOOLS = [
  {
    name: "get_project_state",
    description: "START HERE. Returns live ground truth for the RustyFiles rewrite: git branch/head/recent commits, uncommitted+untracked files, inventory of crates/rfa-ui src+ui with line counts, expected-file checklist, TODO markers, task-status counts, plus the human progress doc. Use before trusting any cached assumption.",
    inputSchema: { type: "object", properties: { include_progress_doc: { type: "boolean", description: "include context/01-progress.md (default true)" } } },
  },
  {
    name: "get_handoff",
    description: "One-shot briefing for a new/resuming agent: overview rules, progress, task board, live git state, contract action+component summary, and top pitfalls. Call this first if you are taking over the project.",
    inputSchema: { type: "object", properties: {} },
  },
  {
    name: "get_contract",
    description: "Returns crates/rfa-ui/UI_CONTRACT.md (authoritative Slint VM structs, globals, widgets, views, action names). Optional section filter: all|globals|types|widgets|views|actions|breakpoints|gotchas.",
    inputSchema: { type: "object", properties: { section: { type: "string", description: "all (default) or a section keyword" } } },
  },
  {
    name: "get_architecture",
    description: "Architecture doc: crate layout, globals/VM data flow, view component map, Rust data-layer API summary, tokens.",
    inputSchema: { type: "object", properties: {} },
  },
  {
    name: "get_pitfalls",
    description: "Verified Slint 1.19.1 facts, environment traps (no local cargo, gh CLI path, codespace ssh, push lock), and process lessons. Read before writing Slint or running builds.",
    inputSchema: { type: "object", properties: {} },
  },
  {
    name: "get_build_help",
    description: "Exact commands: isolated Slint compile check (scripts/cs-slint-check.ps1), Codespace cargo test/build, screenshot mode plan, file transfer fallback.",
    inputSchema: { type: "object", properties: {} },
  },
  {
    name: "get_prototype_map",
    description: "Map of prototype/src files and what each defines (the prototype is the visual+behavioral source of truth).",
    inputSchema: { type: "object", properties: {} },
  },
  {
    name: "get_decisions",
    description: "Decisions log (branch strategy, Slint pin, architecture, icon approach, data approach, subagent policy, build loop).",
    inputSchema: { type: "object", properties: {} },
  },
  {
    name: "get_tasks",
    description: "Task board (ID, task, status, owner, files, notes). Optional status filter (todo|doing|verify|blocked|done).",
    inputSchema: { type: "object", properties: { status: { type: "string", description: "filter by status (case-insensitive)" } } },
  },
  {
    name: "update_task",
    description: "Update a task row in context/04-tasks.md: status (todo|doing|verify|blocked|done), optional owner and note.",
    inputSchema: {
      type: "object",
      properties: {
        id: { type: "string", description: "Task ID e.g. T9" },
        status: { type: "string", description: "todo | doing | verify | blocked | done" },
        owner: { type: "string", description: "optional new owner" },
        note: { type: "string", description: "optional new Notes cell text" },
      },
      required: ["id", "status"],
    },
  },
  {
    name: "log_progress",
    description: "Append a dated entry to context/01-progress-log.md (call when you finish meaningful work so the next agent knows).",
    inputSchema: {
      type: "object",
      properties: {
        summary: { type: "string", description: "one-line summary" },
        details: { type: "string", description: "optional details (results, errors, next steps)" },
        files: { type: "string", description: "optional comma-separated files touched" },
        agent: { type: "string", description: "agent/model identifier" },
      },
      required: ["summary"],
    },
  },
  {
    name: "read_file",
    description: "Read a repo file (path relative to repo root; .git/node_modules blocked). Optional start_line/end_line (1-based, max 400 lines per call, text capped at 60k chars).",
    inputSchema: {
      type: "object",
      properties: {
        path: { type: "string", description: "e.g. crates/rfa-ui/ui/types.slint" },
        start_line: { type: "integer" },
        end_line: { type: "integer" },
      },
      required: ["path"],
    },
  },
  {
    name: "list_files",
    description: "List files under a repo subdirectory with byte size and line count. Defaults to crates/rfa-ui.",
    inputSchema: { type: "object", properties: { subdir: { type: "string" }, max_depth: { type: "integer" } } },
  },
  {
    name: "search",
    description: "Case-insensitive literal search across the repo text files (crates/rfa-ui, tools context, scripts by default). Use to find action names, fields, icon names, TODOs.",
    inputSchema: {
      type: "object",
      properties: {
        query: { type: "string" },
        scope: { type: "string", description: "all (default) | context | ui | src | contract | any relative subdir" },
        max_results: { type: "integer", description: "default 40" },
      },
      required: ["query"],
    },
  },
];

const RESOURCES = [
  ["rfa://overview", "00-overview.md", "Mission, user requirements, hard rules, agent rules"],
  ["rfa://progress", "01-progress.md", "Human progress snapshot (done / verify / next)"],
  ["rfa://progress-log", "01-progress-log.md", "Append-only progress log"],
  ["rfa://architecture", "02-architecture.md", "Architecture, data flow, module APIs, tokens"],
  ["rfa://pitfalls", "03-pitfalls.md", "Slint 1.19.1 facts, environment traps, lessons"],
  ["rfa://tasks", "04-tasks.md", "Task board"],
  ["rfa://decisions", "05-decisions.md", "Decisions log"],
  ["rfa://build", "06-build-and-verify.md", "Build/test/screenshot recipes"],
  ["rfa://prototype-map", "07-prototype-map.md", "Prototype source map"],
  ["rfa://contract", null, "UI_CONTRACT.md (live file)"],
];

function textResult(text) {
  return { content: [{ type: "text", text: clip(String(text)) }] };
}
function errorResult(msg) {
  return { content: [{ type: "text", text: `ERROR: ${msg}` }], isError: true };
}

const server = new Server(
  { name: "rfa-project-context", version: "0.1.0" },
  { capabilities: { tools: {}, resources: {}, prompts: {} } }
);

server.setRequestHandler(ListToolsRequestSchema, async () => ({ tools: TOOLS }));

server.setRequestHandler(CallToolRequestSchema, async (req) => {
  const name = req.params.name;
  const a = req.params.arguments || {};
  try {
    switch (name) {
      case "get_project_state": {
        const includeDoc = a.include_progress_doc !== false;
        const st = liveState();
        const parts = [
          "# LIVE STATE (generated from git + filesystem)",
          JSON.stringify(st, null, 2),
          "# TASK STATUS COUNTS",
          JSON.stringify(taskSummary(), null, 2),
        ];
        if (includeDoc) parts.push("# PROGRESS DOC (context/01-progress.md)", ctx("01-progress.md"));
        return textResult(parts.join("\n\n"));
      }
      case "get_handoff": {
        const st = liveState();
        const actionsDoc = contractSection("actions");
        const viewsDoc = contractSection("views");
        const lines = [
          "# HANDOFF BRIEFING — RustyFiles Pro (Rust + Slint rewrite)",
          "## 1. Overview & rules", ctx("00-overview.md"),
          "## 2. Live repo state", JSON.stringify({ branch: st.branch, head: st.head, recentCommits: st.recentCommits, workingTree: st.workingTree, expectedFiles: st.expectedFiles, taskCounts: taskSummary() }, null, 2),
          "## 3. Progress doc", ctx("01-progress.md"),
          "## 4. Task board", ctx("04-tasks.md"),
          "## 5. Contract — views", viewsDoc,
          "## 6. Contract — actions", actionsDoc,
          "## 7. Pitfalls", ctx("03-pitfalls.md"),
          "## 8. Build recipes", ctx("06-build-and-verify.md"),
        ];
        return textResult(lines.join("\n\n"));
      }
      case "get_contract": return textResult(contractSection(a.section));
      case "get_architecture": return textResult(ctx("02-architecture.md"));
      case "get_pitfalls": return textResult(ctx("03-pitfalls.md"));
      case "get_build_help": return textResult(ctx("06-build-and-verify.md"));
      case "get_prototype_map": return textResult(ctx("07-prototype-map.md"));
      case "get_decisions": return textResult(ctx("05-decisions.md"));
      case "get_tasks": {
        const doc = ctx("04-tasks.md");
        if (!a.status) return textResult(doc);
        const want = String(a.status).toLowerCase();
        const rows = taskRows().filter((r) => (r.split("|")[3] || "").trim().toLowerCase() === want);
        return textResult(`# Tasks with status '${want}'\n\n${rows.join("\n") || "(none)"}`);
      }
      case "update_task": {
        const status = String(a.status || "").toLowerCase();
        const allowed = ["todo", "doing", "verify", "blocked", "done"];
        if (!allowed.includes(status)) throw new Error(`invalid status '${a.status}' (allowed: ${allowed.join("|")})`);
        const id = String(a.id || "").toUpperCase();
        const doc = readMaybe(TASKS_PATH);
        const lines = doc.split(/\r?\n/);
        let changed = null;
        for (let i = 0; i < lines.length; i++) {
          if (new RegExp(`^\\|\\s*${id}\\s*\\|`).test(lines[i])) {
            const cells = lines[i].split("|");
            // cells[0] = "" (before first |), cells[1]=ID, [2]=Task, [3]=Status, [4]=Owner, [5]=Files, [6]=Notes, last=""
            cells[3] = ` ${status} `;
            if (a.owner !== undefined) cells[4] = ` ${a.owner} `;
            if (a.note !== undefined) cells[6] = ` ${String(a.note).replaceAll("|", "/")} `;
            changed = cells.join("|");
            lines[i] = changed;
            break;
          }
        }
        if (!changed) throw new Error(`task ${id} not found`);
        fs.writeFileSync(TASKS_PATH, lines.join("\n"), "utf8");
        return textResult(`Updated: ${changed}`);
      }
      case "log_progress": {
        const ts = new Date().toISOString().replace(/\.\d+Z$/, "Z");
        const bits = [`- ${ts} — ${String(a.summary || "").trim()}`];
        if (a.agent) bits.push(`  - agent: ${a.agent}`);
        if (a.details) bits.push(`  - details: ${String(a.details).trim()}`);
        if (a.files) bits.push(`  - files: ${a.files}`);
        fs.appendFileSync(PROGRESS_LOG_PATH, bits.join("\n") + "\n", "utf8");
        return textResult(`Logged:\n${bits.join("\n")}`);
      }
      case "read_file": {
        const p = safeResolve(String(a.path || ""));
        if (!fs.existsSync(p)) throw new Error(`not found: ${a.path}`);
        if (fs.statSync(p).isDirectory()) throw new Error(`${a.path} is a directory; use list_files`);
        const text = fs.readFileSync(p, "utf8");
        const all = text.split(/\r?\n/);
        const start = Math.max(1, a.start_line ? Math.floor(a.start_line) : 1);
        const end = Math.min(all.length, a.end_line ? Math.floor(a.end_line) : start + 399);
        const out = [];
        for (let i = start; i <= end; i++) out.push(`${i}: ${all[i - 1]}`);
        const more = end < all.length ? `\n...[showing ${start}-${end} of ${all.length} lines]` : `\n...(end of file, ${all.length} lines)`;
        return textResult(out.join("\n") + more);
      }
      case "list_files": {
        const sub = a.subdir || "crates/rfa-ui";
        const inv = inventory(sub, a.max_depth || 4);
        return textResult(inv.map((f) => (f.lines !== null ? `${f.path}  (${f.lines} lines, ${f.bytes} B)` : `${f.path}  (${f.bytes} B)`)).join("\n") || "(no files)");
      }
      case "search": {
        const rows = searchRepo(String(a.query || ""), a.scope || "all", a.max_results ? Math.floor(a.max_results) : 40);
        return textResult(rows.length ? rows.join("\n") : "(no matches)");
      }
      default:
        return errorResult(`unknown tool: ${name}`);
    }
  } catch (e) {
    return errorResult(e instanceof Error ? e.message : String(e));
  }
});

server.setRequestHandler(ListResourcesRequestSchema, async () => ({
  resources: RESOURCES.map(([uri, , desc]) => ({ uri, name: uri.replace("rfa://", ""), description: desc, mimeType: "text/markdown" })),
}));

server.setRequestHandler(ReadResourceRequestSchema, async (req) => {
  const uri = req.params.uri;
  const hit = RESOURCES.find(([u]) => u === uri);
  let text = `(unknown resource ${uri})`;
  if (hit) text = hit[1] ? ctx(hit[1]) : readMaybe(CONTRACT_PATH);
  if (uri === "rfa://progress-state") text = JSON.stringify(liveState(), null, 2);
  return { contents: [{ uri, mimeType: "text/markdown", text: clip(text) }] };
});

const PROMPTS = [
  {
    name: "resume-rustyfiles-work",
    description: "Briefing prompt for an agent taking over the RustyFiles Pro Rust+Slint rewrite.",
    arguments: [],
  },
  {
    name: "record-handoff",
    description: "Instructions to record your results in the project memory before finishing.",
    arguments: [],
  },
];
server.setRequestHandler(ListPromptsRequestSchema, async () => ({ prompts: PROMPTS }));
server.setRequestHandler(GetPromptRequestSchema, async (req) => {
  if (req.params.name === "resume-rustyfiles-work") {
    return {
      description: "Resume RustyFiles rewrite",
      messages: [{
        role: "user",
        content: {
          type: "text",
          text: "You are taking over the RustyFiles Pro Rust + Slint rewrite in C:\\Users\\Sharif\\rf-rust (branch rust-rewrite). BEFORE doing anything else, call the rfa-project-context MCP tools in this order: get_handoff (full briefing: rules, live git state, progress, tasks, contract summary, pitfalls, build recipes). Then read the actual files you will touch. Ground truth is the files and git; do not invent files, APIs or Slint syntax. Respect file ownership, the single global AppActions.action callback, VmStore.vm for data, and the push-lock/Codespace build rules. Pick the next `todo` task from the task board (or the task your prompt assigns), implement it, verify with scripts\\cs-slint-check.ps1 or a Codespace cargo run, then call update_task + log_progress before reporting back compactly.",
        },
      }],
    };
  }
  return {
    description: "Record handoff",
    messages: [{
      role: "user",
      content: {
        type: "text",
        text: "Before finishing: call rfa-project-context tools update_task (set each task you touched to done/verify/blocked with a short note) and log_progress (summary, details, files, agent). If you learned a non-obvious Slint/environment fact, add it to context/03-pitfalls.md or report it to the orchestrator. Then give a compact report: files + line counts, actual compile/test output status, deviations, open issues.",
      },
    }],
  };
});

const transport = new StdioServerTransport();
await server.connect(transport);
console.error(`[rfa-project-context] ready (repo: ${REPO_ROOT})`);
