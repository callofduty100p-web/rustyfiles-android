// Minimal stdio JSON-RPC smoke test for server.mjs (no deps).
import { spawn } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const child = spawn(process.execPath, [path.join(__dirname, "server.mjs")], { stdio: ["pipe", "pipe", "pipe"] });
let buf = "";
const pending = new Map();
child.stdout.on("data", (d) => {
  buf += d.toString("utf8");
  let i;
  while ((i = buf.indexOf("\n")) >= 0) {
    const line = buf.slice(0, i).trim();
    buf = buf.slice(i + 1);
    if (!line) continue;
    let msg;
    try { msg = JSON.parse(line); } catch { continue; }
    if (msg.id !== undefined && pending.has(msg.id)) {
      pending.get(msg.id)(msg);
      pending.delete(msg.id);
    }
  }
});
child.stderr.on("data", (d) => process.stderr.write("[server stderr] " + d.toString()));
let nextId = 1;
function rpc(method, params) {
  return new Promise((resolve, reject) => {
    const id = nextId++;
    pending.set(id, resolve);
    child.stdin.write(JSON.stringify({ jsonrpc: "2.0", id, method, params }) + "\n");
    setTimeout(() => reject(new Error(`timeout waiting for ${method}`)), 20000);
  });
}
const init = await rpc("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "smoke", version: "0.0.1" } });
console.log("initialize:", init.result?.serverInfo?.name, init.result?.protocolVersion);
child.stdin.write(JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized" }) + "\n");
const tools = await rpc("tools/list", {});
console.log("tools:", tools.result.tools.map((t) => t.name).join(", "));
for (const [name, args] of [
  ["get_project_state", {}],
  ["get_contract", { section: "actions" }],
  ["get_tasks", { status: "todo" }],
  ["search", { query: "AppActions.action", scope: "ui", max_results: 3 }],
  ["list_files", { subdir: "crates/rfa-ui/ui" }],
  ["get_handoff", {}],
]) {
  const r = await rpc("tools/call", { name, arguments: args });
  const txt = r.result?.content?.[0]?.text || JSON.stringify(r);
  console.log(`\n=== ${name} ${JSON.stringify(args)} (${txt.length} chars) ===`);
  console.log(txt.slice(0, 900));
}
const res = await rpc("resources/list", {});
console.log("\nresources:", res.result.resources.map((r) => r.uri).join(", "));
const prompts = await rpc("prompts/list", {});
console.log("prompts:", prompts.result.prompts.map((p) => p.name).join(", "));
child.kill();
process.exit(0);
