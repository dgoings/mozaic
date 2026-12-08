// packages/ds9-carrier/src/holder.ts
import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { existsSync, mkdirSync as mkdirSync2, rmSync } from "node:fs";
import { connect, createServer } from "node:net";
import { homedir } from "node:os";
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
var idKey = (id) => JSON.stringify(id) ?? "null";
function summary(m, bytes) {
  if (!m)
    return `a line that isn't JSON-RPC, ${bytes} bytes`;
  const id = m.id === undefined ? "" : ` #${idKey(m.id).slice(0, 40)}`;
  if (typeof m.method === "string")
    return `${m.method.slice(0, 80)}${id}, ${bytes} bytes`;
  return `${m.error === undefined ? "reply" : "error"}${id}, ${bytes} bytes`;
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
import { join } from "node:path";
var KEY = /^[0-9a-f]{16}$/;
var sessionsIn = (home) => join(home, ".mozaic", "ds9", "sessions");
var socketName = (key) => `${key}.sock`;
var holderLogIn = (home, key) => join(home, ".mozaic", "ds9", "logs", `${key}.log`);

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

// packages/ds9-carrier/src/holder.ts
var CARRIER_SILENT_AFTER = 45000;
var HELLO_WITHIN = 1e4;
var KILL_AFTER = 3000;
var WRITE_CAP = 16 * 1024 * 1024;
var MAX_SHIMS = 16;
var { values, positionals } = parseArgs({
  options: { idle: { type: "string", default: "30" } },
  allowPositionals: true
});
var [key = "", ...adapterArgv] = positionals;
var idleMinutes = Number(values.idle);
if (!KEY.test(key) || adapterArgv.length === 0 || !(idleMinutes > 0)) {
  process.stderr.write(`usage: holder <key> --idle <minutes> -- <adapter argv>
`);
  process.exit(64);
}
var home = homedir();
var workdir = process.cwd();
var sessions = sessionsIn(home);
var socketPath = socketName(key);
var log = new Log(holderLogIn(home, key));
var ring = new Ring;
var instance = randomBytes(8).toString("hex");
var got = 0;
var gen = null;
var carrier = null;
var greeted = null;
var liveness = null;
var idle;
var adapter = null;
var exitSeq = null;
var finishing = false;
var shims = new Map;
var shimCount = 0;
function send(socket, text) {
  if (socket.destroyed)
    return;
  if (socket.writableLength > WRITE_CAP) {
    log.write(`the carrier isn't reading, ${socket.writableLength} bytes waiting; dropping it`);
    socket.destroy();
    return;
  }
  socket.write(`${text}
`);
}
function push(frame) {
  const text = ring.add((seq) => encoded({ ...frame, seq }));
  if (carrier)
    send(carrier, text);
  return ring.next - 1;
}
function startAdapter() {
  const [command = "", ...args] = adapterArgv;
  const child = spawn(command, args, { cwd: workdir, stdio: ["pipe", "pipe", "pipe"] });
  adapter = child;
  let errors = 0;
  log.write(`started the adapter, pid ${child.pid ?? "none"}`);
  child.stdin?.on("error", () => {});
  child.stderr?.on("data", (chunk) => {
    errors += chunk.length;
  });
  if (child.stdout)
    eachLine(child.stdout, MAX_LINE, {
      line: (line) => {
        if (adapter === child)
          push({ ch: "acp", line });
      },
      oversize: (bytes) => log.write(`dropped an adapter line of ${bytes} bytes, over the 8 MB limit`)
    });
  const ended = (code, how) => {
    log.write(`the adapter ${how}, after ${errors} bytes on stderr`);
    if (adapter !== child)
      return;
    adapter = null;
    if (!finishing)
      exitSeq = push({ ch: "exit", code });
  };
  child.on("error", (error) => {
    if (child.pid === undefined)
      ended(127, `didn't start: ${error.message}`);
  });
  child.on("exit", (code, signal) => ended(code, `exited ${code ?? signal}`));
}
function stopAdapter() {
  const child = adapter;
  adapter = null;
  if (!child || child.pid === undefined || child.exitCode !== null || child.signalCode !== null)
    return Promise.resolve();
  return new Promise((done) => {
    const kill = setTimeout(() => child.kill("SIGKILL"), KILL_AFTER);
    child.once("exit", () => {
      clearTimeout(kill);
      done();
    });
    child.kill("SIGTERM");
  });
}
function openShim(socket, server) {
  if (shims.size >= MAX_SHIMS) {
    log.write(`refused a tool channel: ${shims.size} are open`);
    socket.destroy();
    return null;
  }
  shimCount += 1;
  const id = `${instance.slice(0, 8)}-${shimCount}`;
  shims.set(id, socket);
  log.write(`a tool channel ${id} opened for ${server.slice(0, 40)}`);
  push({ ch: "mcp-open", id, server });
  socket.on("close", () => {
    if (!shims.delete(id))
      return;
    log.write(`the tool channel ${id} closed`);
    push({ ch: "mcp-close", id });
  });
  return id;
}
function fromShim(id, line) {
  if (!shims.has(id))
    return;
  if (Buffer.byteLength(encoded({ ch: "mcp", seq: ring.next, id, line })) > MAX_LINE) {
    log.write(`dropped a tool line of ${line.length} bytes, over the 8 MB limit`);
    return;
  }
  push({ ch: "mcp", id, line });
}
function closeShims() {
  const open = [...shims.values()];
  shims.clear();
  for (const socket of open)
    socket.destroy();
}
async function finish(why) {
  if (finishing)
    return;
  finishing = true;
  log.write(`ending: ${why}`);
  closeShims();
  liveness?.stop();
  clearTimeout(idle);
  server.close();
  carrier?.destroy();
  rmSync(socketPath, { force: true });
  await stopAdapter();
  process.exit(0);
}
function waitIdle() {
  clearTimeout(idle);
  idle = setTimeout(() => void finish(`no carrier for ${idleMinutes} minutes`), idleMinutes * 60000);
}
async function attach(socket, hello) {
  const old = carrier;
  carrier = socket;
  old?.destroy();
  clearTimeout(idle);
  if (gen !== null && hello.gen !== gen) {
    log.write("a new carrier generation; restarting the adapter");
    closeShims();
    await stopAdapter();
    ring.clear();
    got = 0;
    exitSeq = null;
    startAdapter();
  }
  gen = hello.gen;
  if (carrier !== socket)
    return;
  ring.ack(hello.from);
  const replay = ring.from(hello.from);
  log.write(`a carrier attached from ${hello.from}; replaying ${replay.frames.length}${replay.gap ? ", after a gap" : ""}`);
  greeted = socket;
  send(socket, encoded({ ch: "hello", holder: instance, gen, got, first: replay.first }));
  if (replay.gap)
    send(socket, encoded({ ch: "gap", first: replay.first }));
  for (const text of replay.frames)
    send(socket, text);
  liveness?.stop();
  liveness = new Liveness({
    silentAfter: CARRIER_SILENT_AFTER,
    lateBy: Number.POSITIVE_INFINITY,
    replace: (why) => {
      log.write(`dropping the carrier: ${why}`);
      socket.destroy();
    }
  });
  liveness.start();
}
function fromCarrier(socket, frame) {
  liveness?.heard();
  if (frame.ch === "acp" || frame.ch === "mcp" || frame.ch === "mcp-close") {
    if (frame.n === undefined || frame.n < got)
      return;
    if (frame.n > got)
      log.write(`carrier frames ${got} to ${frame.n - 1} never came`);
    got = frame.n + 1;
    toLocal(frame);
    return;
  }
  if (frame.ch === "ping") {
    send(socket, encoded({ ch: "pong", t: frame.t, got }));
    return;
  }
  if (frame.ch === "ack") {
    ring.ack(frame.seq);
    if (exitSeq !== null && frame.seq > exitSeq)
      finish("the adapter exited and the carrier has its exit");
    return;
  }
  if (frame.ch === "stop") {
    send(socket, encoded({ ch: "stopped" }));
    finish("the carrier asked");
  }
}
function toLocal(frame) {
  if (frame.ch === "acp") {
    const m = message(frame.line);
    if (m && typeof m.method === "string")
      log.write(`to the adapter: ${summary(m, frame.line.length)}`);
    adapter?.stdin?.write(`${frame.line}
`);
    return;
  }
  if (frame.ch !== "mcp" && frame.ch !== "mcp-close")
    return;
  const shim = shims.get(frame.id);
  if (!shim)
    return;
  if (frame.ch === "mcp") {
    send(shim, frame.line);
    return;
  }
  shims.delete(frame.id);
  log.write(`the carrier closed the tool channel ${frame.id}`);
  shim.end();
}
function serve(socket) {
  socket.on("error", () => {});
  let attached = false;
  let shim = null;
  const unheard = setTimeout(() => socket.destroy(), HELLO_WITHIN);
  eachLine(socket, MAX_LINE, {
    line: (line) => {
      if (shim !== null)
        return fromShim(shim, line);
      const frame = parsed(line, (why) => log.write(why));
      if (!frame)
        return;
      if (!attached) {
        clearTimeout(unheard);
        if (frame.ch !== "hello" || frame.role === undefined || frame.key !== key)
          return void socket.destroy();
        if (frame.role === "mcp") {
          attached = true;
          shim = openShim(socket, frame.server);
          return;
        }
        if (frame.role !== "carrier")
          return void socket.destroy();
        attached = true;
        attach(socket, frame);
        return;
      }
      if (carrier === socket && greeted === socket)
        fromCarrier(socket, frame);
    },
    oversize: (bytes) => log.write(`refused a carrier line of ${bytes} bytes, over the 8 MB limit`)
  });
  socket.on("close", () => {
    clearTimeout(unheard);
    if (carrier !== socket)
      return;
    carrier = null;
    liveness?.stop();
    log.write("the carrier went away");
    if (!finishing)
      waitIdle();
  });
}
function answered(path) {
  return new Promise((done) => {
    const probe = connect(path);
    probe.on("connect", () => {
      probe.destroy();
      done(true);
    });
    probe.on("error", () => done(false));
  });
}
mkdirSync2(sessions, { recursive: true });
process.chdir(sessions);
if (existsSync(socketPath)) {
  if (await answered(socketPath)) {
    log.write("another holder already holds this key");
    process.exit(0);
  }
  rmSync(socketPath, { force: true });
}
var server = createServer(serve);
server.on("error", (error) => {
  log.write(`can't listen: ${error.message}`);
  process.exit(1);
});
server.listen(socketPath, () => {
  log.write(`holding ${key}, idle limit ${idleMinutes} minutes`);
  startAdapter();
  waitIdle();
});
process.on("SIGTERM", () => void finish("asked to stop"));
process.on("SIGHUP", () => {});
