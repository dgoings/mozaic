// packages/ds9-carrier/src/carrier.ts
import { spawn as spawn5 } from "node:child_process";
import { createHash as createHash3, randomBytes } from "node:crypto";
import { readFileSync as readFileSync4 } from "node:fs";
import { dirname as dirname3, join as join4 } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs as parseArgs3 } from "node:util";

// packages/ds9-carrier/src/acp.ts
var SANDBOX_HOME = "/home/agent";
var SANDBOX_WORKSPACE = `${SANDBOX_HOME}/workspace`;
var starts = new Set(["session/new", "session/load", "session/resume"]);
function message(line) {
  try {
    const value = JSON.parse(line);
    return typeof value === "object" && value !== null && !Array.isArray(value) ? value : null;
  } catch {
    return null;
  }
}
var isRequest = (m) => typeof m.method === "string" && m.id !== undefined && m.id !== null;
var isReply = (m) => m.method === undefined && m.id !== undefined && m.id !== null;
var idKey = (id) => JSON.stringify(id) ?? "null";
function summary(m, bytes) {
  if (!m)
    return `a line that isn't JSON-RPC, ${bytes} bytes`;
  const id = m.id === undefined ? "" : ` #${idKey(m.id).slice(0, 40)}`;
  if (typeof m.method === "string")
    return `${m.method.slice(0, 80)}${id}, ${bytes} bytes`;
  return `${m.error === undefined ? "reply" : "error"}${id}, ${bytes} bytes`;
}
var errorReply = (id, text) => JSON.stringify({ jsonrpc: "2.0", id, error: { code: -32000, message: text } });
function forSandbox(m, servers = () => []) {
  if (typeof m.method !== "string" || !starts.has(m.method))
    return false;
  const params = m.params;
  if (typeof params !== "object" || params === null)
    return false;
  const fields = params;
  fields.mcpServers = servers(fields.mcpServers);
  const cwd = fields.cwd;
  if (typeof cwd !== "string" || !(cwd === SANDBOX_HOME || cwd.startsWith(`${SANDBOX_HOME}/`)))
    fields.cwd = SANDBOX_WORKSPACE;
  return true;
}

// packages/ds9-carrier/src/bringback.ts
import { spawn as spawn2 } from "node:child_process";
import { createHash } from "node:crypto";
import {
  closeSync,
  linkSync,
  mkdirSync as mkdirSync2,
  openSync,
  readdirSync,
  readFileSync as readFileSync2,
  renameSync as renameSync2,
  rmSync as rmSync2,
  statfsSync,
  writeFileSync as writeFileSync2,
  writeSync
} from "node:fs";
import { join as join2 } from "node:path";
import { parseArgs } from "node:util";

// packages/ds9-carrier/src/sandbox.ts
import { spawn } from "node:child_process";
import { mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { userInfo } from "node:os";
import { join } from "node:path";
var OUTPUT_CAP = 1024 * 1024;
var RUN_LIMIT = 120000;
var outside = () => ({
  PATH: process.env.PATH ?? "/usr/bin:/bin:/usr/sbin:/sbin",
  HOME: userInfo().homedir
});
var cloudFlag = (side) => side === "cloud" ? ["--cloud"] : [];
var sideFlag = (side) => `--${side}`;
var isSide = (value) => value === "local" || value === "cloud";
function run(command, args, input) {
  return new Promise((done) => {
    const child = spawn(command, args, { env: outside(), stdio: ["pipe", "pipe", "pipe"] });
    let stdout = "";
    let stderr = "";
    const keep = (sofar, chunk) => sofar.length < OUTPUT_CAP ? sofar + chunk.toString("utf8") : sofar;
    child.stdout.on("data", (chunk) => {
      stdout = keep(stdout, chunk);
    });
    child.stderr.on("data", (chunk) => {
      stderr = keep(stderr, chunk);
    });
    const limit = setTimeout(() => child.kill("SIGKILL"), RUN_LIMIT);
    let finished = false;
    const end = (code, extra = "") => {
      if (finished)
        return;
      finished = true;
      clearTimeout(limit);
      done({ code, stdout, stderr: stderr + extra });
    };
    child.on("error", (error) => end(null, error.message));
    child.on("close", (code) => end(code));
    child.stdin.on("error", () => {});
    child.stdin.end(input ?? "");
  });
}
function saved(state, box) {
  try {
    const value = JSON.parse(readFileSync(join(state, "boxes", `${box}.json`), "utf8"));
    return typeof value === "object" && value !== null ? value : null;
  } catch {
    return null;
  }
}
function savedSide(state, box) {
  const side = saved(state, box)?.side;
  return isSide(side) ? side : null;
}
function savedState(state, box) {
  const said = saved(state, box)?.state;
  return typeof said === "string" ? said : null;
}
function savedNetwork(state, box) {
  const network = saved(state, box)?.network;
  return typeof network === "string" ? network : null;
}
function listedBox(listing, box) {
  try {
    const listed = JSON.parse(listing);
    const row = listed.boxes?.find((found) => found.name === box);
    if (!row || !isSide(row.where))
      return null;
    return { where: row.where, status: typeof row.status === "string" ? row.status : "unknown" };
  } catch {
    return null;
  }
}
var listedSide = (listing, box) => listedBox(listing, box)?.where ?? null;
function uploadScript(dir, files, tag) {
  const marker = `MOZAIC_DS9_${tag}_EOF`;
  const writes = Object.entries(files).map(([name, text]) => {
    const body = text.endsWith(`
`) ? text : `${text}
`;
    return `cat > "$d/${name}.part" <<'${marker}'
${body}${marker}
mv "$d/${name}.part" "$d/${name}"`;
  });
  return ["set -e", `d="${dir}"`, '[ -f "$d/ok" ] && exit 0', 'mkdir -p "$d"', ...writes, 'touch "$d/ok"', ""].join(`
`);
}
function writeStatus(state, box, preparing) {
  const file = join(state, "boxes", `${box}.status`);
  try {
    if (preparing === null) {
      rmSync(file, { force: true });
      return;
    }
    mkdirSync(join(state, "boxes"), { recursive: true });
    const part = `${file}.part-${process.pid}`;
    writeFileSync(part, JSON.stringify({ preparing }));
    renameSync(part, file);
  } catch {}
}

// packages/ds9-carrier/src/bringback.ts
var MOST_BYTES = 1024 * 1024 * 1024;
var SPARE_BYTES = 512 * 1024 * 1024;
var CHUNK_MB = 8;
var MB = 1024 * 1024;
var EXEC_LIMIT = 10 * 60000;
var OUTPUT_CAP2 = 64 * MB;
var MOST_TRIES = 20;
var WORKSPACE = "/home/agent/workspace";
var BOX = /^[a-z0-9][a-z0-9-]{0,62}$/;
var OID = /^[0-9a-f]{40}([0-9a-f]{24})?$/;
var SAFE_GIT = ["-c", "core.hooksPath=/dev/null", "-c", "core.fsmonitor=false", "-c", "transfer.fsckObjects=true"];
function parseBringBack(argv) {
  try {
    const { values } = parseArgs({
      args: argv,
      options: {
        box: { type: "string" },
        side: { type: "string" },
        folder: { type: "string" },
        out: { type: "string" },
        result: { type: "string" },
        ds9: { type: "string", default: "ds9" },
        most: { type: "string" },
        turns: { type: "string" }
      }
    });
    const { box, side, folder, out, result } = values;
    if (!box || !BOX.test(box) || !isSide(side) || !out?.startsWith("/") || !result?.startsWith("/"))
      return null;
    if (folder !== undefined && !folder.startsWith("/"))
      return null;
    const most = values.most ? Number(values.most) : MOST_BYTES;
    const turns = values.turns === undefined ? null : Number(values.turns);
    if (!(most > 0) || turns !== null && !Number.isSafeInteger(turns))
      return null;
    return { box, side, folder: folder ?? null, out, result, ds9: values.ds9 ?? "ds9", most, turns };
  } catch {
    return null;
  }
}
function running(command, args, cwd) {
  return new Promise((done) => {
    const child = spawn2(command, args, { env: outside(), cwd, stdio: ["ignore", "pipe", "pipe"] });
    const out = [];
    let size = 0;
    let stderr = "";
    child.stdout.on("data", (chunk) => {
      size += chunk.length;
      if (size <= OUTPUT_CAP2)
        out.push(chunk);
    });
    child.stderr.on("data", (chunk) => {
      stderr = (stderr + chunk.toString("utf8")).slice(-4096);
    });
    const limit = setTimeout(() => child.kill("SIGKILL"), EXEC_LIMIT);
    let finished = false;
    const end = (code, extra = "") => {
      if (finished)
        return;
      finished = true;
      clearTimeout(limit);
      const over = size > OUTPUT_CAP2 ? "it printed more than Mozaic reads" : "";
      done({ code: over ? null : code, stdout: Buffer.concat(out).toString("utf8"), stderr: stderr + extra + over });
    };
    child.on("error", (error) => end(null, error.message));
    child.on("close", (code) => end(code));
  });
}
var lastLine = (text) => text.split(`
`).map((line) => line.trim()).filter(Boolean).pop() ?? "";
async function inBox(args, script, words) {
  const argv = ["exec", args.box, sideFlag(args.side), "--cwd", WORKSPACE, "--timeout", "10m", "--json", "--"];
  const ran = await running(args.ds9, [...argv, "sh", "-c", script, "sh", ...words]);
  let said = {};
  try {
    said = JSON.parse(lastLine(ran.stdout));
  } catch {}
  if (ran.code === 0 && said.exitCode === 0 && typeof said.stdout === "string")
    return said.stdout;
  const why = said.error ?? lastLine(said.stderr ?? "") ?? "";
  throw new Error(why || lastLine(ran.stderr) || `ds9 exec exited with ${ran.code}`);
}
var prepareScript = [
  "set -e",
  'box="$1"; id="$2"',
  'git rev-parse --is-inside-work-tree >/dev/null 2>&1 || { echo "state not-a-checkout"; exit 0; }',
  'dir="$HOME/.mozaic/ds9/bring-back"',
  'mkdir -p "$dir"',
  'rm -f "$dir"/*',
  'f="$dir/$id"',
  'g() { git -c core.hooksPath=/dev/null -c commit.gpgsign=false -c user.name=Mozaic -c user.email=mozaic@localhost "$@"; }',
  "if git rev-parse -q --verify refs/tags/ds9-baseline >/dev/null; then",
  "  g add -A",
  '  g diff --binary --cached ds9-baseline > "$f"',
  "  kind=patch",
  '  [ -s "$f" ] || { echo "state nothing"; exit 0; }',
  "else",
  '  up=$(git rev-parse --abbrev-ref --symbolic-full-name "@{u}" 2>/dev/null) || { echo "state no-upstream"; exit 0; }',
  '  if [ -n "$(git status --porcelain)" ]; then g add -A; g commit -q --no-verify -m "ds9: work from $box"; fi',
  '  [ "$(git rev-list --count "$up..HEAD")" != 0 ] || { echo "state nothing"; exit 0; }',
  '  g bundle create "$f" "$up..HEAD" >/dev/null 2>&1',
  "  kind=bundle",
  "fi",
  `size=$(wc -c < "$f" | tr -d ' ')`,
  'if command -v sha256sum >/dev/null 2>&1; then sum=$(sha256sum "$f" | cut -d" " -f1); else sum=$(shasum -a 256 "$f" | cut -d" " -f1); fi',
  'echo "ready $kind $size $sum"'
].join(`
`);
var chunkScript = 'dd if="$HOME/.mozaic/ds9/bring-back/$1" bs=1048576 skip="$2" count="$3" 2>/dev/null | base64';
var cleanScript = 'rm -f "$HOME/.mozaic/ds9/bring-back/$1"';
function parsePrepared(stdout) {
  const words = lastLine(stdout).split(" ");
  if (words[0] === "state" && words.length === 2) {
    const state = words[1];
    if (state === "nothing" || state === "no-upstream" || state === "not-a-checkout")
      return { state };
    return null;
  }
  const [word, kind, size, sum] = words;
  if (word !== "ready" || words.length !== 4 || kind !== "patch" && kind !== "bundle")
    return null;
  if (!/^[0-9]{1,15}$/.test(size ?? "") || !/^[0-9a-f]{64}$/.test(sum ?? ""))
    return null;
  return { state: "ready", kind, size: Number(size), sum: sum ?? "" };
}
function roomFor(size, most, free) {
  const mb = (bytes) => `${Math.ceil(bytes / MB)} MB`;
  if (size > most)
    return `The work is ${mb(size)}, over Mozaic's ${mb(most)} limit for bringing work back`;
  if (free < size + SPARE_BYTES)
    return `The work is ${mb(size)} and this Mac has ${mb(free)} free, so Mozaic didn't write it: free some space and bring it back again`;
  return null;
}
function freeBytes(dir) {
  const stats = statfsSync(dir);
  return Number(stats.bavail) * Number(stats.bsize);
}
async function copied(args, id, size, sum, part) {
  const file = openSync(part, "wx", 384);
  const hash = createHash("sha256");
  try {
    let written = 0;
    for (let at = 0;written < size; at += CHUNK_MB) {
      const text = await inBox(args, chunkScript, [id, String(at), String(CHUNK_MB)]);
      const bytes = Buffer.from(text.replace(/\s+/g, ""), "base64");
      const expected = Math.min(CHUNK_MB * MB, size - written);
      if (bytes.length !== expected)
        throw new Error("the work came back cut short, so Mozaic didn't keep it");
      writeSync(file, bytes);
      hash.update(bytes);
      written += bytes.length;
    }
  } finally {
    closeSync(file);
  }
  if (hash.digest("hex") !== sum)
    throw new Error("the work changed on the way back, so Mozaic didn't keep it");
}
function cleanParts(out, box) {
  for (const name of readdirSync(out))
    if (name.startsWith(`.part-${box}-`))
      rmSync2(join2(out, name), { recursive: true, force: true });
}
var stamp = (now) => now.toISOString().replace(/[-:]/g, "").replace(/\..*$/, "");
function placedPatch(part, out, box, now) {
  const base = `${box}-${stamp(now)}`;
  for (let n = 1;n <= MOST_TRIES; n++) {
    const target = join2(out, n === 1 ? `${base}.patch` : `${base}-${n}.patch`);
    try {
      linkSync(part, target);
      return target;
    } catch (error) {
      if (error.code !== "EEXIST")
        throw error;
    }
  }
  throw new Error(`${MOST_TRIES} patches named ${base} already exist`);
}
var git = (folder, args) => running("git", [...SAFE_GIT, "-C", folder, ...args]);
async function gitOk(folder, args, why) {
  const ran = await git(folder, args);
  if (ran.code !== 0)
    throw new Error(`${why}: ${lastLine(ran.stderr) || `git exited with ${ran.code}`}`);
  return ran.stdout;
}
var branchNames = (box) => Array.from({ length: MOST_TRIES }, (_, at) => at === 0 ? `ds9/${box}` : `ds9/${box}-${at + 1}`);
async function checkedOut(folder) {
  const listed = await gitOk(folder, ["worktree", "list", "--porcelain"], "git couldn't list the folder's worktrees");
  return new Set(listed.split(`
`).filter((line) => line.startsWith("branch ")).map((line) => line.slice("branch ".length).trim()));
}
async function placedBranch(folder, box, head) {
  const busy = await checkedOut(folder);
  for (const name of branchNames(box)) {
    const ref = `refs/heads/${name}`;
    if (busy.has(ref))
      continue;
    const found = await git(folder, ["rev-parse", "-q", "--verify", `${ref}^{commit}`]);
    const existing = found.code === 0 ? found.stdout.trim() : null;
    if (existing === head)
      return name;
    if (existing !== null) {
      const ahead = await git(folder, ["merge-base", "--is-ancestor", existing, head]);
      if (ahead.code !== 0)
        continue;
    }
    const updated = await git(folder, ["update-ref", "-m", `ds9: brought back from ${box}`, ref, head, existing ?? ""]);
    if (updated.code === 0)
      return name;
  }
  throw new Error(`ds9/${box} and ${MOST_TRIES - 1} more names for it are taken`);
}
async function fetched(folder, bundle, box) {
  await gitOk(folder, ["rev-parse", "--git-dir"], `${folder} isn't a Git checkout on this Mac`);
  await gitOk(folder, ["bundle", "verify", "-q", bundle], `${folder} is missing commits the work builds on, so fetch its branch first`);
  const heads = await gitOk(folder, ["bundle", "list-heads", bundle], "git couldn't read the work");
  const head = heads.split(`
`).map((line) => line.trim().split(" ")).find(([, ref]) => ref === "HEAD")?.[0];
  if (!head || !OID.test(head))
    throw new Error("the work came back without a commit to put on a branch");
  await gitOk(folder, ["fetch", "-q", "--no-write-fetch-head", "--no-tags", bundle, "HEAD"], "git couldn't fetch the work");
  await gitOk(folder, ["cat-file", "-e", `${head}^{commit}`], "git couldn't find the work's commit after fetching it");
  return placedBranch(folder, box, head);
}
function writeResult(file, result) {
  mkdirSync2(join2(file, ".."), { recursive: true, mode: 448 });
  const part = `${file}.part-${process.pid}`;
  writeFileSync2(part, JSON.stringify(result), { mode: 384 });
  renameSync2(part, file);
}
var nothingSaid = {
  nothing: (box) => `${box} has nothing new to bring back`,
  "no-upstream": (box) => `${box}'s checkout has no upstream branch, so Mozaic can't tell what's new in it`,
  "not-a-checkout": (box) => `${box}'s workspace isn't a Git checkout, so Mozaic can't tell what changed in it`
};
async function broughtBack(args) {
  const id = `${Date.now().toString(36)}-${process.pid}`;
  const prepared = parsePrepared(await inBox(args, prepareScript, [args.box, id]));
  if (!prepared)
    throw new Error(`${args.box} answered in a way Mozaic can't read`);
  if (prepared.state === "nothing")
    return { ok: true, kind: "nothing", where: "", said: nothingSaid.nothing(args.box) };
  if (prepared.state !== "ready")
    return { ok: false, said: nothingSaid[prepared.state](args.box) };
  if (prepared.kind === "bundle" && !args.folder)
    throw new Error(`Mozaic doesn't know which folder on this Mac ${args.box} was made from`);
  mkdirSync2(args.out, { recursive: true, mode: 448 });
  cleanParts(args.out, args.box);
  const room = roomFor(prepared.size, args.most, freeBytes(args.out));
  if (room)
    return { ok: false, said: room, bytes: prepared.size };
  const staging = join2(args.out, `.part-${args.box}-${id}`);
  mkdirSync2(staging, { mode: 448 });
  try {
    const part = join2(staging, prepared.kind);
    await copied(args, id, prepared.size, prepared.sum, part);
    if (prepared.kind === "patch") {
      const where = placedPatch(part, args.out, args.box, new Date);
      return { ok: true, kind: "patch", where, said: `${args.box}'s work is in ${where}`, bytes: prepared.size };
    }
    const branch = await fetched(args.folder ?? "", part, args.box);
    return {
      ok: true,
      kind: "branch",
      where: branch,
      said: `${args.box}'s work is on ${branch} in ${args.folder}`,
      bytes: prepared.size
    };
  } finally {
    rmSync2(staging, { recursive: true, force: true });
    await inBox(args, cleanScript, [id]).catch(() => "");
  }
}
async function bringBack(argv) {
  const args = parseBringBack(argv);
  if (!args) {
    process.stderr.write(`usage: carrier bring-back --box <box> --side local|cloud [--folder <dir>] --out <dir> --result <file> [--ds9 <cmd>]
`);
    return 64;
  }
  let result;
  try {
    result = await broughtBack(args);
  } catch (error) {
    result = { ok: false, said: error instanceof Error ? error.message : String(error) };
  }
  if (args.turns !== null)
    result.turns = args.turns;
  writeResult(args.result, result);
  process.stdout.write(`${JSON.stringify(result)}
`);
  return result.ok ? 0 : 1;
}

// packages/ds9-carrier/src/cards.ts
var CARD_PREFIX = "ds9-";
var SAID_NO = "The person at the Mac said no.";
var NO_ANSWER = "The person at the Mac didn't answer, so Mozaic didn't run it.";
var TOO_LONG = "That is too long to show the person at the Mac in full, so Mozaic won't ask them to run it.";
var OPEN_LINE = "Its network is open, so what it reads can leave this Mac.";
var SHOWN = 2000;
var ACT_SHOWN = 64 * 1024;
var MAX_ITEMS = 50;
var DEPTH = 4;
var TARGET = 40;
var DESCRIPTION = 120;
var PHRASES = {
  terminal_command_output: { says: "read the output of a command", where: true },
  terminal_commands: { says: "read the commands you ran", where: true },
  terminal_cwd: { says: "read which folder is open", where: true },
  terminal_busy: { says: "see whether a command is running", where: true },
  terminal_ports: { says: "read which ports are open", where: true },
  terminal_run: { says: "run a command", where: true },
  terminal_stop_process: { says: "stop a process", where: true },
  agent_last_turns: { says: "read your conversation with Claude", where: true },
  agent_prompts: { says: "read the prompts you sent Claude", where: true },
  agent_current_session: { says: "read which Claude session runs", where: true },
  agent_prompt: { says: "send Claude a prompt", where: true },
  ask_and_run_ask: { says: "ask Claude something", where: true },
  ask_and_run_run: { says: "run a command", where: true },
  workspace_list_panels: { says: "read the names of your panels", where: false },
  workspace_workspaces: { says: "read the names of your workspaces", where: false },
  mozaic_settings: { says: "read your settings", where: false },
  mozaic_commands: { says: "read the commands ⌘P offers", where: false },
  mozaic_run_command: { says: "run one of ⌘P's commands", where: false }
};
var fields = (value) => typeof value === "object" && value !== null && !Array.isArray(value) ? value : null;
var isCardId = (id) => typeof id === "string" && id.startsWith(CARD_PREFIX);
function namesCard(m) {
  const params = fields(m.params);
  return isCardId(m.id) || isCardId(fields(params?.update)?.toolCallId) || isCardId(fields(params?.toolCall)?.toolCallId);
}
function plain(text, most) {
  const flat = text.replace(/[\p{Cc}\p{Cf}\u2028\u2029]+/gu, " ").replace(/\s+/g, " ").trim();
  return flat.length > most ? `${flat.slice(0, most)}…` : flat;
}
var sideName = (side) => side === "cloud" ? " (cloud)" : side === "local" ? " (laptop)" : "";
function sentence(place, asking) {
  const who = `${place.box}${sideName(place.side)}`;
  const where = asking.target === null ? " in this terminal" : ` in your terminal “${plain(asking.target, TARGET)}”`;
  const phrase = PHRASES[asking.name];
  if (phrase)
    return `${who} wants to ${phrase.says}${phrase.where || asking.target !== null ? where : ""}`;
  const what = plain(asking.description.split(`
`)[0] ?? "", DESCRIPTION);
  const described = what ? ` (“${what}”)` : "";
  return `${who} wants to use Mozaic's ${plain(asking.name, 80)}${described}${asking.target === null ? "" : where}`;
}
function shown(value, depth = 0) {
  if (typeof value === "string")
    return value.length <= SHOWN ? value : `${value.slice(0, SHOWN)}… (cut: ${value.length} characters in all)`;
  if (value === null || typeof value !== "object")
    return value;
  if (depth >= DEPTH)
    return "… (cut)";
  if (Array.isArray(value)) {
    const items = value.slice(0, MAX_ITEMS).map((item) => shown(item, depth + 1));
    if (value.length > MAX_ITEMS)
      items.push(`… (cut: ${value.length} items in all)`);
    return items;
  }
  const entries = Object.entries(value);
  const out = Object.fromEntries(entries.slice(0, MAX_ITEMS).map(([key, item]) => [key, shown(item, depth + 1)]));
  if (entries.length > MAX_ITEMS)
    out["…"] = `cut: ${entries.length} fields in all`;
  return out;
}
function argumentsFor(asking) {
  if (!asking.act)
    return shown(asking.args);
  return (JSON.stringify(asking.args) ?? "").length <= ACT_SHOWN ? asking.args : null;
}
var options = (remember) => [
  { optionId: "allow-once", name: "Allow once", kind: "allow_once" },
  ...remember ? [{ optionId: "allow-session", name: "Allow for this session", kind: "allow_always" }] : [],
  { optionId: "reject", name: "Reject", kind: "reject_once" }
];
function card(id, sessionId, place, asking) {
  const given = argumentsFor(asking);
  if (given === null)
    return null;
  const lines = [sentence(place, asking)];
  if (place.network !== "restricted")
    lines.push(OPEN_LINE);
  const toolCall = {
    toolCallId: id,
    title: lines.join(`
`),
    kind: asking.act ? "execute" : "read",
    status: "pending",
    rawInput: { description: lines.join(" "), tool: asking.name, arguments: given }
  };
  const update = { sessionId, update: { sessionUpdate: "tool_call", ...toolCall } };
  return {
    update: JSON.stringify({ jsonrpc: "2.0", method: "session/update", params: update }),
    request: JSON.stringify({
      jsonrpc: "2.0",
      id,
      method: "session/request_permission",
      params: { sessionId, toolCall, options: options(asking.remember) }
    })
  };
}
var settled = (id, sessionId, allowed) => JSON.stringify({
  jsonrpc: "2.0",
  method: "session/update",
  params: {
    sessionId,
    update: { sessionUpdate: "tool_call_update", toolCallId: id, status: allowed ? "completed" : "failed" }
  }
});
function chosen(reply, remember) {
  const outcome = fields(fields(reply.result)?.outcome);
  if (outcome?.outcome !== "selected")
    return "unanswered";
  if (outcome.optionId === "allow-once")
    return "once";
  if (outcome.optionId === "allow-session" && remember)
    return "session";
  return "no";
}
var DECIDED = {
  once: "allowed {} once",
  session: "allowed {} for this session",
  no: "said no to {}",
  unanswered: "didn't answer about {}"
};
var decided = (answer, name) => `the person ${DECIDED[answer].replace("{}", name)}`;

// packages/ds9-carrier/src/frames.ts
var VERSION = 2;
var MAX_LINE = 8 * 1024 * 1024;
var shapes = {
  acp: { line: "string" },
  ping: { t: "number" },
  pong: { t: "number", got: "number" },
  ack: { seq: "number" },
  gap: { first: "number" },
  stop: {},
  stopped: {},
  exit: { code: "code" },
  "mcp-open": { id: "string", server: "string" },
  mcp: { id: "string", line: "string" },
  "mcp-close": { id: "string" }
};
var carrierHello = { key: "string", gen: "string", from: "number" };
var mcpHello = { key: "string", server: "string" };
var holderHello = { holder: "string", gen: "string", got: "number", first: "number" };
var fits = (value, kind) => {
  if (kind === "string")
    return typeof value === "string";
  if (kind === "number")
    return typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
  return value === null || typeof value === "number";
};
var hasAll = (frame, fields) => Object.entries(fields).every(([name, kind]) => fits(frame[name], kind));
var numbered = (frame) => ["n", "seq"].every((name) => frame[name] === undefined || fits(frame[name], "number"));
var shapeOf = (frame) => {
  if (frame.ch !== "hello")
    return typeof frame.ch === "string" ? shapes[frame.ch] : undefined;
  if (frame.role === "carrier")
    return carrierHello;
  if (frame.role === "mcp")
    return mcpHello;
  return frame.role === undefined ? holderHello : undefined;
};
function parsed(line, note = () => {}) {
  if (line.length > MAX_LINE) {
    note(`refused a line of ${line.length} bytes, over the 8 MB limit`);
    return null;
  }
  let value;
  try {
    value = JSON.parse(line);
  } catch {
    note(`dropped a line of ${line.length} bytes that isn't JSON`);
    return null;
  }
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    note(`dropped a line of ${line.length} bytes that isn't a frame`);
    return null;
  }
  const frame = value;
  if (frame.v !== VERSION) {
    note(`dropped a frame of version ${String(frame.v)}`);
    return null;
  }
  const shape = shapeOf(frame);
  if (!shape) {
    note(`dropped a frame on an unknown channel ${JSON.stringify(String(frame.ch)).slice(0, 40)}`);
    return null;
  }
  if (!hasAll(frame, shape) || !numbered(frame)) {
    note(`dropped a ${String(frame.ch)} frame missing a field`);
    return null;
  }
  return frame;
}
var encoded = (frame) => JSON.stringify({ v: VERSION, ...frame });

// packages/ds9-carrier/src/install.ts
import { readFileSync as readFileSync3 } from "node:fs";
import { join as join3 } from "node:path";
import { parseArgs as parseArgs2 } from "node:util";

// packages/ds9-carrier/src/runtime.ts
import { createHash as createHash2 } from "node:crypto";
var NODE_VERSION = "24.23.0";
var NODE_SHA256 = {
  arm64: "2887a787e600588c0bac69748f8544b5627aff1e6957634225e6f59940297d7b",
  x64: "2fc22187ff0f84142061112bb34fa8e1f5161172f0735b8aa98ba45917fa2369"
};
var ADAPTER_PACKAGE = "@agentclientprotocol/claude-agent-acp";
var ADAPTER_VERSION = "0.115.0";
var ADAPTER_COMMAND = "claude-agent-acp";
var NODE_HOST = "nodejs.org";
var REGISTRY_HOST = "registry.npmjs.org";
var LOCK_BREAK_SECONDS = 600;
var INSTALL_LIMIT = 11 * 60000;
var FAILURES = ["reach-nodejs.org", "reach-registry.npmjs.org", "digest", "unpack", "npm", "timeout"];
var NAME = /^[0-9a-f]{16}-(arm64|x64)$/;
var isFailure = (value) => FAILURES.includes(value);
var nodeUrl = (arch) => `https://${NODE_HOST}/dist/v${NODE_VERSION}/node-v${NODE_VERSION}-linux-${arch}.tar.xz`;
function pinsHash(files) {
  return createHash2("sha256").update([
    NODE_VERSION,
    NODE_SHA256.arm64,
    NODE_SHA256.x64,
    ADAPTER_PACKAGE,
    ADAPTER_VERSION,
    files.packageJson,
    files.lockfile
  ].join("\x00")).digest("hex").slice(0, 16);
}
var runtimeDir = (home, name) => `${home}/.mozaic/ds9/runtime/${name}`;
var installerIn = (home, name) => `${home}/.mozaic/ds9/install/${name}.sh`;
var sandboxRuntime = (name) => runtimeDir(SANDBOX_HOME, name);
var sandboxInstaller = (name) => installerIn(SANDBOX_HOME, name);
var adapterArgv = (dir, rest) => [
  `${dir}/node/bin/node`,
  `${dir}/node_modules/${ADAPTER_PACKAGE}/dist/index.js`,
  ...rest
];
var preparingLine = (box) => `Installing Node and Claude's adapter in ${box}`;
var reaching = (box, host) => `${box} can't reach ${host} to install Claude's adapter. Allow it with ds9 net allow, then Retry.`;
function failureLine(box, code) {
  switch (code) {
    case "reach-nodejs.org":
      return reaching(box, NODE_HOST);
    case "reach-registry.npmjs.org":
      return reaching(box, REGISTRY_HOST);
    case "digest":
      return `The Node download for ${box} didn't match its checksum, so nothing was installed. Retry.`;
    case "unpack":
      return `Node couldn't be unpacked in ${box}, so Claude's adapter wasn't installed. Retry.`;
    case "npm":
      return `npm couldn't install Claude's adapter in ${box}. Retry.`;
    case "timeout":
      return `Installing Claude's adapter in ${box} took too long and was stopped. Retry.`;
  }
}
var stoppedLine = (box) => `Installing Claude's adapter in ${box} stopped before it finished. Retry.`;
var slowLine = (box) => `Installing Claude's adapter in ${box} is taking too long. Retry to keep waiting.`;
var unsupportedLine = (box) => `${box} isn't an arm64 or x64 Linux sandbox, so Claude's adapter can't be installed there.`;
function parseProbe(stdout) {
  const last = stdout.split(`
`).map((line) => line.trim()).filter(Boolean).pop();
  if (!last)
    return null;
  const [word, first = "", second = ""] = last.split(" ");
  if (word === "installing" && !first)
    return { state: "installing" };
  if (word === "stopped" && !first)
    return { state: "stopped" };
  if (word === "unsupported" && !first)
    return { state: "unsupported" };
  if (word === "start" && NAME.test(first) && !second)
    return { state: "start", name: first };
  if (word === "failed" && isFailure(first) && !second)
    return { state: "failed", code: first };
  if (word === "ready" && NAME.test(first) && /^[0-9]{1,4}$/.test(second))
    return { state: "ready", name: first, older: Number(second) };
  return null;
}
var quoted = (value) => {
  if (/['\n\\]/.test(value))
    throw new Error("a runtime source can't hold a quote or a newline");
  return `'${value}'`;
};
function header(hash) {
  return [
    'base="$HOME/.mozaic/ds9"',
    'case "$(uname -m)" in',
    "  aarch64|arm64) arch=arm64 ;;",
    "  x86_64|amd64) arch=x64 ;;",
    "  *) echo unsupported; exit 0 ;;",
    "esac",
    `name="${hash}-$arch"`,
    'runtime="$base/runtime"',
    'lock="$base/install.lock"',
    "fresh() {",
    '  at=$(cat "$lock/at" 2>/dev/null)',
    `  case "$at" in '') return 0 ;; *[!0-9]*) return 1 ;; esac`,
    `  [ $(($(date +%s) - at)) -le ${LOCK_BREAK_SECONDS} ]`,
    "}"
  ].join(`
`);
}
var readyCheck = [
  'if [ -f "$runtime/$name/ok" ]; then',
  "  older=0",
  '  for d in "$runtime"/*; do',
  '    if [ -f "$d/ok" ] && [ "$d" != "$runtime/$name" ]; then older=$((older + 1)); fi',
  "  done",
  '  echo "ready $name $older"',
  "  exit 0",
  "fi"
].join(`
`);
function pollScript(hash) {
  return [
    header(hash),
    readyCheck,
    'if [ -f "$runtime/$name.failed" ]; then',
    '  echo "failed $(head -n 1 "$runtime/$name.failed")"',
    "  exit 0",
    "fi",
    'if [ -d "$lock" ] && fresh; then echo installing; else echo stopped; fi',
    ""
  ].join(`
`);
}
function table(source) {
  if (source.nodeUrl && source.nodeSha256) {
    const both = `url=${quoted(source.nodeUrl)}; sum=${quoted(source.nodeSha256)}`;
    return ['case "$arch" in', `  arm64) ${both} ;;`, `  x64) ${both} ;;`, "esac"].join(`
`);
  }
  const each = (arch) => `url=${quoted(nodeUrl(arch))}; sum=${quoted(NODE_SHA256[arch])}`;
  return ['case "$arch" in', `  arm64) ${each("arm64")} ;;`, `  x64) ${each("x64")} ;;`, "esac"].join(`
`);
}
function written(file, text, marker) {
  const body = text.endsWith(`
`) ? text : `${text}
`;
  return `cat > "$tmp/${file}" <<'${marker}'
${body}${marker}`;
}
function installerScript(hash, files, source = {}) {
  const registry = quoted(source.registry ?? `https://${REGISTRY_HOST}/`);
  return [
    header(hash),
    'mkdir -p "$runtime" || exit 1',
    'if [ -f "$runtime/$name/ok" ]; then exit 0; fi',
    'if ! mkdir "$lock" 2>/dev/null; then',
    '  if [ -d "$lock" ] && fresh; then exit 0; fi',
    '  rm -rf "$lock"',
    '  mkdir "$lock" 2>/dev/null || exit 0',
    "fi",
    'date +%s > "$lock/at"',
    'tmp="$runtime/$name.tmp"',
    `trap 'rm -rf "$lock" "$tmp"' EXIT`,
    "trap 'exit 1' HUP INT TERM",
    "fail() {",
    `  printf '%s\\n' "$1" > "$runtime/$name.failed.part" && mv "$runtime/$name.failed.part" "$runtime/$name.failed"`,
    "  exit 1",
    "}",
    'rm -rf "$tmp" "$runtime/$name.failed" "$runtime/$name.failed.part"',
    'if [ -f "$runtime/$name/ok" ]; then exit 0; fi',
    'mkdir "$tmp" "$tmp/node" "$tmp/cache" || fail unpack',
    table(source),
    "get() {",
    '  date +%s > "$lock/at"',
    "  if command -v curl >/dev/null 2>&1; then",
    '    curl -fsSL --max-time 240 -o "$2" "$1" >/dev/null 2>&1',
    "  else",
    '    wget -q -T 240 -O "$2" "$1" >/dev/null 2>&1',
    "  fi",
    "}",
    'get "$url" "$tmp/node.tar.xz" || fail reach-nodejs.org',
    "if command -v sha256sum >/dev/null 2>&1; then",
    `  printf '%s  %s\\n' "$sum" "$tmp/node.tar.xz" | sha256sum -c - >/dev/null 2>&1 || fail digest`,
    "else",
    `  printf '%s  %s\\n' "$sum" "$tmp/node.tar.xz" | shasum -a 256 -c - >/dev/null 2>&1 || fail digest`,
    "fi",
    'tar -xJf "$tmp/node.tar.xz" -C "$tmp/node" --strip-components=1 >/dev/null 2>&1 || fail unpack',
    'rm -f "$tmp/node.tar.xz"',
    written("package.json", files.packageJson, `MOZAIC_DS9_${hash}_PACKAGE_EOF`),
    written("package-lock.json", files.lockfile, `MOZAIC_DS9_${hash}_LOCK_EOF`),
    'cd "$tmp" || fail unpack',
    'PATH="$tmp/node/bin:$PATH"',
    'npm_config_cache="$tmp/cache"',
    "export PATH npm_config_cache",
    "limit=",
    "if command -v timeout >/dev/null 2>&1; then limit='timeout 480'; fi",
    'date +%s > "$lock/at"',
    "$limit npm ci --ignore-scripts --no-audit --no-fund >/dev/null 2>&1",
    "code=$?",
    'if [ "$code" -ne 0 ]; then',
    '  if [ "$code" -eq 124 ]; then fail timeout; fi',
    `  get ${registry} "$tmp/ping" || fail reach-registry.npmjs.org`,
    "  fail npm",
    "fi",
    'rm -rf "$tmp/cache" "$tmp/ping"',
    `[ -f "$tmp/node_modules/${ADAPTER_PACKAGE}/dist/index.js" ] || fail npm`,
    'rm -rf "$runtime/$name"',
    'mv "$tmp" "$runtime/$name" || fail unpack',
    'touch "$runtime/$name/ok"',
    ""
  ].join(`
`);
}
function prepareScript2(hash, files, source = {}) {
  const marker = `MOZAIC_DS9_${hash}_INSTALL_EOF`;
  const installer = installerScript(hash, files, source);
  return [
    header(hash),
    readyCheck,
    'if [ -d "$lock" ] && fresh; then echo installing; exit 0; fi',
    'rm -f "$runtime/$name.failed"',
    'mkdir -p "$base/install" || exit 1',
    `cat > "$base/install/$name.sh.part" <<'${marker}'`,
    installer.endsWith(`
`) ? installer.slice(0, -1) : installer,
    marker,
    'mv "$base/install/$name.sh.part" "$base/install/$name.sh" || exit 1',
    'echo "start $name"',
    ""
  ].join(`
`);
}

// packages/ds9-carrier/src/install.ts
var LAST_POLL = 5000;
var STOPPED_GRACE = 20000;
var sleep = (ms) => new Promise((done) => setTimeout(done, ms));
async function probe(install, script) {
  const { box, side, sbx } = install;
  const ran = await run(sbx, [...cloudFlag(side), "exec", "-i", box, "sh", "-s"], script);
  if (ran.code !== 0)
    return `couldn't check Claude's adapter in ${box} (exit ${ran.code})`;
  return parseProbe(ran.stdout) ?? `couldn't tell if Claude's adapter is in ${box}`;
}
async function launch(install, name) {
  const { box, side, ds9 } = install;
  const args = ["exec", box, sideFlag(side), "--detach", "--json", "--", "sh", sandboxInstaller(name)];
  const started = await run(ds9, args);
  return started.code === 0 ? null : `couldn't start the install of Claude's adapter in ${box} (exit ${started.code})`;
}
async function ensureRuntime(install) {
  const { box } = install;
  const began = Date.now();
  let wait = install.poll;
  try {
    let found = await probe(install, prepareScript2(install.hash, install.files, install.source));
    for (;; ) {
      if (install.ending())
        return { retry: "ending" };
      if (typeof found === "string")
        return { retry: found };
      switch (found.state) {
        case "ready": {
          const dir = sandboxRuntime(found.name);
          if (found.older > 0)
            install.log(`${found.older} older runtime folder(s) remain in ${SANDBOX_HOME}/.mozaic/ds9/runtime of ${box}`);
          return { dir };
        }
        case "failed":
          install.log(`installing Claude's adapter in ${box} failed: ${found.code}`);
          return { blocked: failureLine(box, found.code) };
        case "unsupported":
          return { blocked: unsupportedLine(box) };
        case "start": {
          install.say(preparingLine(box));
          install.log(`installing Node and Claude's adapter in ${box}`);
          const why = await launch(install, found.name);
          if (why)
            return { retry: why };
          break;
        }
        case "installing":
          install.say(preparingLine(box));
          break;
        case "stopped":
          if (Date.now() - began > STOPPED_GRACE)
            return { blocked: stoppedLine(box) };
          break;
      }
      if (Date.now() - began > INSTALL_LIMIT)
        return { blocked: slowLine(box) };
      await sleep(wait);
      wait = Math.min(Math.max(wait * 1.5, install.poll), Math.max(LAST_POLL, install.poll));
      found = await probe(install, pollScript(install.hash));
    }
  } finally {
    install.say(null);
  }
}
var say = (value) => {
  process.stdout.write(`${JSON.stringify(value)}
`);
};
async function installOnce(args, here) {
  const { values } = parseArgs2({
    args,
    options: {
      box: { type: "string" },
      side: { type: "string" },
      sbx: { type: "string", default: "sbx" },
      ds9: { type: "string", default: "ds9" }
    }
  });
  const side = values.side;
  if (!values.box || !isSide(side)) {
    process.stderr.write(`usage: carrier runtime --box <box> --side <local|cloud> --sbx <cmd> --ds9 <cmd>
`);
    return 64;
  }
  const files = {
    packageJson: readFileSync3(join3(here, "runtime", "package.json"), "utf8"),
    lockfile: readFileSync3(join3(here, "runtime", "package-lock.json"), "utf8")
  };
  const installed = await ensureRuntime({
    box: values.box,
    side,
    sbx: values.sbx ?? "sbx",
    ds9: values.ds9 ?? "ds9",
    hash: pinsHash(files),
    files,
    source: {},
    poll: 1000,
    ending: () => false,
    say: () => {},
    log: (text) => process.stderr.write(`${text}
`)
  });
  if ("dir" in installed) {
    say({ runtime: installed.dir });
    return 0;
  }
  say({ error: "retry" in installed ? installed.retry : installed.blocked });
  return 1;
}

// packages/ds9-carrier/src/job.ts
import { spawn as spawn3 } from "node:child_process";
import { chmodSync, mkdirSync as mkdirSync3, renameSync as renameSync3, writeFileSync as writeFileSync3 } from "node:fs";
import { dirname } from "node:path";
var STDOUT_CAP = 1024 * 1024;
var STDERR_TAIL = 4096;
var DEFAULT_WITHIN = 60 * 60;
var KILL_GRACE = 1e4;
var DRAIN = 2000;
var USAGE = `usage: carrier job <file> [--within <seconds>] -- <argv>
`;
var KEEP = "job-keep";
function parseJob(args) {
  const split = args.indexOf("--");
  if (split < 1)
    return null;
  const own = args.slice(0, split);
  const argv = args.slice(split + 1);
  const [file, ...flags] = own;
  let within = DEFAULT_WITHIN;
  if (flags.length === 2 && flags[0] === "--within")
    within = Number(flags[1]);
  else if (flags.length !== 0)
    return null;
  if (!file?.startsWith("/") || argv.length === 0 || !(within > 0))
    return null;
  return { file, within, argv };
}
function writeJob(file, job) {
  const dir = dirname(file);
  mkdirSync3(dir, { recursive: true, mode: 448 });
  chmodSync(dir, 448);
  const part = `${file}.part-${process.pid}`;
  writeFileSync3(part, JSON.stringify(job), { mode: 384 });
  renameSync3(part, file);
}
function launch2(script, parsed) {
  writeJob(parsed.file, { state: "running", until: Date.now() + parsed.within * 1000 });
  const keeper = spawn3(process.execPath, [script, KEEP, parsed.file, "--within", String(parsed.within), "--", ...parsed.argv], { detached: true, stdio: "ignore" });
  keeper.unref();
  return keeper.pid ? 0 : 1;
}
function keep(parsed) {
  return new Promise((done) => {
    const [command, ...args] = parsed.argv;
    const child = spawn3(command ?? "", args, { detached: true, stdio: ["ignore", "pipe", "pipe"] });
    let stdout = "";
    let truncated = false;
    let stderr = "";
    let state = "ended";
    child.stdout.on("data", (chunk) => {
      const text = chunk.toString("utf8");
      if (stdout.length + text.length <= STDOUT_CAP)
        stdout += text;
      else {
        stdout += text.slice(0, Math.max(0, STDOUT_CAP - stdout.length));
        truncated = true;
      }
    });
    child.stderr.on("data", (chunk) => {
      stderr = (stderr + chunk.toString("utf8")).slice(-STDERR_TAIL);
    });
    const signal = (name) => {
      if (!child.pid)
        return;
      try {
        process.kill(-child.pid, name);
      } catch {}
    };
    let hard;
    const limit = setTimeout(() => {
      state = "timed-out";
      signal("SIGTERM");
      hard = setTimeout(() => signal("SIGKILL"), KILL_GRACE);
    }, parsed.within * 1000);
    let finished = false;
    const end = (exitCode, extra = "") => {
      if (finished)
        return;
      finished = true;
      clearTimeout(limit);
      clearTimeout(hard);
      const failed = state === "ended" && extra !== "";
      writeJob(parsed.file, {
        state: failed ? "failed" : state,
        exitCode,
        stdout,
        stderrTail: (stderr + extra).slice(-STDERR_TAIL),
        truncated
      });
      done(0);
    };
    child.on("error", (error) => end(null, error.message));
    child.on("exit", (code) => setTimeout(() => end(code), DRAIN));
    child.on("close", (code) => end(code));
  });
}
async function job(mode, args, script) {
  const parsed = parseJob(args);
  if (!parsed) {
    process.stderr.write(USAGE);
    return 64;
  }
  return mode === KEEP ? keep(parsed) : launch2(script, parsed);
}
var isJobMode = (mode) => mode === "job" || mode === KEEP;

// packages/ds9-carrier/src/lines.ts
function eachLine(stream, max, on) {
  let pending = [];
  let length = 0;
  let skipped = 0;
  const emit = (tail) => {
    if (skipped > 0 || length + tail.length > max) {
      on.oversize?.(skipped + length + tail.length);
      skipped = 0;
      pending = [];
      length = 0;
      return;
    }
    const whole = pending.length === 0 ? tail : Buffer.concat([...pending, tail]);
    pending = [];
    length = 0;
    on.line(whole.toString("utf8"));
  };
  const keep = (part) => {
    if (skipped > 0) {
      skipped += part.length;
      return;
    }
    if (length + part.length > max) {
      skipped = length + part.length;
      pending = [];
      length = 0;
      return;
    }
    pending.push(part);
    length += part.length;
  };
  stream.on("data", (chunk) => {
    let data = typeof chunk === "string" ? Buffer.from(chunk) : chunk;
    let at = data.indexOf(10);
    while (at !== -1) {
      emit(data.subarray(0, at));
      data = data.subarray(at + 1);
      at = data.indexOf(10);
    }
    if (data.length > 0)
      keep(data);
  });
  stream.on("end", () => {
    if (length > 0 || skipped > 0)
      emit(Buffer.alloc(0));
    on.end?.();
  });
}

// packages/ds9-carrier/src/liveness.ts
var SILENT_AFTER = 30000;
var LATE_BY = 20000;
var TICK = 1000;

class Liveness {
  #options;
  #silentAfter;
  #pingEvery;
  #lateBy;
  #every;
  #heard = 0;
  #last = 0;
  #pinged = 0;
  #timer;
  constructor(options) {
    this.#options = options;
    this.#silentAfter = options.silentAfter ?? SILENT_AFTER;
    this.#pingEvery = options.pingEvery ?? (options.silentAfter ?? SILENT_AFTER) / 3;
    this.#lateBy = options.lateBy ?? LATE_BY;
    this.#every = options.every ?? TICK;
  }
  start() {
    this.stop();
    const now = Date.now();
    this.#heard = now;
    this.#last = now;
    this.#pinged = now;
    this.#timer = setInterval(() => this.#check(), this.#every);
  }
  heard() {
    this.#heard = Date.now();
  }
  stop() {
    if (this.#timer !== undefined)
      clearInterval(this.#timer);
    this.#timer = undefined;
  }
  #check() {
    const now = Date.now();
    const late = now - this.#last - this.#every;
    this.#last = now;
    const why = late > this.#lateBy ? `a timer fired ${seconds(late)} s late` : now - this.#heard >= this.#silentAfter ? `nothing heard for ${seconds(now - this.#heard)} s` : null;
    if (why) {
      this.#replace(why);
      return;
    }
    if (this.#options.ping && now - this.#pinged >= this.#pingEvery) {
      this.#pinged = now;
      this.#options.ping();
    }
    this.#options.tick?.();
  }
  #replace(why) {
    this.stop();
    this.#options.replace(why);
  }
}
var seconds = (ms) => Math.round(ms / 100) / 10;

// packages/ds9-carrier/src/log.ts
import { appendFileSync, mkdirSync as mkdirSync4, renameSync as renameSync4, statSync } from "node:fs";
import { dirname as dirname2 } from "node:path";
var LOG_CAP = 1024 * 1024;

class Log {
  path;
  cap;
  #size;
  constructor(path, cap = LOG_CAP) {
    this.path = path;
    this.cap = cap;
    this.#size = sizeOf(path);
    try {
      mkdirSync4(dirname2(path), { recursive: true });
    } catch {}
  }
  write(text) {
    const line = `${new Date().toISOString()} ${text}
`;
    const bytes = Buffer.byteLength(line);
    try {
      if (this.#size > 0 && this.#size + bytes > this.cap) {
        renameSync4(this.path, `${this.path}.1`);
        this.#size = 0;
      }
      appendFileSync(this.path, line);
      this.#size += bytes;
    } catch {}
  }
}
var sizeOf = (path) => {
  try {
    return statSync(path).size;
  } catch {
    return 0;
  }
};

// packages/ds9-carrier/src/mcp.ts
import { spawn as spawn4 } from "node:child_process";

// packages/ds9-carrier/src/policy.ts
var FREE_READS = "catalog_installed,catalog_about";
var READS_SERVER = "mozaic";
var ACTS_SERVER = "mozaic-act";
var NEVER_FREE = /^(memory|todo|agenda)_/;
var NEVER = new Set(["mozaic_change_setting", "mozaic_apply_preset"]);
var PASSED = new Set(["initialize", "ping", "tools/list"]);
var NOTICES = new Set(["notifications/initialized", "notifications/cancelled"]);
var STREAM_ARGS = ["terminal", "strm", "stream", "panel", "panels", "beside"];
var MAX_KNOWN = 512;
var DESCRIBED = 2000;
var SANDBOX_INSTRUCTIONS = "You are running in a sandbox, away from the person's Mac. Mozaic, the terminal app they use there, lends you a few of its tools over the sandbox's link. When they ask what Mozaic or one of its extensions does, look it up with these tools rather than answering from memory: a name like git or terminal may mean Mozaic's extension rather than the program. The files you change and the commands you run are in the sandbox, not on the Mac.";
var fields2 = (value) => typeof value === "object" && value !== null && !Array.isArray(value) ? value : null;
var offered = (acts) => new Set(acts ? [READS_SERVER, ACTS_SERVER] : [READS_SERVER]);
function freeReads(list = FREE_READS) {
  const names = list.split(",").map((name) => name.trim()).filter((name) => name && !NEVER_FREE.test(name) && !NEVER.has(name));
  return new Set(names);
}
var refusal = (name) => `Mozaic doesn't offer ${name.slice(0, 80)} to a sandbox.`;
function classOf(name, tool, rules) {
  if (NEVER.has(name))
    return "refused";
  if (rules.free.has(name) && tool?.reads !== false)
    return "free";
  if (!tool)
    return "refused";
  if (tool.reads)
    return "ask";
  return rules.acts ? "act" : "refused";
}
function elsewhere(args, own) {
  for (const key of STREAM_ARGS) {
    const value = args[key];
    if (value === undefined || value === null)
      continue;
    const other = (Array.isArray(value) ? value : [value]).find((named) => named !== own);
    if (other === undefined)
      continue;
    return typeof other === "string" ? other : JSON.stringify(other) ?? "?";
  }
  return null;
}
function called(name, args, rules, known, allowed) {
  const sort = classOf(name, known.get(name), rules);
  if (sort === "refused")
    return { kind: "answer", error: refusal(name) };
  const target = elsewhere(args, rules.own);
  if (target === null && (sort === "free" || sort === "ask" && allowed.has(name)))
    return { kind: "call", name };
  return { kind: "ask", name, act: sort === "act", remember: sort === "ask" && target === null, target, args };
}
function judged(m, rules, known = new Map, allowed = new Set) {
  const method = typeof m.method === "string" ? m.method : null;
  const isCall = method !== null && m.id !== undefined && m.id !== null;
  if (!method)
    return { kind: "drop" };
  if (!isCall)
    return NOTICES.has(method) ? { kind: "pass" } : { kind: "drop" };
  if (PASSED.has(method))
    return { kind: "pass" };
  if (method === "tools/call") {
    const params = fields2(m.params);
    const name = params?.name;
    if (typeof name !== "string")
      return { kind: "answer", error: "Which tool?" };
    return called(name, fields2(params?.arguments) ?? {}, rules, known, allowed);
  }
  if (method === "resources/list")
    return { kind: "answer", result: { resources: [] } };
  if (method === "resources/templates/list")
    return { kind: "answer", result: { resourceTemplates: [] } };
  if (method === "resources/read")
    return { kind: "answer", error: "Mozaic's records don't reach a sandbox." };
  return { kind: "answer", error: `Mozaic doesn't offer ${method.slice(0, 80)} to a sandbox.` };
}
var infoOf = (tool) => ({
  description: typeof tool.description === "string" ? tool.description.slice(0, DESCRIBED) : "",
  reads: fields2(tool.annotations)?.readOnlyHint === true
});
function toolsIn(result) {
  const tools = fields2(result)?.tools;
  const named = [];
  for (const tool of Array.isArray(tools) ? tools : []) {
    const found = fields2(tool);
    if (found && typeof found.name === "string")
      named.push([found.name, infoOf(found)]);
  }
  return named.slice(0, MAX_KNOWN);
}
function initializedFor(result) {
  const capabilities = fields2(result.capabilities);
  const shaped = {
    protocolVersion: result.protocolVersion,
    capabilities: capabilities?.tools === undefined ? {} : { tools: capabilities.tools },
    instructions: SANDBOX_INSTRUCTIONS
  };
  if (result.serverInfo !== undefined)
    shaped.serverInfo = result.serverInfo;
  return shaped;
}
function listedFor(result, rules) {
  const tools = Array.isArray(result.tools) ? result.tools : [];
  const offers = (tool) => {
    const found = fields2(tool);
    if (!found || typeof found.name !== "string")
      return false;
    return classOf(found.name, infoOf(found), rules) !== "refused";
  };
  const shaped = { tools: tools.filter(offers).slice(0, MAX_KNOWN) };
  if (typeof result.nextCursor === "string")
    shaped.nextCursor = result.nextCursor;
  return shaped;
}
function shaped(asked, reply, rules) {
  const result = fields2(reply.result);
  if (!result)
    return reply;
  if (asked === "initialize")
    return { ...reply, result: initializedFor(result) };
  if (asked === "tools/list")
    return { ...reply, result: listedFor(result, rules) };
  return reply;
}

// packages/ds9-carrier/src/mcp.ts
var MCP_IDLE = 300000;
var MCP_HOLD = 60000;
var MAX_CHANNELS = 16;
var MAX_PENDING = 1024;
var MAX_QUEUED = 256;
var MAX_HELD = 64;
var MAX_CARDS = 4;
var MAX_KNOWN2 = 512;
var WRITE_CAP = 16 * 1024 * 1024;
var OWN = "mozaic-ds9-mcp-";
var fields3 = (value) => typeof value === "object" && value !== null && !Array.isArray(value) ? value : null;
var shim = (link, key, name) => ({
  name,
  command: "node",
  args: [`${link}/attach.mjs`, "mcp", key, name],
  env: []
});
function givenFrom(server) {
  if (typeof server.command !== "string")
    return null;
  const args = Array.isArray(server.args) ? server.args.filter((arg) => typeof arg === "string") : [];
  const env = {};
  for (const pair of Array.isArray(server.env) ? server.env : []) {
    const named = fields3(pair);
    if (named && typeof named.name === "string" && typeof named.value === "string")
      env[named.name] = named.value;
  }
  return { command: server.command, args, env };
}

class Reach {
  #options;
  #rules;
  #idleMs;
  #holdMs;
  #link;
  #key;
  #given = new Map;
  #shims = [];
  #channels = new Map;
  #held = [];
  #count = 0;
  #cards = new Map;
  #allowed = new Set;
  #asked = 0;
  constructor(link, key, options) {
    this.#link = link;
    this.#key = key;
    this.#options = options;
    this.#idleMs = options.idleMs ?? MCP_IDLE;
    this.#holdMs = options.holdMs ?? MCP_HOLD;
    this.#rules = { free: options.free, acts: options.acts ?? false, own: options.own ?? null };
  }
  get shims() {
    return this.#shims;
  }
  rewrite(servers) {
    this.#given = new Map;
    for (const server of Array.isArray(servers) ? servers : []) {
      const named = fields3(server);
      const name = named?.name;
      if (!named || typeof name !== "string" || !offered(this.#rules.acts).has(name))
        continue;
      const given = givenFrom(named);
      if (given)
        this.#given.set(name, given);
    }
    this.#shims = [...this.#given.keys()].map((name) => shim(this.#link, this.#key, name));
    return this.#shims;
  }
  open(id, server) {
    if (this.#channels.has(id))
      return;
    const given = this.#given.get(server);
    if (!given || this.#channels.size >= MAX_CHANNELS) {
      this.#options.log(`refused a tool channel to ${server.slice(0, 40)}`);
      this.#options.send({ ch: "mcp-close", id });
      return;
    }
    const channel = {
      id,
      server,
      given,
      child: null,
      init: null,
      pending: new Map,
      known: new Map,
      own: null,
      queue: [],
      idle: undefined
    };
    this.#channels.set(id, channel);
    this.#options.log(`a tool channel opened for ${server}`);
    this.#start(channel);
  }
  line(id, text) {
    const channel = this.#channels.get(id);
    if (!channel) {
      this.#options.send({ ch: "mcp-close", id });
      return;
    }
    const m = message(text);
    if (!m || isReply(m))
      return;
    if (this.#withdrawn(channel, m))
      return;
    this.#judge(channel, m, text);
  }
  answered(m) {
    const waiting = typeof m.id === "string" ? this.#cards.get(m.id) : undefined;
    if (!waiting) {
      this.#options.log("dropped an answer to a card that isn't waiting");
      return;
    }
    this.#cards.delete(waiting.id);
    const answer = chosen(m, waiting.remember);
    const allowed = answer === "once" || answer === "session";
    this.#options.toMozaic(settled(waiting.id, waiting.sessionId, allowed));
    this.#options.log(decided(answer, waiting.name));
    const channel = this.#channels.get(waiting.channel);
    if (!channel)
      return;
    if (!allowed) {
      this.#answer(channel, errorReply(waiting.m.id, answer === "no" ? SAID_NO : NO_ANSWER));
      return;
    }
    if (answer === "session")
      this.#allowed.add(waiting.name);
    this.#forward(channel, waiting.m, waiting.text);
  }
  get waitingCards() {
    return this.#cards.size;
  }
  #judge(channel, m, text) {
    if (isRequest(m) && this.#cardOn(channel.id, idKey(m.id))) {
      this.#answer(channel, errorReply(m.id, "A call with that id is still waiting."));
      return;
    }
    const verdict = judged(m, this.#rules, channel.known, this.#allowed);
    if (verdict.kind === "drop")
      return;
    if (verdict.kind === "answer") {
      this.#options.log(`refused the sandbox's ${summary(m, text.length)}`);
      if (verdict.error !== undefined)
        this.#answer(channel, errorReply(m.id, verdict.error));
      else
        this.#answer(channel, JSON.stringify({ jsonrpc: "2.0", id: m.id, result: verdict.result }));
      return;
    }
    const sessionId = this.#options.sessionId();
    if ((verdict.kind === "call" || verdict.kind === "ask") && sessionId === null) {
      this.#hold(channel, m, text);
      return;
    }
    if (verdict.kind === "ask" && sessionId !== null) {
      this.#ask(channel, m, text, verdict, sessionId);
      return;
    }
    if (m.method === "initialize")
      channel.init = m.params;
    this.#forward(channel, m, text);
  }
  #cardOn(channel, call) {
    for (const waiting of this.#cards.values())
      if (waiting.channel === channel && waiting.call === call)
        return waiting;
    return;
  }
  #withdrawn(channel, m) {
    if (m.method !== "notifications/cancelled" || isRequest(m))
      return false;
    const requestId = m.params?.requestId;
    const waiting = this.#cardOn(channel.id, idKey(requestId));
    if (!waiting)
      return false;
    this.#drop(waiting, "the sandbox withdrew it");
    return true;
  }
  #ask(channel, m, text, asked, sessionId) {
    const kind = asked.act ? "act" : "read";
    if (this.#cards.size >= MAX_CARDS) {
      this.#options.log(`refused ${asked.name} (${kind}): ${MAX_CARDS} cards already wait`);
      this.#answer(channel, errorReply(m.id, "Too many of the sandbox's calls are waiting for the person at the Mac."));
      return;
    }
    if (channel.pending.has(idKey(m.id))) {
      this.#answer(channel, errorReply(m.id, "A call with that id is still waiting."));
      return;
    }
    this.#asked += 1;
    const id = `ds9-ask-${this.#asked}`;
    const asking = { ...asked, description: channel.known.get(asked.name)?.description ?? "" };
    const made = card(id, sessionId, this.#options.place(), asking);
    if (!made) {
      this.#options.log(`refused ${asked.name} (${kind}), ${text.length} bytes: too long to show`);
      this.#answer(channel, errorReply(m.id, TOO_LONG));
      return;
    }
    const call = idKey(m.id);
    this.#cards.set(id, {
      id,
      channel: channel.id,
      call,
      m,
      text,
      name: asked.name,
      remember: asked.remember,
      sessionId
    });
    const where = asked.target === null ? "" : ", another terminal";
    this.#options.log(`asking the person about ${asked.name} (${kind}${where}), ${text.length} bytes`);
    this.#options.toMozaic(made.update);
    this.#options.toMozaic(made.request);
  }
  #drop(waiting, why) {
    if (!this.#cards.delete(waiting.id))
      return;
    this.#options.log(`dropped the card about ${waiting.name}: ${why}`);
    this.#options.toMozaic(settled(waiting.id, waiting.sessionId, false));
  }
  closed(id) {
    const channel = this.#channels.get(id);
    if (!channel)
      return;
    this.#channels.delete(id);
    this.#stopServer(channel, "its shim closed");
    for (const waiting of [...this.#cards.values()])
      if (waiting.channel === id)
        this.#drop(waiting, "its shim closed");
    this.#held = this.#held.filter((held) => {
      if (held.channel !== id)
        return true;
      clearTimeout(held.timer);
      return false;
    });
  }
  sessionKnown() {
    if (this.#held.length === 0)
      return;
    const held = this.#held;
    this.#held = [];
    this.#options.log(`the session started; judging ${held.length} held call(s)`);
    for (const call of held) {
      clearTimeout(call.timer);
      const channel = this.#channels.get(call.channel);
      if (channel)
        this.#judge(channel, call.m, call.text);
    }
  }
  stop() {
    for (const held of this.#held)
      clearTimeout(held.timer);
    this.#held = [];
    for (const waiting of [...this.#cards.values()])
      this.#drop(waiting, "the sandbox side is gone");
    this.#allowed.clear();
    for (const channel of this.#channels.values())
      this.#stopServer(channel, "the carrier is done with it");
    this.#channels.clear();
  }
  #hold(channel, m, text) {
    if (this.#held.length >= MAX_HELD) {
      this.#answer(channel, errorReply(m.id, "Too many of Mozaic's tools are waiting for the session to start."));
      return;
    }
    this.#options.log(`holding ${summary(m, text.length)} until the session starts`);
    const timer = setTimeout(() => {
      this.#held = this.#held.filter((held) => held.timer !== timer);
      this.#options.log(`refused ${summary(m, text.length)}: the session didn't start`);
      const seconds = Math.round(this.#holdMs / 1000);
      this.#answer(channel, errorReply(m.id, `Mozaic's tools wait for the session to start, and it didn't within ${seconds} s.`));
    }, this.#holdMs);
    this.#held.push({ channel: channel.id, m, text, timer });
  }
  #forward(channel, m, text) {
    if (isRequest(m)) {
      if (channel.pending.size >= MAX_PENDING) {
        this.#answer(channel, errorReply(m.id, "Too many calls to Mozaic's tools are waiting."));
        return;
      }
      if (channel.pending.has(idKey(m.id))) {
        this.#answer(channel, errorReply(m.id, "A call with that id is still waiting."));
        return;
      }
      channel.pending.set(idKey(m.id), { method: String(m.method) });
      if (m.method === "tools/call")
        this.#options.log(`passing ${summary(m, text.length)}`);
    }
    if (!channel.child && !isRequest(m))
      return;
    if (!channel.child)
      this.#start(channel, m.method !== "initialize");
    this.#touch(channel);
    if (channel.own !== null) {
      if (channel.queue.length >= MAX_QUEUED) {
        if (isRequest(m))
          this.#fail(channel, m.id, "Too many calls to Mozaic's tools are waiting.");
        return;
      }
      channel.queue.push(text);
      return;
    }
    this.#write(channel, text);
  }
  #write(channel, text) {
    const stdin = channel.child?.stdin;
    if (!stdin || stdin.destroyed)
      return;
    if (stdin.writableLength > WRITE_CAP) {
      this.#stopServer(channel, "it isn't reading what's written to it");
      return;
    }
    stdin.write(`${text}
`);
  }
  #start(channel, handshake = false) {
    const { command, args, env } = channel.given;
    const child = spawn4(command, args, {
      env: { ...process.env, ...env, MOZAIC_MCP_INSTRUCTIONS: SANDBOX_INSTRUCTIONS },
      stdio: ["pipe", "pipe", "ignore"]
    });
    channel.child = child;
    channel.own = null;
    this.#options.log(`started the ${channel.server} tool server, pid ${child.pid ?? "none"}`);
    child.stdin?.on("error", () => {});
    if (child.stdout)
      eachLine(child.stdout, MAX_LINE, {
        line: (line) => {
          if (channel.child === child)
            this.#fromServer(channel, line);
        },
        oversize: (bytes) => this.#options.log(`dropped a tool server line of ${bytes} bytes, over the 8 MB limit`)
      });
    const gone = (how) => {
      if (channel.child !== child)
        return;
      this.#serverGone(channel, how);
    };
    child.on("error", (error) => {
      if (child.pid === undefined)
        gone(`didn't start: ${error.message}`);
    });
    child.on("exit", (code, signal) => gone(`exited ${code ?? signal}`));
    if (handshake && channel.init !== null) {
      this.#count += 1;
      channel.own = idKey(`${OWN}${this.#count}`);
      this.#write(channel, JSON.stringify({ jsonrpc: "2.0", id: `${OWN}${this.#count}`, method: "initialize", params: channel.init }));
    }
  }
  #fromServer(channel, line) {
    const m = message(line);
    if (!m || !isReply(m))
      return;
    const key = idKey(m.id);
    if (key === channel.own) {
      channel.own = null;
      if (m.error !== undefined) {
        this.#stopServer(channel, "it didn't start again");
        return;
      }
      this.#write(channel, JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized" }));
      const queued = channel.queue;
      channel.queue = [];
      for (const text of queued)
        this.#write(channel, text);
      return;
    }
    const asked = channel.pending.get(key);
    if (!asked)
      return;
    channel.pending.delete(key);
    this.#touch(channel);
    const answer = shaped(asked.method, m, this.#rules);
    if (asked.method === "tools/list")
      this.#learn(channel, answer.result);
    const text = JSON.stringify(answer);
    if (!this.#options.send({ ch: "mcp", id: channel.id, line: text })) {
      this.#options.log(`an answer of ${text.length} bytes is too large for the link`);
      this.#answer(channel, errorReply(m.id, "That answer is too large to send to the sandbox."));
    }
  }
  #learn(channel, result) {
    for (const [name, info] of toolsIn(result)) {
      if (channel.known.size >= MAX_KNOWN2 && !channel.known.has(name))
        break;
      channel.known.set(name, info);
    }
  }
  #answer(channel, text) {
    this.#options.send({ ch: "mcp", id: channel.id, line: text });
  }
  #fail(channel, id, why) {
    channel.pending.delete(idKey(id));
    this.#answer(channel, errorReply(id, why));
  }
  #touch(channel) {
    clearTimeout(channel.idle);
    channel.idle = setTimeout(() => this.#stopServer(channel, `after ${Math.round(this.#idleMs / 1000)} s without a call`), this.#idleMs);
  }
  #serverGone(channel, how) {
    this.#options.log(`the ${channel.server} tool server ${how}`);
    channel.child = null;
    channel.own = null;
    clearTimeout(channel.idle);
    const waiting = [...channel.pending.keys()];
    for (const key of waiting)
      this.#fail(channel, JSON.parse(key), "Mozaic's tools stopped. Try again.");
    channel.queue = [];
  }
  #stopServer(channel, why) {
    const child = channel.child;
    clearTimeout(channel.idle);
    if (!child)
      return;
    this.#options.log(`stopped the ${channel.server} tool server ${why}`);
    this.#serverGone(channel, "was stopped");
    child.kill("SIGTERM");
    setTimeout(() => child.kill("SIGKILL"), 3000).unref();
  }
}

// packages/ds9-carrier/src/places.ts
var NO_HOLDER = 3;
var linkIn = (home, hash) => `${home}/.mozaic/ds9/link/${hash}`;
var sandboxLink = (hash) => linkIn(SANDBOX_HOME, hash);

// packages/ds9-carrier/src/rehome.ts
var REHOME_WAITS = [5000, 30000, 120000];
var START_GRACE = 1e4;
var RESTING_POLL = 2000;
var CALL_LIMIT = 120000;
var RESTING = new Set(["moving", "unclear"]);
var MAX_OPTIONS = 64;
var MAX_ASKS = 1024;
var cutTurn = (box) => `${box} stopped while Claude was working. Its files and conversation are kept.`;
var movedTurn = (box, side) => `${box} moved to ${side === "cloud" ? "the cloud" : "the laptop"} while this turn ran. Ask Claude to carry on.`;
var timeLimit = (box) => `${box} stopped at its time limit. Start it in Sandboxes.`;
var fields4 = (value) => typeof value === "object" && value !== null && !Array.isArray(value) ? value : null;
var child = (parent, name) => {
  const found = fields4(parent[name]);
  if (found)
    return found;
  const made = {};
  parent[name] = made;
  return made;
};
var remember = (set, value, cap) => {
  set.add(value);
  if (set.size > cap)
    set.delete(set.values().next().value);
};
function waitsFrom(text) {
  if (!text)
    return REHOME_WAITS;
  const waits = text.split(",").map((part) => Number(part) * 1000);
  return waits.length > 0 && waits.every((wait) => wait >= 0) ? waits : REHOME_WAITS;
}
function canResume(initialized) {
  const caps = fields4(fields4(initialized.result)?.agentCapabilities);
  if (fields4(caps?.sessionCapabilities)?.resume != null)
    return "resume";
  return caps?.loadSession === true ? "load" : null;
}

class Session {
  initialize = null;
  sessionId = null;
  cwd = SANDBOX_WORKSPACE;
  #mode = null;
  #options = new Map;
  #inits = new Set;
  #starts = new Map;
  #asks = new Set;
  #oldAsks = new Set;
  fromMozaic(m) {
    const params = fields4(m.params);
    if (isReply(m)) {
      this.#asks.delete(idKey(m.id));
      return;
    }
    if (!isRequest(m) || !params)
      return;
    const id = idKey(m.id);
    if (m.method === "initialize") {
      this.initialize = params;
      remember(this.#inits, id, MAX_ASKS);
    }
    if (m.method === "session/new" || m.method === "session/resume" || m.method === "session/load") {
      if (typeof params.cwd === "string")
        this.cwd = params.cwd;
      const named = typeof params.sessionId === "string" ? params.sessionId : null;
      this.#starts.set(id, named);
      if (this.#starts.size > MAX_ASKS)
        this.#starts.delete(this.#starts.keys().next().value);
    }
    if (m.method === "session/set_mode")
      this.#mode = params;
    if (m.method === "session/set_config_option" && typeof params.configId === "string") {
      this.#options.delete(params.configId);
      this.#options.set(params.configId, params);
      if (this.#options.size > MAX_OPTIONS)
        this.#options.delete(this.#options.keys().next().value);
    }
  }
  fromAdapter(m) {
    if (isRequest(m)) {
      this.#oldAsks.delete(idKey(m.id));
      remember(this.#asks, idKey(m.id), MAX_ASKS);
      return false;
    }
    if (!isReply(m))
      return false;
    const id = idKey(m.id);
    if (this.#starts.has(id)) {
      const named = this.#starts.get(id) ?? null;
      this.#starts.delete(id);
      const result = fields4(m.result);
      if (result && typeof result.sessionId === "string")
        this.sessionId = result.sessionId;
      else if (result && named)
        this.sessionId = named;
    }
    if (!this.#inits.delete(id))
      return false;
    const result = fields4(m.result);
    if (!result)
      return false;
    child(child(result, "agentCapabilities"), "sessionCapabilities").close = {};
    return true;
  }
  isOldAsk(m) {
    return isReply(m) && this.#oldAsks.delete(idKey(m.id));
  }
  retire() {
    for (const id of this.#asks)
      remember(this.#oldAsks, id, MAX_ASKS);
    this.#asks = new Set;
    this.#inits.clear();
    this.#starts.clear();
  }
  resumeCall(how, mcpServers = []) {
    if (!this.sessionId)
      return null;
    return { method: `session/${how}`, params: { sessionId: this.sessionId, cwd: this.cwd, mcpServers } };
  }
  replays() {
    const sessionId = this.sessionId;
    const calls = [];
    if (this.#mode)
      calls.push({ method: "session/set_mode", params: { ...this.#mode, sessionId } });
    for (const option of this.#options.values())
      calls.push({ method: "session/set_config_option", params: { ...option, sessionId } });
    return calls;
  }
}

// packages/ds9-carrier/src/ring.ts
var RING_BYTES = 16 * 1024 * 1024;
var RING_FRAMES = 50000;

class Ring {
  maxBytes;
  maxFrames;
  next = 0;
  dropped = 0;
  #frames = [];
  #head = 0;
  #bytes = 0;
  constructor(maxBytes = RING_BYTES, maxFrames = RING_FRAMES) {
    this.maxBytes = maxBytes;
    this.maxFrames = maxFrames;
  }
  get size() {
    return this.#frames.length - this.#head;
  }
  get bytes() {
    return this.#bytes;
  }
  get first() {
    return this.next - this.size;
  }
  full() {
    return this.size >= this.maxFrames || this.#bytes >= this.maxBytes;
  }
  add(build) {
    const text = build(this.next);
    this.next += 1;
    this.#frames.push(text);
    this.#bytes += Buffer.byteLength(text);
    while (this.size > 1 && (this.size > this.maxFrames || this.#bytes > this.maxBytes)) {
      this.#dropOldest();
      this.dropped += 1;
    }
    return text;
  }
  ack(upTo) {
    const end = Math.min(upTo, this.next);
    while (this.first < end)
      this.#dropOldest();
  }
  from(start) {
    const gap = start < this.first;
    const begin = Math.max(start, this.first);
    const offset = this.#head + (begin - this.first);
    return { gap, first: this.first, frames: this.#frames.slice(offset) };
  }
  clear() {
    this.next = 0;
    this.#frames = [];
    this.#head = 0;
    this.#bytes = 0;
  }
  #dropOldest() {
    const oldest = this.#frames[this.#head];
    if (oldest === undefined)
      return;
    this.#bytes -= Buffer.byteLength(oldest);
    this.#frames[this.#head] = "";
    this.#head += 1;
    if (this.#head > 1024 && this.#head * 2 > this.#frames.length) {
      this.#frames = this.#frames.slice(this.#head);
      this.#head = 0;
    }
  }
}

// packages/ds9-carrier/src/carrier.ts
var FIRST_BACKOFF = 500;
var LAST_BACKOFF = 1e4;
var ACK_EVERY = 200;
var WRITE_CAP2 = 16 * 1024 * 1024;
var STDERR_TAIL2 = 4096;
var LINK_FILES = ["holder.mjs", "attach.mjs"];
var OWN2 = "mozaic-ds9-rehome-";
var CLOSE_WITHIN = 1500;
var MAX_WAITING = 4096;
var RUNTIME_POLL = 1000;

class Blocked extends Error {
}
var mode = process.argv[2];
var bundle = fileURLToPath(import.meta.url);
if (isJobMode(mode))
  process.exit(await job(mode, process.argv.slice(3), bundle));
if (mode === "runtime")
  process.exit(await installOnce(process.argv.slice(3), dirname3(bundle)));
if (mode === "bring-back")
  process.exit(await bringBack(process.argv.slice(3)));
var { values, positionals } = parseArgs3({
  options: {
    box: { type: "string" },
    state: { type: "string" },
    logs: { type: "string" },
    sbx: { type: "string", default: "sbx" },
    ds9: { type: "string", default: "ds9" },
    idle: { type: "string", default: "30" },
    "silent-after": { type: "string" },
    "rehome-waits": { type: "string" },
    reads: { type: "string", default: FREE_READS },
    acts: { type: "string", default: "0" },
    "mcp-idle": { type: "string" },
    "mcp-hold": { type: "string" },
    runtime: { type: "boolean", default: false },
    "runtime-node-url": { type: "string" },
    "runtime-node-sha256": { type: "string" },
    "runtime-registry": { type: "string" },
    "runtime-poll": { type: "string" }
  },
  allowPositionals: true
});
var box = values.box ?? "";
var silentAfter = values["silent-after"] ? Number(values["silent-after"]) * 1000 : SILENT_AFTER;
var seconds2 = (text, fallback) => {
  const value = Number(text) * 1000;
  return text && value > 0 ? value : fallback;
};
if (!box || !values.state || !values.logs || positionals.length === 0 || !(silentAfter > 0)) {
  process.stderr.write(`usage: carrier --box <box> --state <dir> --logs <dir> --sbx <cmd> --ds9 <cmd> --idle <minutes> --reads <tools> --acts <0|1> -- <adapter argv>
`);
  process.exit(64);
}
if (values.runtime && positionals[0] !== ADAPTER_COMMAND) {
  process.stderr.write(`with --runtime the adapter argv starts with ${ADAPTER_COMMAND}
`);
  process.exit(64);
}
var state = values.state;
var waits = waitsFrom(values["rehome-waits"]);
var ds9 = values.ds9 ?? "ds9";
var adapterWords = positionals;
var terminal = process.env.MOZAIC_STREAM ?? process.env.MOZAIC_TERMINAL;
var key = terminal ? createHash3("sha256").update(terminal).digest("hex").slice(0, 16) : randomBytes(8).toString("hex");
var gen = randomBytes(8).toString("hex");
var log = new Log(join4(values.logs, `${key}.log`));
var here = dirname3(fileURLToPath(import.meta.url));
var linkFiles = Object.fromEntries(LINK_FILES.map((name) => [name, readFileSync4(join4(here, name), "utf8")]));
var hash = createHash3("sha256").update(LINK_FILES.map((name) => linkFiles[name]).join("\x00")).digest("hex").slice(0, 16);
var link = sandboxLink(hash);
var runtimeFiles = values.runtime ? {
  packageJson: readFileSync4(join4(here, "runtime", "package.json"), "utf8"),
  lockfile: readFileSync4(join4(here, "runtime", "package-lock.json"), "utf8")
} : null;
var runtimeHash = runtimeFiles ? pinsHash(runtimeFiles) : "";
var runtimeSource = {
  nodeUrl: values["runtime-node-url"],
  nodeSha256: values["runtime-node-sha256"],
  registry: values["runtime-registry"]
};
var ring = new Ring;
var sideNow = null;
var reach = new Reach(link, key, {
  free: freeReads(values.reads),
  acts: values.acts === "1",
  own: terminal ?? null,
  send: toShim,
  toMozaic,
  log: (text) => log.write(text),
  sessionId: () => session.sessionId,
  place: () => ({ box, side: sideNow, network: savedNetwork(state, box) }),
  idleMs: seconds2(values["mcp-idle"], MCP_IDLE),
  holdMs: seconds2(values["mcp-hold"], MCP_HOLD)
});
var prompts = new Set;
var answeredHere = new Set;
var child2 = null;
var linked = false;
var liveness = null;
var received = 0;
var acked = 0;
var backoff = FIRST_BACKOFF;
var retry;
var ending = false;
var session = new Session;
var holderId = null;
var lostHolder = false;
var handshaking = false;
var held = [];
var heldBytes = 0;
var loading = false;
var dropped = 0;
var calls = new Map;
var callCount = 0;
var failures = 0;
var holderStarted = null;
var sideNext = null;
var resting = null;
var holderSide = null;
var unsent = new Set;
var closing = null;
var lostAt = null;
var parked = null;
var waiting = new Set;
var lost = `Some of Claude's output was lost while the link to ${box} was down. Its work in the sandbox is kept.`;
var atLimit = () => savedState(state, box) === "stopped" && savedSide(state, box) === "cloud";
var toWait = () => RESTING.has(savedState(state, box) ?? "") || atLimit();
var cutFor = (side) => holderSide && side && side !== holderSide ? movedTurn(box, side) : cutTurn(box);
var tooFull = `${box} can't take a new prompt while its link is down and Mozaic's messages to it fill the buffer. Try again once it's back.`;
function toMozaic(line) {
  process.stdout.write(`${line}
`);
}
function write(text) {
  const to = child2;
  if (!to || to.stdin.destroyed)
    return;
  if (to.stdin.writableLength > WRITE_CAP2) {
    replace("the link isn't taking what's written to it");
    return;
  }
  to.stdin.write(`${text}
`);
}
function control(frame) {
  write(encoded(frame));
}
function sendFrame(frame) {
  const before = ring.dropped;
  const text = ring.add((n) => encoded({ ...frame, n }));
  if (ring.dropped > before)
    log.write(`dropped ${ring.dropped - before} unsent frames to stay within the buffer`);
  if (linked)
    write(text);
}
function send(text) {
  sendFrame({ ch: "acp", line: text });
}
function toShim(frame) {
  if (Buffer.byteLength(encoded({ ...frame, n: ring.next })) > MAX_LINE)
    return false;
  sendFrame(frame);
  return true;
}
var heldFull = () => held.length >= RING_FRAMES || heldBytes >= RING_BYTES;
function hold(lines) {
  held = lines;
  heldBytes = lines.reduce((sum, text) => sum + Buffer.byteLength(text), 0);
}
function sendAck() {
  if (received === acked || !linked)
    return;
  acked = received;
  control({ ch: "ack", seq: received });
}
function fromMozaic(line) {
  const m = message(line);
  if (m && isReply(m) && isCardId(m.id)) {
    reach.answered(m);
    return;
  }
  let text = line;
  if (m && forSandbox(m, (given) => reach.rewrite(given)))
    text = JSON.stringify(m);
  if (m && isRequest(m))
    log.write(`from Mozaic: ${summary(m, text.length)}`);
  if (m && isRequest(m) && m.method === "session/close") {
    close(m.id);
    return;
  }
  if (m && session.isOldAsk(m)) {
    log.write(`dropped Mozaic's ${summary(m, text.length)} to an adapter that's gone`);
    return;
  }
  const bytes = Buffer.byteLength(encoded({ ch: "acp", n: ring.next, line: text }));
  if (bytes > MAX_LINE) {
    log.write(`refused a message of ${bytes} bytes, over the 8 MB limit`);
    if (m && isRequest(m))
      toMozaic(errorReply(m.id, `That message is too large to send to ${box}.`));
    return;
  }
  if (m)
    session.fromMozaic(m);
  if (m && isRequest(m) && m.method === "session/prompt" && !linked && !handshaking && atLimit()) {
    log.write("refused a prompt: the box stopped at its time limit");
    toMozaic(errorReply(m.id, timeLimit(box)));
    return;
  }
  if (parked && m && isRequest(m) && m.method === "session/prompt")
    unpark();
  if (m && isRequest(m) && m.method === "session/prompt") {
    if (handshaking ? heldFull() : !linked && ring.full()) {
      log.write(`refused a prompt: the link is down and ${ring.size} frames wait`);
      toMozaic(errorReply(m.id, tooFull));
      return;
    }
    prompts.add(idKey(m.id));
    if (!linked || handshaking)
      unsent.add(idKey(m.id));
  }
  if (m && isRequest(m))
    remember(waiting, idKey(m.id), MAX_WAITING);
  if (!handshaking) {
    send(text);
    return;
  }
  if (heldFull()) {
    log.write(`dropped ${summary(m, text.length)}: the buffer is full while the conversation resumes`);
    return;
  }
  held.push(text);
  heldBytes += Buffer.byteLength(text);
}
function accepted(seq) {
  if (seq === undefined || seq < received)
    return false;
  if (seq > received) {
    log.write(`holder frames ${received} to ${seq - 1} never came`);
    failPrompts();
  }
  received = seq + 1;
  if (received - acked >= ACK_EVERY)
    sendAck();
  return true;
}
function fromHolderAcp(line) {
  const m = message(line);
  if (m && namesCard(m)) {
    log.write(`dropped the sandbox's ${summary(m, line.length)}: that id is the carrier's own`);
    return;
  }
  if (m && isReply(m)) {
    const id = idKey(m.id);
    const call = calls.get(id);
    if (call) {
      calls.delete(id);
      call.done(m);
      return;
    }
    waiting.delete(id);
    if (answeredHere.delete(id)) {
      log.write(`dropped the adapter's late ${summary(m, line.length)}`);
      return;
    }
    prompts.delete(id);
    unsent.delete(id);
  }
  if (loading && m?.method === "session/update") {
    dropped += 1;
    return;
  }
  const text = m && session.fromAdapter(m) ? JSON.stringify(m) : line;
  if (session.sessionId)
    reach.sessionKnown();
  if (m && (isRequest(m) || isReply(m)))
    log.write(`to Mozaic: ${summary(m, text.length)}`);
  toMozaic(text);
}
function failPrompts(why = lost, after = "a gap", keepUnsent = false) {
  let count = 0;
  for (const id of prompts) {
    if (keepUnsent && unsent.has(id))
      continue;
    toMozaic(errorReply(JSON.parse(id), why));
    answeredHere.add(id);
    waiting.delete(id);
    prompts.delete(id);
    unsent.delete(id);
    count += 1;
  }
  if (count > 0)
    log.write(`answered ${count} prompt(s) with an error after ${after}`);
}
function noteHolderLost(why) {
  if (holderId === null || lostHolder)
    return;
  lostHolder = true;
  lostAt = ring.next;
  reach.stop();
  log.write(`the holder in ${box} is gone`);
  failPrompts(why, "losing the holder", true);
}
function call(method, params) {
  callCount += 1;
  const id = `${OWN2}${callCount}`;
  const key = idKey(id);
  return new Promise((done, fail) => {
    const limit = setTimeout(() => {
      calls.delete(key);
      fail(new Error(`its agent didn't answer ${method}`));
    }, CALL_LIMIT);
    const settle = (then) => (value) => {
      clearTimeout(limit);
      then(value);
    };
    calls.set(key, { done: settle(done), fail: settle(fail) });
    const text = JSON.stringify({ jsonrpc: "2.0", id, method, params });
    log.write(`rehoming: ${summary(message(text), text.length)}`);
    send(text);
  });
}
function dropCalls() {
  const pending = [...calls.values()];
  calls.clear();
  for (const pendingCall of pending)
    pendingCall.fail(new Error("replaced"));
}
function stillQueued() {
  const lines = [];
  const since = lostAt ?? ring.next;
  for (const text of ring.from(ring.first).frames) {
    const frame = parsed(text);
    if (frame?.ch !== "acp")
      continue;
    const m = message(frame.line);
    const before = (frame.n ?? 0) < since;
    if (before && !(m && isRequest(m) && waiting.has(idKey(m.id))))
      continue;
    if (m && isRequest(m) && typeof m.id === "string" && m.id.startsWith(OWN2))
      continue;
    if (m && isRequest(m) && m.method === "session/prompt" && !prompts.has(idKey(m.id)))
      continue;
    if (m && session.isOldAsk(m))
      continue;
    lines.push(frame.line);
  }
  return lines;
}
function rehomed(token) {
  log.write(`a new holder in ${box}; resuming the conversation`);
  received = 0;
  acked = 0;
  if (!lostHolder)
    failPrompts(cutFor(sideNow), "losing the holder", true);
  lostHolder = false;
  session.retire();
  reach.stop();
  answeredHere.clear();
  dropCalls();
  hold([...stillQueued(), ...held]);
  lostAt = null;
  ring.clear();
  handshaking = true;
  handshake(token);
}
async function handshake(token) {
  try {
    if (session.initialize) {
      const initialized = await call("initialize", session.initialize);
      if (initialized.error !== undefined)
        throw new Error("its agent didn't start");
      if (session.sessionId)
        await resume(initialized);
    }
    if (holderId !== token || ending)
      return;
    handshaking = false;
    const lines = held;
    held = [];
    heldBytes = 0;
    log.write(`resumed the conversation; sending ${lines.length} waiting message(s)`);
    for (const text of lines)
      send(text);
    unsent.clear();
  } catch (error) {
    if (holderId !== token || ending)
      return;
    loading = false;
    giveUp(`Couldn't continue the conversation in ${box}: ${error.message}.`);
  }
}
function unasked(text) {
  const m = message(text);
  return !(m && isRequest(m) && m.method === "session/prompt" && !prompts.has(idKey(m.id)));
}
function park(reason) {
  log.write(`waiting for a prompt to try again: ${reason}`);
  parked = reason;
  clearTimeout(retry);
  failPrompts(`${reason} Send another prompt to try again.`, "giving up for now");
  hold(held.filter(unasked));
  if (!linked)
    return;
  lostHolder = true;
  lostAt = ring.next;
  reach.stop();
  control({ ch: "stop" });
}
function unpark() {
  log.write("a prompt came; trying again");
  parked = null;
  failures = 0;
  holderStarted = null;
  backoff = FIRST_BACKOFF;
  if (!child2)
    connect();
}
async function resume(initialized) {
  const how = canResume(initialized);
  const resuming = how ? session.resumeCall(how, reach.shims) : null;
  if (!how || !resuming)
    throw new Error("its agent can't resume a conversation");
  loading = how === "load";
  dropped = 0;
  const resumed = await call(resuming.method, resuming.params);
  loading = false;
  if (how === "load")
    log.write(`dropped ${dropped} replayed update(s) while loading`);
  if (resumed.error !== undefined)
    throw new Error(`its agent couldn't ${how} the conversation`);
  for (const replay of session.replays()) {
    const answered = await call(replay.method, replay.params);
    if (answered.error !== undefined)
      log.write(`${replay.method} didn't take after rehoming`);
  }
}
function giveUp(reason) {
  if (session.sessionId) {
    park(reason);
    return;
  }
  log.write(`giving up: ${reason}`);
  for (const id of waiting)
    toMozaic(errorReply(JSON.parse(id), reason));
  process.stderr.write(`${reason}
`);
  end(75);
}
function close(id) {
  if (ending || closing)
    return;
  log.write("Mozaic closed the session; stopping the holder");
  let done = false;
  const finish = () => {
    if (done)
      return;
    done = true;
    toMozaic(JSON.stringify({ jsonrpc: "2.0", id, result: {} }));
    end(0);
  };
  if (!linked) {
    finish();
    return;
  }
  closing = finish;
  setTimeout(finish, CLOSE_WITHIN);
  control({ ch: "stop" });
}
function fromHolder(frame) {
  liveness?.heard();
  if (frame.ch === "hello" && frame.role === undefined) {
    const fresh = holderId !== null && frame.holder !== holderId;
    holderId = frame.holder;
    linked = true;
    backoff = FIRST_BACKOFF;
    failures = 0;
    holderStarted = null;
    sideNext = null;
    if (fresh) {
      rehomed(frame.holder);
      holderSide = sideNow;
      return;
    }
    holderSide = sideNow;
    unsent.clear();
    ring.ack(frame.got);
    const replay = ring.from(frame.got);
    if (replay.gap)
      log.write(`the holder never got frames ${frame.got} to ${replay.first - 1}`);
    log.write(`attached; replaying ${replay.frames.length}, the holder keeps from ${frame.first}`);
    for (const text of replay.frames)
      write(text);
    return;
  }
  if (!linked)
    return;
  if (frame.ch === "acp") {
    if (accepted(frame.seq))
      fromHolderAcp(frame.line);
    return;
  }
  if (frame.ch === "mcp-open" || frame.ch === "mcp" || frame.ch === "mcp-close") {
    if (accepted(frame.seq))
      fromTool(frame);
    return;
  }
  if (frame.ch === "gap") {
    log.write(`a gap: holder frames ${received} to ${frame.first - 1} were dropped`);
    received = frame.first;
    failPrompts();
    return;
  }
  if (frame.ch === "pong") {
    ring.ack(frame.got);
    return;
  }
  if (frame.ch === "stopped") {
    closing?.();
    return;
  }
  if (frame.ch === "exit") {
    if (frame.seq !== undefined && frame.seq >= received)
      received = frame.seq + 1;
    log.write(`the adapter exited ${frame.code}`);
    sendAck();
    end(frame.code ?? 1);
  }
}
function fromTool(frame) {
  if (frame.ch === "mcp-open")
    reach.open(frame.id, frame.server);
  if (frame.ch === "mcp")
    reach.line(frame.id, frame.line);
  if (frame.ch === "mcp-close")
    reach.closed(frame.id);
}
function replace(why) {
  const old = child2;
  if (!old)
    return;
  log.write(`replacing the link: ${why}`);
  old.kill("SIGTERM");
  setTimeout(() => old.kill("SIGKILL"), 3000).unref();
}
async function sideOf() {
  if (sideNext)
    return sideNext;
  const saved = savedSide(state, box);
  if (saved)
    return saved;
  const listed = await run(ds9, ["ls", "--json"]);
  return listedSide(listed.stdout, box);
}
function installing(side) {
  if (!runtimeFiles)
    return null;
  return {
    box,
    side,
    sbx: values.sbx ?? "sbx",
    ds9,
    hash: runtimeHash,
    files: runtimeFiles,
    source: runtimeSource,
    poll: Number(values["runtime-poll"]) > 0 ? Number(values["runtime-poll"]) : RUNTIME_POLL,
    ending: () => ending,
    say: (preparing) => writeStatus(state, box, preparing),
    log: (text) => log.write(text)
  };
}
async function adapterFor(side) {
  const install = installing(side);
  if (!install)
    return adapterWords;
  const ready = await ensureRuntime(install);
  if ("retry" in ready)
    return ready.retry;
  if ("blocked" in ready)
    throw new Blocked(ready.blocked);
  return adapterArgv(ready.dir, adapterWords.slice(1));
}
var WAIT = "waiting on the state file";
async function startHolder(side) {
  const script = uploadScript(linkIn("$HOME", hash), linkFiles, hash);
  const prepared = await run(values.sbx ?? "sbx", [...cloudFlag(side), "exec", "-i", box, "sh", "-s"], script);
  if (prepared.code !== 0)
    return `couldn't put the link files in ${box} (exit ${prepared.code})`;
  const adapter = await adapterFor(side);
  if (ending)
    return "ending";
  if (typeof adapter === "string")
    return adapter;
  if (toWait())
    return WAIT;
  const holder = ["node", `${link}/holder.mjs`, key, "--idle", values.idle ?? "30", "--", ...adapter];
  const started = await run(ds9, ["exec", box, sideFlag(side), "--detach", "--json", "--", ...holder]);
  if (started.code !== 0)
    return `couldn't start Claude's holder in ${box} (exit ${started.code})`;
  log.write(`started a holder in ${box}`);
  return null;
}
function again() {
  if (ending || closing || parked)
    return;
  clearTimeout(retry);
  retry = setTimeout(() => void connect(), backoff);
  backoff = Math.min(backoff * 2, LAST_BACKOFF);
}
function failed(reason) {
  if (ending)
    return;
  failures += 1;
  log.write(`a rehome failed (${failures} of ${waits.length + 1}): ${reason}`);
  if (failures > waits.length) {
    giveUp(`Lost ${box} and couldn't bring it back: ${reason}.`);
    return;
  }
  clearTimeout(retry);
  retry = setTimeout(() => void connect(), waits[failures - 1]);
}
async function needHolder(side, stopped) {
  const limited = stopped && side === "cloud";
  noteHolderLost(limited ? timeLimit(box) : cutFor(side));
  if (limited) {
    holderStarted = null;
    return failed(`${box} stopped at its time limit`);
  }
  if (toWait())
    return again();
  if (holderStarted !== null) {
    if (!stopped && Date.now() - holderStarted < START_GRACE)
      return again();
    holderStarted = null;
    return failed(`the holder started in ${box} never answered`);
  }
  if (stopped) {
    const started = await run(ds9, ["start", box, sideFlag(side)]);
    if (ending)
      return;
    if (started.code !== 0)
      return failed(`ds9 couldn't start ${box} (exit ${started.code})`);
    log.write(`started ${box}`);
  }
  let why;
  try {
    why = await startHolder(side);
  } catch (error) {
    if (!(error instanceof Blocked))
      throw error;
    if (ending)
      return;
    return giveUp(error.message);
  }
  if (ending)
    return;
  if (why === WAIT)
    return again();
  if (why)
    return failed(why);
  holderStarted = Date.now();
  again();
}
async function connect() {
  if (ending || closing || child2 || parked)
    return;
  const said = savedState(state, box) ?? "";
  const limited = atLimit();
  if (RESTING.has(said) || limited) {
    if (resting !== said)
      log.write(limited ? `${box} stopped at its time limit; waiting` : `${box} is moving or unclear; waiting`);
    resting = said;
    sideNext = null;
    if (limited)
      failPrompts(timeLimit(box), "the time limit");
    clearTimeout(retry);
    retry = setTimeout(() => void connect(), RESTING_POLL);
    return;
  }
  resting = null;
  const side = await sideOf();
  if (ending)
    return;
  if (!side)
    return failed(`can't tell where ${box} is`);
  sideNow = side;
  const attach = spawn5(values.sbx ?? "sbx", [...cloudFlag(side), "exec", "-i", box, "node", `${link}/attach.mjs`, key], {
    env: outside(),
    stdio: ["pipe", "pipe", "pipe"]
  });
  child2 = attach;
  linked = false;
  let errors = "";
  attach.stdin.on("error", () => {});
  attach.stderr.on("data", (chunk) => {
    errors = (errors + chunk.toString("utf8")).slice(-STDERR_TAIL2);
  });
  eachLine(attach.stdout, MAX_LINE, {
    line: (line) => {
      if (child2 !== attach)
        return;
      const frame = parsed(line, (why) => log.write(why));
      if (frame)
        fromHolder(frame);
    },
    oversize: (bytes) => log.write(`refused a holder line of ${bytes} bytes, over the 8 MB limit`)
  });
  control({ ch: "hello", role: "carrier", key, gen, from: received });
  liveness?.stop();
  liveness = new Liveness({
    silentAfter,
    replace,
    ping: () => control({ ch: "ping", t: Date.now() }),
    tick: sendAck
  });
  liveness.start();
  let gone = false;
  const closed = (code) => {
    if (gone)
      return;
    gone = true;
    lostLink(attach, code, errors, side);
  };
  attach.on("error", (error) => {
    errors += error.message;
    if (attach.pid === undefined)
      closed(null);
  });
  attach.on("close", closed);
}
async function lostLink(attach, code, errors, side) {
  if (child2 !== attach)
    return;
  const wasLinked = linked;
  child2 = null;
  linked = false;
  liveness?.stop();
  if (ending || closing)
    return;
  log.write(`the link to ${box} closed (exit ${code})${wasLinked ? "" : " before a holder answered"}`);
  if (wasLinked)
    return again();
  if (code === NO_HOLDER || /Cannot find module/.test(errors))
    return needHolder(side, false);
  const row = listedBox((await run(ds9, ["ls", "--json"])).stdout, box);
  if (ending || closing)
    return;
  if (!row)
    return failed(`ds9 doesn't list ${box}`);
  if (row.where !== side) {
    log.write(`${box} is on the ${row.where} side now`);
    sideNext = row.where;
    return again();
  }
  if (row.status === "stopped")
    return needHolder(side, true);
  again();
}
function end(code) {
  if (ending)
    return;
  ending = true;
  if (runtimeFiles)
    writeStatus(state, box, null);
  clearTimeout(retry);
  liveness?.stop();
  dropCalls();
  reach.stop();
  const last = child2;
  log.write(`exiting ${code}`);
  setTimeout(() => {
    last?.kill("SIGTERM");
    process.stdout.write("", () => process.exit(code));
  }, 100);
}
eachLine(process.stdin, MAX_LINE, {
  line: fromMozaic,
  oversize: (bytes) => log.write(`refused a line from Mozaic of ${bytes} bytes, over the 8 MB limit`),
  end: () => end(0)
});
process.on("SIGTERM", () => end(0));
process.on("SIGINT", () => end(0));
process.on("exit", () => {
  child2?.kill("SIGTERM");
  reach.stop();
});
log.write(`starting for ${box}, link ${hash}, generation ${gen}`);
connect();
