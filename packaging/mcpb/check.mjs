// Unpacks an extension and uses it the way the Claude desktop app does.
// Usage: node packaging/mcpb/check.mjs <file.mcpb> <folder with survivor.json>
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";

const [bundle, models] = process.argv.slice(2).map((path) => resolve(path));
const folder = mkdtempSync(join(tmpdir(), "mcpb-"));
const windows = process.platform === "win32";
// On Windows npx is a script, which needs a shell.
const quote = (path) => (windows ? `"${path}"` : path);
execFileSync("npx", ["--yes", "@anthropic-ai/mcpb@2.1.2", "unpack", quote(bundle), quote(folder)], {
  stdio: "inherit",
  shell: windows,
});

const manifest = JSON.parse(readFileSync(join(folder, "manifest.json"), "utf8"));
const config = manifest.server.mcp_config;
const fill = (text) =>
  text
    .replaceAll("${__dirname}", folder)
    .replaceAll("${user_config.models}", models)
    .replaceAll("${user_config.allow_write}", "false");
const command = fill(config.platform_overrides[process.platform]?.command ?? config.command);
const server = spawn(command, config.args.map(fill), { stdio: ["pipe", "pipe", "inherit"] });

const fail = (why) => {
  console.error(`The extension does not work: ${why}`);
  server.kill();
  process.exit(1);
};
const hex = (code) => (code === null ? "" : ` (0x${(code >>> 0).toString(16)})`);
const early = (code, signal) => fail(`the server stopped: ${signal ?? code}${hex(code)}`);
server.on("error", (error) => fail(error.message));
server.on("exit", early);
// Writing to a stopped server fails too; its exit code says more.
server.stdin.on("error", () => {});
setTimeout(() => fail("no answer within 30 seconds"), 30_000).unref();

const waiting = new Map();
createInterface({ input: server.stdout }).on("line", (line) => {
  const message = JSON.parse(line);
  waiting.get(message.id)?.(message);
});
const send = (message) => server.stdin.write(JSON.stringify({ jsonrpc: "2.0", ...message }) + "\n");
let next = 0;
const ask = async (method, params) => {
  const id = next++;
  const answer = new Promise((done) => waiting.set(id, done));
  send({ id, method, params });
  const { result, error } = await answer;
  if (error || result.isError) fail(`${method}: ${JSON.stringify(error ?? result.content)}`);
  return result;
};

const { serverInfo } = await ask("initialize", {
  protocolVersion: "2025-06-18",
  capabilities: {},
  clientInfo: { name: "check", version: "1" },
});
if (serverInfo.version !== manifest.version) fail(`version ${serverInfo.version}, not ${manifest.version}`);
send({ method: "notifications/initialized" });
const { tools } = await ask("tools/list", {});
const report = await ask("tools/call", { name: "run_sim", arguments: { model: "survivor.json" } });
if (!report.structuredContent?.targets?.length) fail("run_sim gave no targets");
server.off("exit", early);
server.kill();
console.log(`${serverInfo.name} ${serverInfo.version} works: ${tools.length} tools, and a simulation ran`);
process.exit(0);
