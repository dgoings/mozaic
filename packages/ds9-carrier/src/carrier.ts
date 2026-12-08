import { type ChildProcessWithoutNullStreams, spawn } from "node:child_process"
import { createHash, randomBytes } from "node:crypto"
import { readFileSync } from "node:fs"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"
import { parseArgs } from "node:util"
import { errorReply, forSandbox, idKey, isReply, isRequest, message, summary } from "./acp.ts"
import { encoded, type Frame, MAX_LINE, parsed } from "./frames.ts"
import { eachLine } from "./lines.ts"
import { Liveness, SILENT_AFTER } from "./liveness.ts"
import { Log } from "./log.ts"
import { linkIn, NO_HOLDER, sandboxLink } from "./places.ts"
import { Ring } from "./ring.ts"
import { cloudFlag, listedSide, outside, run, type Side, savedSide, sideFlag, uploadScript } from "./sandbox.ts"

const FIRST_BACKOFF = 500
const LAST_BACKOFF = 10_000
const ACK_EVERY = 200
const WRITE_CAP = 16 * 1024 * 1024
const STDERR_TAIL = 4096
const LINK_FILES = ["holder.mjs", "attach.mjs"] as const

const { values, positionals } = parseArgs({
  options: {
    box: { type: "string" },
    state: { type: "string" },
    logs: { type: "string" },
    sbx: { type: "string", default: "sbx" },
    ds9: { type: "string", default: "ds9" },
    idle: { type: "string", default: "30" },
    "silent-after": { type: "string" },
  },
  allowPositionals: true,
})
const box = values.box ?? ""
const silentAfter = values["silent-after"] ? Number(values["silent-after"]) * 1000 : SILENT_AFTER
if (!box || !values.state || !values.logs || positionals.length === 0 || !(silentAfter > 0)) {
  process.stderr.write(
    "usage: carrier --box <box> --state <dir> --logs <dir> --sbx <cmd> --ds9 <cmd> --idle <minutes> -- <adapter argv>\n",
  )
  process.exit(64)
}
const state = values.state
const adapterArgv = positionals
const terminal = process.env.MOZAIC_TERMINAL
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

const ring = new Ring()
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

const lost = `Some of Claude's output was lost while the link to ${box} was down. Its work in the sandbox is kept.`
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

function sendAck(): void {
  if (received === acked || !linked) return
  acked = received
  control({ ch: "ack", seq: received })
}

function fromMozaic(line: string): void {
  const m = message(line)
  let text = line
  if (m && forSandbox(m)) text = JSON.stringify(m)
  if (m && isRequest(m)) log.write(`from Mozaic: ${summary(m, text.length)}`)
  const bytes = Buffer.byteLength(encoded({ ch: "acp", n: ring.next, line: text }))
  if (bytes > MAX_LINE) {
    log.write(`refused a message of ${bytes} bytes, over the 8 MB limit`)
    if (m && isRequest(m)) toMozaic(errorReply(m.id, `That message is too large to send to ${box}.`))
    return
  }
  if (m && isRequest(m) && m.method === "session/prompt") {
    if (!linked && ring.full()) {
      log.write(`refused a prompt: the link is down and ${ring.size} frames wait`)
      toMozaic(errorReply(m.id, tooFull))
      return
    }
    prompts.add(idKey(m.id))
  }
  const before = ring.dropped
  const frame = ring.add((n) => encoded({ ch: "acp", n, line: text }))
  if (ring.dropped > before) log.write(`dropped ${ring.dropped - before} unsent frames to stay within the buffer`)
  if (linked) write(frame)
}

function fromHolderAcp(seq: number | undefined, line: string): void {
  if (seq === undefined || seq < received) return
  if (seq > received) {
    log.write(`holder frames ${received} to ${seq - 1} never came`)
    failPrompts()
  }
  received = seq + 1
  if (received - acked >= ACK_EVERY) sendAck()
  const m = message(line)
  if (m && isReply(m)) {
    const id = idKey(m.id)
    if (answeredHere.delete(id)) {
      log.write(`dropped the adapter's late ${summary(m, line.length)}`)
      return
    }
    prompts.delete(id)
  }
  if (m && (isRequest(m) || isReply(m))) log.write(`to Mozaic: ${summary(m, line.length)}`)
  toMozaic(line)
}

function failPrompts(): void {
  for (const id of prompts) {
    toMozaic(errorReply(JSON.parse(id), lost))
    answeredHere.add(id)
  }
  if (prompts.size > 0) log.write(`answered ${prompts.size} prompt(s) with an error after a gap`)
  prompts.clear()
}

function fromHolder(frame: Frame): void {
  liveness?.heard()
  if (frame.ch === "hello" && frame.role === undefined) {
    linked = true
    backoff = FIRST_BACKOFF
    ring.ack(frame.got)
    const replay = ring.from(frame.got)
    if (replay.gap) log.write(`the holder never got frames ${frame.got} to ${replay.first - 1}`)
    log.write(`attached; replaying ${replay.frames.length}, the holder keeps from ${frame.first}`)
    for (const text of replay.frames) write(text)
    return
  }
  if (!linked) return
  if (frame.ch === "acp") {
    fromHolderAcp(frame.seq, frame.line)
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
  if (frame.ch === "exit") {
    if (frame.seq !== undefined && frame.seq >= received) received = frame.seq + 1
    log.write(`the adapter exited ${frame.code}`)
    sendAck()
    end(frame.code ?? 1)
  }
}

function replace(why: string): void {
  const old = child
  if (!old) return
  log.write(`replacing the link: ${why}`)
  old.kill("SIGTERM")
  setTimeout(() => old.kill("SIGKILL"), 3000).unref()
}

async function sideOf(): Promise<Side | null> {
  const saved = savedSide(state, box)
  if (saved) return saved
  const listed = await run(values.ds9 ?? "ds9", ["ls", "--json"])
  return listedSide(listed.stdout, box)
}

async function startHolder(side: Side): Promise<void> {
  const script = uploadScript(linkIn("$HOME", hash), linkFiles, hash)
  const prepared = await run(values.sbx ?? "sbx", [...cloudFlag(side), "exec", "-i", box, "sh", "-s"], script)
  if (prepared.code !== 0) {
    log.write(`couldn't put the link files in ${box}: exit ${prepared.code}`)
    return
  }
  const holder = ["node", `${link}/holder.mjs`, key, "--idle", values.idle ?? "30", "--", ...adapterArgv]
  const started = await run(values.ds9 ?? "ds9", ["exec", box, sideFlag(side), "--detach", "--json", "--", ...holder])
  log.write(
    started.code === 0 ? `started a holder in ${box}` : `couldn't start a holder in ${box}: exit ${started.code}`,
  )
}

function again(): void {
  if (ending) return
  clearTimeout(retry)
  retry = setTimeout(() => void connect(), backoff)
  backoff = Math.min(backoff * 2, LAST_BACKOFF)
}

async function connect(): Promise<void> {
  if (ending || child) return
  const side = await sideOf()
  if (ending) return
  if (!side) {
    log.write(`can't tell where ${box} is`)
    return again()
  }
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
  if (ending) return
  log.write(`the link to ${box} closed (exit ${code})${wasLinked ? "" : " before a holder answered"}`)
  if (!wasLinked && (code === NO_HOLDER || /Cannot find module/.test(errors))) await startHolder(side)
  again()
}

function end(code: number): void {
  if (ending) return
  ending = true
  clearTimeout(retry)
  liveness?.stop()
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
process.on("exit", () => child?.kill("SIGTERM"))
log.write(`starting for ${box}, link ${hash}, generation ${gen}`)
void connect()
