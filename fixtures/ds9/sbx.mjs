#!/usr/bin/env node
import { control, exists, sideOf, start, stop, stopped } from "./box.mjs"

const args = process.argv.slice(2)
const side = sideOf(args)
const rest = args.filter((arg) => arg !== "--cloud")
if (rest[0] !== "exec") {
  process.stderr.write("fake sbx: only exec\n")
  process.exit(2)
}
const [box, ...argv] = rest.slice(1).filter((arg, at) => !(at === 0 && arg === "-i"))
if (!box || argv.length === 0) {
  process.stderr.write("fake sbx: exec [-i] <box> <argv>\n")
  process.exit(2)
}
if (!exists(box, side)) {
  process.stderr.write(`fake sbx: no sandbox ${box}\n`)
  process.exit(1)
}
if (stopped(box, side)) {
  process.stderr.write(`fake sbx: ${box} is stopped\n`)
  process.exit(1)
}

const child = start(box, side, argv, { stdio: ["pipe", "pipe", "pipe"] })
let hung = false
const leave = (code) => {
  clearInterval(watching)
  child.kill("SIGKILL")
  process.stdout.write("", () => process.exit(code))
}

child.stdin.on("error", () => {})
process.stdin.on("data", (chunk) => {
  if (!hung) child.stdin.write(chunk)
})
process.stdin.on("end", () => child.stdin.end())
child.stdout.on("data", (chunk) => {
  if (!hung) process.stdout.write(chunk)
})
child.stderr.on("data", (chunk) => process.stderr.write(chunk))
child.on("error", (error) => {
  process.stderr.write(`fake sbx: ${error.message}\n`)
  leave(126)
})
child.on("close", (code) => leave(code ?? 1))
process.on("SIGTERM", () => leave(143))

const watching = setInterval(() => {
  const order = control(box)
  if (order === "drop") leave(255)
  if (order === "hang") hung = true
  if (order === "stop") {
    stop(box, side)
    leave(137)
  }
}, 50)
