import { type ChildProcessWithoutNullStreams, spawn } from "node:child_process"
import { createHash, randomBytes } from "node:crypto"
import { readFileSync } from "node:fs"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"
import { parseArgs } from "node:util"
import { errorReply, forSandbox, idKey, isReply, isRequest, type Message, message, summary } from "./acp.ts"
import { bringBack } from "./bringback.ts"
import { isCardId, namesCard } from "./cards.ts"
import { encoded, type Frame, MAX_LINE, parsed } from "./frames.ts"
import { ensureRuntime, type Install, installOnce } from "./install.ts"
import { isJobMode, job } from "./job.ts"
import { eachLine } from "./lines.ts"
import { Liveness, SILENT_AFTER } from "./liveness.ts"
import { Log } from "./log.ts"
import { MCP_HOLD, MCP_IDLE, Reach, type ToSandbox } from "./mcp.ts"
import { linkIn, NO_HOLDER, sandboxLink } from "./places.ts"
import { FREE_READS, freeReads } from "./policy.ts"
import {
  CALL_LIMIT,
  canResume,
  cutTurn,
  movedTurn,
  RESTING,
  RESTING_POLL,
  remember,
  Session,
  START_GRACE,
  timeLimit,
  waitsFrom,
} from "./rehome.ts"
import { RING_BYTES, RING_FRAMES, Ring } from "./ring.ts"
import { ADAPTER_COMMAND, adapterArgv, pinsHash, type RuntimeFiles, type Source } from "./runtime.ts"
import {
  cloudFlag,
  listedBox,
  listedSide,
  outside,
  run,
  type Side,
  savedNetwork,
  savedSide,
  savedState,
  sideFlag,
  uploadScript,
  writeStatus,
} from "./sandbox.ts"

const FIRST_BACKOFF = 500
const LAST_BACKOFF = 10_000
const ACK_EVERY = 200
const WRITE_CAP = 16 * 1024 * 1024
const STDERR_TAIL = 4096
const LINK_FILES = ["holder.mjs", "attach.mjs"] as const
const OWN = "mozaic-ds9-rehome-"
const CLOSE_WITHIN = 1_500
const MAX_WAITING = 4096
const RUNTIME_POLL = 1000

class Blocked extends Error {}

const mode = process.argv[2]
const bundle = fileURLToPath(import.meta.url)
if (isJobMode(mode)) process.exit(await job(mode, process.argv.slice(3), bundle))
if (mode === "runtime") process.exit(await installOnce(process.argv.slice(3), dirname(bundle)))
if (mode === "bring-back") process.exit(await bringBack(process.argv.slice(3)))

const { values, positionals } = parseArgs({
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
    "runtime-poll": { type: "string" },
  },
  allowPositionals: true,
})
const box = values.box ?? ""
const silentAfter = values["silent-after"] ? Number(values["silent-after"]) * 1000 : SILENT_AFTER
const seconds = (text: string | undefined, fallback: number): number => {
  const value = Number(text) * 1000
  return text && value > 0 ? value : fallback
}
if (!box || !values.state || !values.logs || positionals.length === 0 || !(silentAfter > 0)) {
  process.stderr.write(
    "usage: carrier --box <box> --state <dir> --logs <dir> --sbx <cmd> --ds9 <cmd> --idle <minutes> --reads <tools> --acts <0|1> -- <adapter argv>\n",
  )
  process.exit(64)
}
if (values.runtime && positionals[0] !== ADAPTER_COMMAND) {
  process.stderr.write(`with --runtime the adapter argv starts with ${ADAPTER_COMMAND}\n`)
  process.exit(64)
}
const state = values.state
const waits = waitsFrom(values["rehome-waits"])
const ds9 = values.ds9 ?? "ds9"
const adapterWords = positionals
const terminal = process.env.MOZAIC_STREAM ?? process.env.MOZAIC_TERMINAL
const key = terminal ? createHash("sha256").update(terminal).digest("hex").slice(0, 16) : randomBytes(8).toString("hex")
const gen = randomBytes(8).toString("hex")
const log = new Log(join(values.logs, `${key}.log`))

const here = dirname(fileURLToPath(import.meta.url))
const linkFiles = Object.fromEntries(LINK_FILES.map((name) => [name, readFileSync(join(here, name), "utf8")]))
const hash = createHash("sha256")
  .update(LINK_FILES.map((name) => linkFiles[name]).join("\0"))
  .digest("hex")
  .slice(0, 16)
const link = sandboxLink(hash)
const runtimeFiles: RuntimeFiles | null = values.runtime
  ? {
      packageJson: readFileSync(join(here, "runtime", "package.json"), "utf8"),
      lockfile: readFileSync(join(here, "runtime", "package-lock.json"), "utf8"),
    }
  : null
const runtimeHash = runtimeFiles ? pinsHash(runtimeFiles) : ""
const runtimeSource: Source = {
  nodeUrl: values["runtime-node-url"],
  nodeSha256: values["runtime-node-sha256"],
  registry: values["runtime-registry"],
}

const ring = new Ring()
let sideNow: Side | null = null
const reach = new Reach(link, key, {
  free: freeReads(values.reads),
  acts: values.acts === "1",
  own: terminal ?? null,
  send: toShim,
  toMozaic,
  log: (text) => log.write(text),
  sessionId: () => session.sessionId,
  place: () => ({ box, side: sideNow, network: savedNetwork(state, box) }),
  idleMs: seconds(values["mcp-idle"], MCP_IDLE),
  holdMs: seconds(values["mcp-hold"], MCP_HOLD),
})
const prompts = new Set<string>()
const answeredHere = new Set<string>()
let child: ChildProcessWithoutNullStreams | null = null
let linked = false
let liveness: Liveness | null = null
let received = 0
let acked = 0
let backoff = FIRST_BACKOFF
let retry: ReturnType<typeof setTimeout> | undefined
let ending = false
const session = new Session()
let holderId: string | null = null
let lostHolder = false
let handshaking = false
let held: string[] = []
let heldBytes = 0
let loading = false
let dropped = 0
const calls = new Map<string, { done: (m: Message) => void; fail: (error: Error) => void }>()
let callCount = 0
let failures = 0
let holderStarted: number | null = null
let sideNext: Side | null = null
let resting: string | null = null
let holderSide: Side | null = null
const unsent = new Set<string>()
let closing: (() => void) | null = null
let lostAt: number | null = null
let parked: string | null = null
const waiting = new Set<string>()

const lost = `Some of Claude's output was lost while the link to ${box} was down. Its work in the sandbox is kept.`
const atLimit = (): boolean => savedState(state, box) === "stopped" && savedSide(state, box) === "cloud"
const toWait = (): boolean => RESTING.has(savedState(state, box) ?? "") || atLimit()
const cutFor = (side: Side | null): string =>
  holderSide && side && side !== holderSide ? movedTurn(box, side) : cutTurn(box)
const tooFull = `${box} can't take a new prompt while its link is down and Mozaic's messages to it fill the buffer. Try again once it's back.`

function toMozaic(line: string): void {
  process.stdout.write(`${line}\n`)
}

function write(text: string): void {
  const to = child
  if (!to || to.stdin.destroyed) return
  if (to.stdin.writableLength > WRITE_CAP) {
    replace("the link isn't taking what's written to it")
    return
  }
  to.stdin.write(`${text}\n`)
}

function control(frame: Parameters<typeof encoded>[0]): void {
  write(encoded(frame))
}

function sendFrame(frame: { ch: "acp"; line: string } | ToSandbox): void {
  const before = ring.dropped
  const text = ring.add((n) => encoded({ ...frame, n }))
  if (ring.dropped > before) log.write(`dropped ${ring.dropped - before} unsent frames to stay within the buffer`)
  if (linked) write(text)
}

function send(text: string): void {
  sendFrame({ ch: "acp", line: text })
}

function toShim(frame: ToSandbox): boolean {
  if (Buffer.byteLength(encoded({ ...frame, n: ring.next })) > MAX_LINE) return false
  sendFrame(frame)
  return true
}

const heldFull = (): boolean => held.length >= RING_FRAMES || heldBytes >= RING_BYTES

function hold(lines: string[]): void {
  held = lines
  heldBytes = lines.reduce((sum, text) => sum + Buffer.byteLength(text), 0)
}

function sendAck(): void {
  if (received === acked || !linked) return
  acked = received
  control({ ch: "ack", seq: received })
}

function fromMozaic(line: string): void {
  const m = message(line)
  if (m && isReply(m) && isCardId(m.id)) {
    reach.answered(m)
    return
  }
  let text = line
  if (m && forSandbox(m, (given) => reach.rewrite(given))) text = JSON.stringify(m)
  if (m && isRequest(m)) log.write(`from Mozaic: ${summary(m, text.length)}`)
  if (m && isRequest(m) && m.method === "session/close") {
    close(m.id)
    return
  }
  if (m && session.isOldAsk(m)) {
    log.write(`dropped Mozaic's ${summary(m, text.length)} to an adapter that's gone`)
    return
  }
  const bytes = Buffer.byteLength(encoded({ ch: "acp", n: ring.next, line: text }))
  if (bytes > MAX_LINE) {
    log.write(`refused a message of ${bytes} bytes, over the 8 MB limit`)
    if (m && isRequest(m)) toMozaic(errorReply(m.id, `That message is too large to send to ${box}.`))
    return
  }
  if (m) session.fromMozaic(m)
  if (m && isRequest(m) && m.method === "session/prompt" && !linked && !handshaking && atLimit()) {
    log.write("refused a prompt: the box stopped at its time limit")
    toMozaic(errorReply(m.id, timeLimit(box)))
    return
  }
  if (parked && m && isRequest(m) && m.method === "session/prompt") unpark()
  if (m && isRequest(m) && m.method === "session/prompt") {
    if (handshaking ? heldFull() : !linked && ring.full()) {
      log.write(`refused a prompt: the link is down and ${ring.size} frames wait`)
      toMozaic(errorReply(m.id, tooFull))
      return
    }
    prompts.add(idKey(m.id))
    if (!linked || handshaking) unsent.add(idKey(m.id))
  }
  if (m && isRequest(m)) remember(waiting, idKey(m.id), MAX_WAITING)
  if (!handshaking) {
    send(text)
    return
  }
  if (heldFull()) {
    log.write(`dropped ${summary(m, text.length)}: the buffer is full while the conversation resumes`)
    return
  }
  held.push(text)
  heldBytes += Buffer.byteLength(text)
}

function accepted(seq: number | undefined): boolean {
  if (seq === undefined || seq < received) return false
  if (seq > received) {
    log.write(`holder frames ${received} to ${seq - 1} never came`)
    failPrompts()
  }
  received = seq + 1
  if (received - acked >= ACK_EVERY) sendAck()
  return true
}

function fromHolderAcp(line: string): void {
  const m = message(line)
  if (m && namesCard(m)) {
    log.write(`dropped the sandbox's ${summary(m, line.length)}: that id is the carrier's own`)
    return
  }
  if (m && isReply(m)) {
    const id = idKey(m.id)
    const call = calls.get(id)
    if (call) {
      calls.delete(id)
      call.done(m)
      return
    }
    waiting.delete(id)
    if (answeredHere.delete(id)) {
      log.write(`dropped the adapter's late ${summary(m, line.length)}`)
      return
    }
    prompts.delete(id)
    unsent.delete(id)
  }
  if (loading && m?.method === "session/update") {
    dropped += 1
    return
  }
  const text = m && session.fromAdapter(m) ? JSON.stringify(m) : line
  if (session.sessionId) reach.sessionKnown()
  if (m && (isRequest(m) || isReply(m))) log.write(`to Mozaic: ${summary(m, text.length)}`)
  toMozaic(text)
}

function failPrompts(why = lost, after = "a gap", keepUnsent = false): void {
  let count = 0
  for (const id of prompts) {
    if (keepUnsent && unsent.has(id)) continue
    toMozaic(errorReply(JSON.parse(id), why))
    answeredHere.add(id)
    waiting.delete(id)
    prompts.delete(id)
    unsent.delete(id)
    count += 1
  }
  if (count > 0) log.write(`answered ${count} prompt(s) with an error after ${after}`)
}

function noteHolderLost(why: string): void {
  if (holderId === null || lostHolder) return
  lostHolder = true
  lostAt = ring.next
  reach.stop()
  log.write(`the holder in ${box} is gone`)
  failPrompts(why, "losing the holder", true)
}

function call(method: string, params: Record<string, unknown>): Promise<Message> {
  callCount += 1
  const id = `${OWN}${callCount}`
  const key = idKey(id)
  return new Promise((done, fail) => {
    const limit = setTimeout(() => {
      calls.delete(key)
      fail(new Error(`its agent didn't answer ${method}`))
    }, CALL_LIMIT)
    const settle =
      <T>(then: (value: T) => void) =>
      (value: T): void => {
        clearTimeout(limit)
        then(value)
      }
    calls.set(key, { done: settle(done), fail: settle(fail) })
    const text = JSON.stringify({ jsonrpc: "2.0", id, method, params })
    log.write(`rehoming: ${summary(message(text), text.length)}`)
    send(text)
  })
}

function dropCalls(): void {
  const pending = [...calls.values()]
  calls.clear()
  for (const pendingCall of pending) pendingCall.fail(new Error("replaced"))
}

function stillQueued(): string[] {
  const lines: string[] = []
  const since = lostAt ?? ring.next
  for (const text of ring.from(ring.first).frames) {
    const frame = parsed(text)
    if (frame?.ch !== "acp") continue
    const m = message(frame.line)
    const before = (frame.n ?? 0) < since
    if (before && !(m && isRequest(m) && waiting.has(idKey(m.id)))) continue
    if (m && isRequest(m) && typeof m.id === "string" && m.id.startsWith(OWN)) continue
    if (m && isRequest(m) && m.method === "session/prompt" && !prompts.has(idKey(m.id))) continue
    if (m && session.isOldAsk(m)) continue
    lines.push(frame.line)
  }
  return lines
}

function rehomed(token: string): void {
  log.write(`a new holder in ${box}; resuming the conversation`)
  received = 0
  acked = 0
  if (!lostHolder) failPrompts(cutFor(sideNow), "losing the holder", true)
  lostHolder = false
  session.retire()
  reach.stop()
  answeredHere.clear()
  dropCalls()
  hold([...stillQueued(), ...held])
  lostAt = null
  ring.clear()
  handshaking = true
  void handshake(token)
}

async function handshake(token: string): Promise<void> {
  try {
    if (session.initialize) {
      const initialized = await call("initialize", session.initialize)
      if (initialized.error !== undefined) throw new Error("its agent didn't start")
      if (session.sessionId) await resume(initialized)
    }
    if (holderId !== token || ending) return
    handshaking = false
    const lines = held
    held = []
    heldBytes = 0
    log.write(`resumed the conversation; sending ${lines.length} waiting message(s)`)
    for (const text of lines) send(text)
    unsent.clear()
  } catch (error) {
    if (holderId !== token || ending) return
    loading = false
    giveUp(`Couldn't continue the conversation in ${box}: ${(error as Error).message}.`)
  }
}

function unasked(text: string): boolean {
  const m = message(text)
  return !(m && isRequest(m) && m.method === "session/prompt" && !prompts.has(idKey(m.id)))
}

function park(reason: string): void {
  log.write(`waiting for a prompt to try again: ${reason}`)
  parked = reason
  clearTimeout(retry)
  failPrompts(`${reason} Send another prompt to try again.`, "giving up for now")
  hold(held.filter(unasked))
  if (!linked) return
  lostHolder = true
  lostAt = ring.next
  reach.stop()
  control({ ch: "stop" })
}

function unpark(): void {
  log.write("a prompt came; trying again")
  parked = null
  failures = 0
  holderStarted = null
  backoff = FIRST_BACKOFF
  if (!child) void connect()
}

async function resume(initialized: Message): Promise<void> {
  const how = canResume(initialized)
  const resuming = how ? session.resumeCall(how, reach.shims) : null
  if (!how || !resuming) throw new Error("its agent can't resume a conversation")
  loading = how === "load"
  dropped = 0
  const resumed = await call(resuming.method, resuming.params)
  loading = false
  if (how === "load") log.write(`dropped ${dropped} replayed update(s) while loading`)
  if (resumed.error !== undefined) throw new Error(`its agent couldn't ${how} the conversation`)
  for (const replay of session.replays()) {
    const answered = await call(replay.method, replay.params)
    if (answered.error !== undefined) log.write(`${replay.method} didn't take after rehoming`)
  }
}

function giveUp(reason: string): void {
  if (session.sessionId) {
    park(reason)
    return
  }
  log.write(`giving up: ${reason}`)
  for (const id of waiting) toMozaic(errorReply(JSON.parse(id), reason))
  process.stderr.write(`${reason}\n`)
  end(75)
}

function close(id: unknown): void {
  if (ending || closing) return
  log.write("Mozaic closed the session; stopping the holder")
  let done = false
  const finish = (): void => {
    if (done) return
    done = true
    toMozaic(JSON.stringify({ jsonrpc: "2.0", id, result: {} }))
    end(0)
  }
  if (!linked) {
    finish()
    return
  }
  closing = finish
  setTimeout(finish, CLOSE_WITHIN)
  control({ ch: "stop" })
}

function fromHolder(frame: Frame): void {
  liveness?.heard()
  if (frame.ch === "hello" && frame.role === undefined) {
    const fresh = holderId !== null && frame.holder !== holderId
    holderId = frame.holder
    linked = true
    backoff = FIRST_BACKOFF
    failures = 0
    holderStarted = null
    sideNext = null
    if (fresh) {
      rehomed(frame.holder)
      holderSide = sideNow
      return
    }
    holderSide = sideNow
    unsent.clear()
    ring.ack(frame.got)
    const replay = ring.from(frame.got)
    if (replay.gap) log.write(`the holder never got frames ${frame.got} to ${replay.first - 1}`)
    log.write(`attached; replaying ${replay.frames.length}, the holder keeps from ${frame.first}`)
    for (const text of replay.frames) write(text)
    return
  }
  if (!linked) return
  if (frame.ch === "acp") {
    if (accepted(frame.seq)) fromHolderAcp(frame.line)
    return
  }
  if (frame.ch === "mcp-open" || frame.ch === "mcp" || frame.ch === "mcp-close") {
    if (accepted(frame.seq)) fromTool(frame)
    return
  }
  if (frame.ch === "gap") {
    log.write(`a gap: holder frames ${received} to ${frame.first - 1} were dropped`)
    received = frame.first
    failPrompts()
    return
  }
  if (frame.ch === "pong") {
    ring.ack(frame.got)
    return
  }
  if (frame.ch === "stopped") {
    closing?.()
    return
  }
  if (frame.ch === "exit") {
    if (frame.seq !== undefined && frame.seq >= received) received = frame.seq + 1
    log.write(`the adapter exited ${frame.code}`)
    sendAck()
    end(frame.code ?? 1)
  }
}

function fromTool(frame: Frame): void {
  if (frame.ch === "mcp-open") reach.open(frame.id, frame.server)
  if (frame.ch === "mcp") reach.line(frame.id, frame.line)
  if (frame.ch === "mcp-close") reach.closed(frame.id)
}

function replace(why: string): void {
  const old = child
  if (!old) return
  log.write(`replacing the link: ${why}`)
  old.kill("SIGTERM")
  setTimeout(() => old.kill("SIGKILL"), 3000).unref()
}

async function sideOf(): Promise<Side | null> {
  if (sideNext) return sideNext
  const saved = savedSide(state, box)
  if (saved) return saved
  const listed = await run(ds9, ["ls", "--json"])
  return listedSide(listed.stdout, box)
}

function installing(side: Side): Install | null {
  if (!runtimeFiles) return null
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
    log: (text) => log.write(text),
  }
}

async function adapterFor(side: Side): Promise<string[] | string> {
  const install = installing(side)
  if (!install) return adapterWords
  const ready = await ensureRuntime(install)
  if ("retry" in ready) return ready.retry
  if ("blocked" in ready) throw new Blocked(ready.blocked)
  return adapterArgv(ready.dir, adapterWords.slice(1))
}

const WAIT = "waiting on the state file"

async function startHolder(side: Side): Promise<string | null> {
  const script = uploadScript(linkIn("$HOME", hash), linkFiles, hash)
  const prepared = await run(values.sbx ?? "sbx", [...cloudFlag(side), "exec", "-i", box, "sh", "-s"], script)
  if (prepared.code !== 0) return `couldn't put the link files in ${box} (exit ${prepared.code})`
  const adapter = await adapterFor(side)
  if (ending) return "ending"
  if (typeof adapter === "string") return adapter
  if (toWait()) return WAIT
  const holder = ["node", `${link}/holder.mjs`, key, "--idle", values.idle ?? "30", "--", ...adapter]
  const started = await run(ds9, ["exec", box, sideFlag(side), "--detach", "--json", "--", ...holder])
  if (started.code !== 0) return `couldn't start Claude's holder in ${box} (exit ${started.code})`
  log.write(`started a holder in ${box}`)
  return null
}

function again(): void {
  if (ending || closing || parked) return
  clearTimeout(retry)
  retry = setTimeout(() => void connect(), backoff)
  backoff = Math.min(backoff * 2, LAST_BACKOFF)
}

function failed(reason: string): void {
  if (ending) return
  failures += 1
  log.write(`a rehome failed (${failures} of ${waits.length + 1}): ${reason}`)
  if (failures > waits.length) {
    giveUp(`Lost ${box} and couldn't bring it back: ${reason}.`)
    return
  }
  clearTimeout(retry)
  retry = setTimeout(() => void connect(), waits[failures - 1])
}

async function needHolder(side: Side, stopped: boolean): Promise<void> {
  const limited = stopped && side === "cloud"
  noteHolderLost(limited ? timeLimit(box) : cutFor(side))
  if (limited) {
    holderStarted = null
    return failed(`${box} stopped at its time limit`)
  }
  if (toWait()) return again()
  if (holderStarted !== null) {
    if (!stopped && Date.now() - holderStarted < START_GRACE) return again()
    holderStarted = null
    return failed(`the holder started in ${box} never answered`)
  }
  if (stopped) {
    const started = await run(ds9, ["start", box, sideFlag(side)])
    if (ending) return
    if (started.code !== 0) return failed(`ds9 couldn't start ${box} (exit ${started.code})`)
    log.write(`started ${box}`)
  }
  let why: string | null
  try {
    why = await startHolder(side)
  } catch (error) {
    if (!(error instanceof Blocked)) throw error
    if (ending) return
    return giveUp(error.message)
  }
  if (ending) return
  if (why === WAIT) return again()
  if (why) return failed(why)
  holderStarted = Date.now()
  again()
}

async function connect(): Promise<void> {
  if (ending || closing || child || parked) return
  const said = savedState(state, box) ?? ""
  const limited = atLimit()
  if (RESTING.has(said) || limited) {
    if (resting !== said)
      log.write(limited ? `${box} stopped at its time limit; waiting` : `${box} is moving or unclear; waiting`)
    resting = said
    sideNext = null
    if (limited) failPrompts(timeLimit(box), "the time limit")
    clearTimeout(retry)
    retry = setTimeout(() => void connect(), RESTING_POLL)
    return
  }
  resting = null
  const side = await sideOf()
  if (ending) return
  if (!side) return failed(`can't tell where ${box} is`)
  sideNow = side
  const attach = spawn(
    values.sbx ?? "sbx",
    [...cloudFlag(side), "exec", "-i", box, "node", `${link}/attach.mjs`, key],
    {
      env: outside(),
      stdio: ["pipe", "pipe", "pipe"],
    },
  )
  child = attach
  linked = false
  let errors = ""
  attach.stdin.on("error", () => {})
  attach.stderr.on("data", (chunk: Buffer) => {
    errors = (errors + chunk.toString("utf8")).slice(-STDERR_TAIL)
  })
  eachLine(attach.stdout, MAX_LINE, {
    line: (line) => {
      if (child !== attach) return
      const frame = parsed(line, (why) => log.write(why))
      if (frame) fromHolder(frame)
    },
    oversize: (bytes) => log.write(`refused a holder line of ${bytes} bytes, over the 8 MB limit`),
  })
  control({ ch: "hello", role: "carrier", key, gen, from: received })
  liveness?.stop()
  liveness = new Liveness({
    silentAfter,
    replace,
    ping: () => control({ ch: "ping", t: Date.now() }),
    tick: sendAck,
  })
  liveness.start()
  let gone = false
  const closed = (code: number | null): void => {
    if (gone) return
    gone = true
    void lostLink(attach, code, errors, side)
  }
  attach.on("error", (error) => {
    errors += error.message
    if (attach.pid === undefined) closed(null)
  })
  attach.on("close", closed)
}

async function lostLink(attach: ChildProcessWithoutNullStreams, code: number | null, errors: string, side: Side) {
  if (child !== attach) return
  const wasLinked = linked
  child = null
  linked = false
  liveness?.stop()
  if (ending || closing) return
  log.write(`the link to ${box} closed (exit ${code})${wasLinked ? "" : " before a holder answered"}`)
  if (wasLinked) return again()
  if (code === NO_HOLDER || /Cannot find module/.test(errors)) return needHolder(side, false)
  const row = listedBox((await run(ds9, ["ls", "--json"])).stdout, box)
  if (ending || closing) return
  if (!row) return failed(`ds9 doesn't list ${box}`)
  if (row.where !== side) {
    log.write(`${box} is on the ${row.where} side now`)
    sideNext = row.where
    return again()
  }
  if (row.status === "stopped") return needHolder(side, true)
  again()
}

function end(code: number): void {
  if (ending) return
  ending = true
  if (runtimeFiles) writeStatus(state, box, null)
  clearTimeout(retry)
  liveness?.stop()
  dropCalls()
  reach.stop()
  const last = child
  log.write(`exiting ${code}`)
  setTimeout(() => {
    last?.kill("SIGTERM")
    process.stdout.write("", () => process.exit(code))
  }, 100)
}

eachLine(process.stdin, MAX_LINE, {
  line: fromMozaic,
  oversize: (bytes) => log.write(`refused a line from Mozaic of ${bytes} bytes, over the 8 MB limit`),
  end: () => end(0),
})
process.on("SIGTERM", () => end(0))
process.on("SIGINT", () => end(0))
process.on("exit", () => {
  child?.kill("SIGTERM")
  reach.stop()
})
log.write(`starting for ${box}, link ${hash}, generation ${gen}`)
void connect()
