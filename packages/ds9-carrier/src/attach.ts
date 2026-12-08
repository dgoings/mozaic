import { connect } from "node:net"
import { homedir } from "node:os"
import { encoded } from "./frames.ts"
import { KEY, NO_HOLDER, sessionsIn, socketName } from "./places.ts"

const fail = (why: string): never => {
  process.stderr.write(`mozaic attach: ${why}\n`)
  process.exit(NO_HOLDER)
}

const [first = "", ...rest] = process.argv.slice(2)
const tool = first === "mcp"
const key = tool ? (rest[0] ?? "") : first
const server = tool ? (rest[1] ?? "") : ""
if (!KEY.test(key)) fail("needs a session key")
if (tool && !server) fail("needs a server name")
try {
  process.chdir(sessionsIn(homedir()))
} catch {
  fail(`no holder for ${key}`)
}

let joined = false
const socket = connect(socketName(key))
socket.on("connect", () => {
  joined = true
  if (tool) socket.write(`${encoded({ ch: "hello", role: "mcp", key, server })}\n`)
  process.stdin.pipe(socket)
  socket.pipe(process.stdout)
})
socket.on("error", (error) => {
  if (!joined) fail(`no holder for ${key} (${error.message})`)
})
socket.on("close", () => process.exit(0))
process.stdin.on("end", () => socket.end())
process.stdout.on("error", () => process.exit(0))
