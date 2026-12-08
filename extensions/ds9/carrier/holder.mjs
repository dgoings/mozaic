import { spawn } from "node:child_process"
import fs from "node:fs"
import net from "node:net"
import readline from "node:readline"

const [name, ...adapter] = process.argv.slice(2)
const dir = `${process.env.HOME}/.mozaic/sessions`
const socketPath = `${dir}/${name}.sock`
const idleMs = Number(process.env.MOZAIC_HOLD_IDLE_MS ?? 30 * 60 * 1000)
fs.mkdirSync(dir, { recursive: true })
fs.rmSync(socketPath, { force: true })
const log = fs.createWriteStream(`${dir}/${name}.log`, { flags: "a" })
const note = (text) => log.write(`${new Date().toISOString()} ${text}\n`)

const out = []
let got = 0
let carrier = null
let idle = null
const shims = new Map()

function push(frame) {
  frame.seq = out.length
  out.push(JSON.stringify(frame))
  if (carrier) carrier.write(`${out[frame.seq]}\n`)
}

function finish(reason) {
  note(`ending: ${reason}`)
  fs.rmSync(socketPath, { force: true })
  child.kill()
  process.exit(0)
}

function wait() {
  clearTimeout(idle)
  idle = setTimeout(() => finish("no carrier for too long"), idleMs)
}

const child = spawn(adapter[0], adapter.slice(1), { stdio: ["pipe", "pipe", "pipe"] })
child.stderr.pipe(log, { end: false })
readline.createInterface({ input: child.stdout }).on("line", (line) => push({ ch: "acp", line }))
child.on("exit", (code) => {
  push({ ch: "exit", code })
  setTimeout(() => finish(`adapter exited ${code}`), 2000)
})

function fromCarrier(frame) {
  if (frame.n !== undefined) {
    if (frame.n < got) return
    got = frame.n + 1
  }
  if (frame.ch === "acp") child.stdin.write(`${frame.line}\n`)
  if (frame.ch === "mcp") shims.get(frame.id)?.write(`${frame.line}\n`)
  if (frame.ch === "mcp-close") shims.get(frame.id)?.end()
  if (frame.ch === "stop") finish("the carrier asked")
}

function attach(socket, hello) {
  carrier?.destroy()
  carrier = socket
  clearTimeout(idle)
  note(`carrier attached from ${hello.from}, has ${out.length}`)
  socket.write(`${JSON.stringify({ ch: "hello", got })}\n`)
  for (const frame of out.slice(hello.from)) socket.write(`${frame}\n`)
  socket.on("close", () => {
    if (carrier !== socket) return
    carrier = null
    note("carrier gone")
    wait()
  })
}

let nextShim = 0
function shim(socket, hello) {
  const id = `m${nextShim++}`
  shims.set(id, socket)
  push({ ch: "mcp-open", id, server: hello.server })
  socket.on("close", () => {
    shims.delete(id)
    push({ ch: "mcp-close", id })
  })
  return id
}

net
  .createServer((socket) => {
    socket.on("error", () => {})
    let role = null
    let id = null
    readline.createInterface({ input: socket }).on("line", (line) => {
      if (!role) {
        const hello = JSON.parse(line)
        role = hello.role
        if (role === "carrier") attach(socket, hello)
        if (role === "mcp") id = shim(socket, hello)
        return
      }
      if (role === "carrier") fromCarrier(JSON.parse(line))
      if (role === "mcp") push({ ch: "mcp", id, line })
    })
  })
  .listen(socketPath, () => note(`holding ${adapter.join(" ")}`))
wait()
