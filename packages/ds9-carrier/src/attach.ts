import { connect } from "node:net"
import { homedir } from "node:os"
import { KEY, NO_HOLDER, sessionsIn, socketName } from "./places.ts"

const fail = (why: string): never => {
  process.stderr.write(`mozaic attach: ${why}\n`)
  process.exit(NO_HOLDER)
}

const key = process.argv[2] ?? ""
if (!KEY.test(key)) fail("needs a session key")
try {
  process.chdir(sessionsIn(homedir()))
} catch {
  fail(`no holder for ${key}`)
}

let joined = false
const socket = connect(socketName(key))
socket.on("connect", () => {
  joined = true
  process.stdin.pipe(socket)
  socket.pipe(process.stdout)
})
socket.on("error", (error) => {
  if (!joined) fail(`no holder for ${key} (${error.message})`)
})
socket.on("close", () => process.exit(0))
process.stdin.on("end", () => socket.end())
process.stdout.on("error", () => process.exit(0))
