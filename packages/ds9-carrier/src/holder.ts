import { type ChildProcess, spawn } from "node:child_process"
import { randomBytes } from "node:crypto"
import { existsSync, mkdirSync, rmSync } from "node:fs"
import { connect, createServer, type Socket } from "node:net"
import { homedir } from "node:os"
import { parseArgs } from "node:util"
import { message, summary } from "./acp.ts"
import { type CarrierHello, encoded, type Frame, MAX_LINE, parsed } from "./frames.ts"
import { eachLine } from "./lines.ts"
import { Liveness } from "./liveness.ts"
import { Log } from "./log.ts"
import { holderLogIn, KEY, sessionsIn, socketName } from "./places.ts"
import { Ring } from "./ring.ts"

const CARRIER_SILENT_AFTER = 45_000
const HELLO_WITHIN = 10_000
const KILL_AFTER = 3_000
const WRITE_CAP = 16 * 1024 * 1024

const { values, positionals } = parseArgs({
  options: { idle: { type: "string", default: "30" } },
  allowPositionals: true,
})
const [key = "", ...adapterArgv] = positionals
const idleMinutes = Number(values.idle)
if (!KEY.test(key) || adapterArgv.length === 0 || !(idleMinutes > 0)) {
  process.stderr.write("usage: holder <key> --idle <minutes> -- <adapter argv>\n")
  process.exit(64)
}

const home = homedir()
const workdir = process.cwd()
const sessions = sessionsIn(home)
const socketPath = socketName(key)
const log = new Log(holderLogIn(home, key))
const ring = new Ring()
const instance = randomBytes(8).toString("hex")

let got = 0
let gen: string | null = null
let carrier: Socket | null = null
let greeted: Socket | null = null
let liveness: Liveness | null = null
let idle: ReturnType<typeof setTimeout> | undefined
let adapter: ChildProcess | null = null
let exitSeq: number | null = null
let finishing = false

function send(socket: Socket, text: string): void {
  if (socket.destroyed) return
  if (socket.writableLength > WRITE_CAP) {
    log.write(`the carrier isn't reading, ${socket.writableLength} bytes waiting; dropping it`)
    socket.destroy()
    return
  }
  socket.write(`${text}\n`)
}

function push(frame: Parameters<typeof encoded>[0] & { ch: "acp" | "exit" }): number {
  const text = ring.add((seq) => encoded({ ...frame, seq }))
  if (carrier) send(carrier, text)
  return ring.next - 1
}

function startAdapter(): void {
  const [command = "", ...args] = adapterArgv
  const child = spawn(command, args, { cwd: workdir, stdio: ["pipe", "pipe", "pipe"] })
  adapter = child
  let errors = 0
  log.write(`started the adapter, pid ${child.pid ?? "none"}`)
  child.stdin?.on("error", () => {})
  child.stderr?.on("data", (chunk: Buffer) => {
    errors += chunk.length
  })
  if (child.stdout)
    eachLine(child.stdout, MAX_LINE, {
      line: (line) => {
        if (adapter === child) push({ ch: "acp", line })
      },
      oversize: (bytes) => log.write(`dropped an adapter line of ${bytes} bytes, over the 8 MB limit`),
    })
  const ended = (code: number | null, how: string): void => {
    log.write(`the adapter ${how}, after ${errors} bytes on stderr`)
    if (adapter !== child) return
    adapter = null
    if (!finishing) exitSeq = push({ ch: "exit", code })
  }
  child.on("error", (error) => {
    if (child.pid === undefined) ended(127, `didn't start: ${error.message}`)
  })
  child.on("exit", (code, signal) => ended(code, `exited ${code ?? signal}`))
}

function stopAdapter(): Promise<void> {
  const child = adapter
  adapter = null
  if (!child || child.pid === undefined || child.exitCode !== null || child.signalCode !== null)
    return Promise.resolve()
  return new Promise((done) => {
    const kill = setTimeout(() => child.kill("SIGKILL"), KILL_AFTER)
    child.once("exit", () => {
      clearTimeout(kill)
      done()
    })
    child.kill("SIGTERM")
  })
}

async function finish(why: string): Promise<void> {
  if (finishing) return
  finishing = true
  log.write(`ending: ${why}`)
  liveness?.stop()
  clearTimeout(idle)
  server.close()
  carrier?.destroy()
  rmSync(socketPath, { force: true })
  await stopAdapter()
  process.exit(0)
}

function waitIdle(): void {
  clearTimeout(idle)
  idle = setTimeout(() => void finish(`no carrier for ${idleMinutes} minutes`), idleMinutes * 60_000)
}

async function attach(socket: Socket, hello: CarrierHello): Promise<void> {
  const old = carrier
  carrier = socket
  old?.destroy()
  clearTimeout(idle)
  if (gen !== null && hello.gen !== gen) {
    log.write("a new carrier generation; restarting the adapter")
    await stopAdapter()
    ring.clear()
    got = 0
    exitSeq = null
    startAdapter()
  }
  gen = hello.gen
  if (carrier !== socket) return
  ring.ack(hello.from)
  const replay = ring.from(hello.from)
  log.write(
    `a carrier attached from ${hello.from}; replaying ${replay.frames.length}${replay.gap ? ", after a gap" : ""}`,
  )
  greeted = socket
  send(socket, encoded({ ch: "hello", holder: instance, gen, got, first: replay.first }))
  if (replay.gap) send(socket, encoded({ ch: "gap", first: replay.first }))
  for (const text of replay.frames) send(socket, text)
  liveness?.stop()
  liveness = new Liveness({
    silentAfter: CARRIER_SILENT_AFTER,
    lateBy: Number.POSITIVE_INFINITY,
    replace: (why) => {
      log.write(`dropping the carrier: ${why}`)
      socket.destroy()
    },
  })
  liveness.start()
}

function fromCarrier(socket: Socket, frame: Frame): void {
  liveness?.heard()
  if (frame.ch === "acp") {
    if (frame.n === undefined || frame.n < got) return
    if (frame.n > got) log.write(`carrier frames ${got} to ${frame.n - 1} never came`)
    got = frame.n + 1
    const m = message(frame.line)
    if (m && typeof m.method === "string") log.write(`to the adapter: ${summary(m, frame.line.length)}`)
    adapter?.stdin?.write(`${frame.line}\n`)
    return
  }
  if (frame.ch === "ping") {
    send(socket, encoded({ ch: "pong", t: frame.t, got }))
    return
  }
  if (frame.ch === "ack") {
    ring.ack(frame.seq)
    if (exitSeq !== null && frame.seq > exitSeq) void finish("the adapter exited and the carrier has its exit")
    return
  }
  if (frame.ch === "stop") {
    send(socket, encoded({ ch: "stopped" }))
    void finish("the carrier asked")
  }
}

function serve(socket: Socket): void {
  socket.on("error", () => {})
  let attached = false
  const unheard = setTimeout(() => socket.destroy(), HELLO_WITHIN)
  eachLine(socket, MAX_LINE, {
    line: (line) => {
      const frame = parsed(line, (why) => log.write(why))
      if (!frame) return
      if (!attached) {
        clearTimeout(unheard)
        if (frame.ch !== "hello" || frame.role !== "carrier" || frame.key !== key) return void socket.destroy()
        attached = true
        void attach(socket, frame)
        return
      }
      if (carrier === socket && greeted === socket) fromCarrier(socket, frame)
    },
    oversize: (bytes) => log.write(`refused a carrier line of ${bytes} bytes, over the 8 MB limit`),
  })
  socket.on("close", () => {
    clearTimeout(unheard)
    if (carrier !== socket) return
    carrier = null
    liveness?.stop()
    log.write("the carrier went away")
    if (!finishing) waitIdle()
  })
}

function answered(path: string): Promise<boolean> {
  return new Promise((done) => {
    const probe = connect(path)
    probe.on("connect", () => {
      probe.destroy()
      done(true)
    })
    probe.on("error", () => done(false))
  })
}

mkdirSync(sessions, { recursive: true })
process.chdir(sessions)
if (existsSync(socketPath)) {
  if (await answered(socketPath)) {
    log.write("another holder already holds this key")
    process.exit(0)
  }
  rmSync(socketPath, { force: true })
}

const server = createServer(serve)
server.on("error", (error) => {
  log.write(`can't listen: ${error.message}`)
  process.exit(1)
})
server.listen(socketPath, () => {
  log.write(`holding ${key}, idle limit ${idleMinutes} minutes`)
  startAdapter()
  waitIdle()
})
process.on("SIGTERM", () => void finish("asked to stop"))
process.on("SIGHUP", () => {})
