// packages/ds9-carrier/src/carrier.ts
import { spawn as spawn2 } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import { readFileSync as readFileSync2 } from "node:fs";
import { dirname as dirname2, join as join2 } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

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
function forSandbox(m) {
  if (typeof m.method !== "string" || !starts.has(m.method))
    return false;
  const params = m.params;
  if (typeof params !== "object" || params === null)
    return false;
  const fields = params;
  fields.mcpServers = [];
  const cwd = fields.cwd;
  if (typeof cwd !== "string" || !(cwd === SANDBOX_HOME || cwd.startsWith(`${SANDBOX_HOME}/`)))
    fields.cwd = SANDBOX_WORKSPACE;
  return true;
}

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
var holderHello = { gen: "string", got: "number", first: "number" };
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
  return frame.role === "carrier" ? carrierHello : frame.role === undefined ? holderHello : undefined;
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
import { appendFileSync, mkdirSync, renameSync, statSync } from "node:fs";
import { dirname } from "node:path";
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
      mkdirSync(dirname(path), { recursive: true });
    } catch {}
  }
  write(text) {
    const line = `${new Date().toISOString()} ${text}
`;
    const bytes = Buffer.byteLength(line);
    try {
      if (this.#size > 0 && this.#size + bytes > this.cap) {
        renameSync(this.path, `${this.path}.1`);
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

// packages/ds9-carrier/src/places.ts
var NO_HOLDER = 3;
var linkIn = (home, hash) => `${home}/.mozaic/ds9/link/${hash}`;
var sandboxLink = (hash) => linkIn(SANDBOX_HOME, hash);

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

// packages/ds9-carrier/src/sandbox.ts
import { spawn } from "node:child_process";
import { readFileSync } from "node:fs";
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
function savedSide(state, box) {
  try {
    const saved = JSON.parse(readFileSync(join(state, "boxes", `${box}.json`), "utf8"));
    const side = typeof saved === "object" && saved !== null ? saved.side : null;
    return isSide(side) ? side : null;
  } catch {
    return null;
  }
}
function listedSide(listing, box) {
  try {
    const listed = JSON.parse(listing);
    const where = listed.boxes?.find((row) => row.name === box)?.where;
    return isSide(where) ? where : null;
  } catch {
    return null;
  }
}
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

// packages/ds9-carrier/src/carrier.ts
var FIRST_BACKOFF = 500;
var LAST_BACKOFF = 1e4;
var ACK_EVERY = 200;
var WRITE_CAP = 16 * 1024 * 1024;
var STDERR_TAIL = 4096;
var LINK_FILES = ["holder.mjs", "attach.mjs"];
var { values, positionals } = parseArgs({
  options: {
    box: { type: "string" },
    state: { type: "string" },
    logs: { type: "string" },
    sbx: { type: "string", default: "sbx" },
    ds9: { type: "string", default: "ds9" },
    idle: { type: "string", default: "30" },
    "silent-after": { type: "string" }
  },
  allowPositionals: true
});
var box = values.box ?? "";
var silentAfter = values["silent-after"] ? Number(values["silent-after"]) * 1000 : SILENT_AFTER;
if (!box || !values.state || !values.logs || positionals.length === 0 || !(silentAfter > 0)) {
  process.stderr.write(`usage: carrier --box <box> --state <dir> --logs <dir> --sbx <cmd> --ds9 <cmd> --idle <minutes> -- <adapter argv>
`);
  process.exit(64);
}
var state = values.state;
var adapterArgv = positionals;
var terminal = process.env.MOZAIC_TERMINAL;
var key = terminal ? createHash("sha256").update(terminal).digest("hex").slice(0, 16) : randomBytes(8).toString("hex");
var gen = randomBytes(8).toString("hex");
var log = new Log(join2(values.logs, `${key}.log`));
var here = dirname2(fileURLToPath(import.meta.url));
var linkFiles = Object.fromEntries(LINK_FILES.map((name) => [name, readFileSync2(join2(here, name), "utf8")]));
var hash = createHash("sha256").update(LINK_FILES.map((name) => linkFiles[name]).join("\x00")).digest("hex").slice(0, 16);
var link = sandboxLink(hash);
var ring = new Ring;
var prompts = new Set;
var answeredHere = new Set;
var child = null;
var linked = false;
var liveness = null;
var received = 0;
var acked = 0;
var backoff = FIRST_BACKOFF;
var retry;
var ending = false;
var lost = `Some of Claude's output was lost while the link to ${box} was down. Its work in the sandbox is kept.`;
var tooFull = `${box} can't take a new prompt while its link is down and Mozaic's messages to it fill the buffer. Try again once it's back.`;
function toMozaic(line) {
  process.stdout.write(`${line}
`);
}
function write(text) {
  const to = child;
  if (!to || to.stdin.destroyed)
    return;
  if (to.stdin.writableLength > WRITE_CAP) {
    replace("the link isn't taking what's written to it");
    return;
  }
  to.stdin.write(`${text}
`);
}
function control(frame) {
  write(encoded(frame));
}
function sendAck() {
  if (received === acked || !linked)
    return;
  acked = received;
  control({ ch: "ack", seq: received });
}
function fromMozaic(line) {
  const m = message(line);
  let text = line;
  if (m && forSandbox(m))
    text = JSON.stringify(m);
  if (m && isRequest(m))
    log.write(`from Mozaic: ${summary(m, text.length)}`);
  const bytes = Buffer.byteLength(encoded({ ch: "acp", n: ring.next, line: text }));
  if (bytes > MAX_LINE) {
    log.write(`refused a message of ${bytes} bytes, over the 8 MB limit`);
    if (m && isRequest(m))
      toMozaic(errorReply(m.id, `That message is too large to send to ${box}.`));
    return;
  }
  if (m && isRequest(m) && m.method === "session/prompt") {
    if (!linked && ring.full()) {
      log.write(`refused a prompt: the link is down and ${ring.size} frames wait`);
      toMozaic(errorReply(m.id, tooFull));
      return;
    }
    prompts.add(idKey(m.id));
  }
  const before = ring.dropped;
  const frame = ring.add((n) => encoded({ ch: "acp", n, line: text }));
  if (ring.dropped > before)
    log.write(`dropped ${ring.dropped - before} unsent frames to stay within the buffer`);
  if (linked)
    write(frame);
}
function fromHolderAcp(seq, line) {
  if (seq === undefined || seq < received)
    return;
  if (seq > received) {
    log.write(`holder frames ${received} to ${seq - 1} never came`);
    failPrompts();
  }
  received = seq + 1;
  if (received - acked >= ACK_EVERY)
    sendAck();
  const m = message(line);
  if (m && isReply(m)) {
    const id = idKey(m.id);
    if (answeredHere.delete(id)) {
      log.write(`dropped the adapter's late ${summary(m, line.length)}`);
      return;
    }
    prompts.delete(id);
  }
  if (m && (isRequest(m) || isReply(m)))
    log.write(`to Mozaic: ${summary(m, line.length)}`);
  toMozaic(line);
}
function failPrompts() {
  for (const id of prompts) {
    toMozaic(errorReply(JSON.parse(id), lost));
    answeredHere.add(id);
  }
  if (prompts.size > 0)
    log.write(`answered ${prompts.size} prompt(s) with an error after a gap`);
  prompts.clear();
}
function fromHolder(frame) {
  liveness?.heard();
  if (frame.ch === "hello" && frame.role === undefined) {
    linked = true;
    backoff = FIRST_BACKOFF;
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
    fromHolderAcp(frame.seq, frame.line);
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
  if (frame.ch === "exit") {
    if (frame.seq !== undefined && frame.seq >= received)
      received = frame.seq + 1;
    log.write(`the adapter exited ${frame.code}`);
    sendAck();
    end(frame.code ?? 1);
  }
}
function replace(why) {
  const old = child;
  if (!old)
    return;
  log.write(`replacing the link: ${why}`);
  old.kill("SIGTERM");
  setTimeout(() => old.kill("SIGKILL"), 3000).unref();
}
async function sideOf() {
  const saved = savedSide(state, box);
  if (saved)
    return saved;
  const listed = await run(values.ds9 ?? "ds9", ["ls", "--json"]);
  return listedSide(listed.stdout, box);
}
async function startHolder(side) {
  const script = uploadScript(linkIn("$HOME", hash), linkFiles, hash);
  const prepared = await run(values.sbx ?? "sbx", [...cloudFlag(side), "exec", "-i", box, "sh", "-s"], script);
  if (prepared.code !== 0) {
    log.write(`couldn't put the link files in ${box}: exit ${prepared.code}`);
    return;
  }
  const holder = ["node", `${link}/holder.mjs`, key, "--idle", values.idle ?? "30", "--", ...adapterArgv];
  const started = await run(values.ds9 ?? "ds9", ["exec", box, sideFlag(side), "--detach", "--json", "--", ...holder]);
  log.write(started.code === 0 ? `started a holder in ${box}` : `couldn't start a holder in ${box}: exit ${started.code}`);
}
function again() {
  if (ending)
    return;
  clearTimeout(retry);
  retry = setTimeout(() => void connect(), backoff);
  backoff = Math.min(backoff * 2, LAST_BACKOFF);
}
async function connect() {
  if (ending || child)
    return;
  const side = await sideOf();
  if (ending)
    return;
  if (!side) {
    log.write(`can't tell where ${box} is`);
    return again();
  }
  const attach = spawn2(values.sbx ?? "sbx", [...cloudFlag(side), "exec", "-i", box, "node", `${link}/attach.mjs`, key], {
    env: outside(),
    stdio: ["pipe", "pipe", "pipe"]
  });
  child = attach;
  linked = false;
  let errors = "";
  attach.stdin.on("error", () => {});
  attach.stderr.on("data", (chunk) => {
    errors = (errors + chunk.toString("utf8")).slice(-STDERR_TAIL);
  });
  eachLine(attach.stdout, MAX_LINE, {
    line: (line) => {
      if (child !== attach)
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
  if (child !== attach)
    return;
  const wasLinked = linked;
  child = null;
  linked = false;
  liveness?.stop();
  if (ending)
    return;
  log.write(`the link to ${box} closed (exit ${code})${wasLinked ? "" : " before a holder answered"}`);
  if (!wasLinked && (code === NO_HOLDER || /Cannot find module/.test(errors)))
    await startHolder(side);
  again();
}
function end(code) {
  if (ending)
    return;
  ending = true;
  clearTimeout(retry);
  liveness?.stop();
  const last = child;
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
process.on("exit", () => child?.kill("SIGTERM"));
log.write(`starting for ${box}, link ${hash}, generation ${gen}`);
connect();
