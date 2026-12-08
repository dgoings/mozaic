#!/usr/bin/env node
import { appendFileSync, existsSync, rmSync } from "node:fs"
import path from "node:path"
import { boxes, exists, sideDir, sideOf, start, stop, stopped } from "./box.mjs"

const args = process.argv.slice(2)
const split = args.indexOf("--")
const own = split === -1 ? args : args.slice(0, split)
const argv = split === -1 ? [] : args.slice(split + 1)
const [command, box] = own
const side = sideOf(own)
const say = (value) => process.stdout.write(`${JSON.stringify(value)}\n`)
const refuse = (error) => {
  say({ error })
  process.exit(1)
}

if (command === "ls") {
  say({ boxes: boxes(), warnings: [] })
  process.exit(0)
}
if (!box || !exists(box, side)) refuse(`No sandbox ${box} on the ${side} side.`)

if (command === "start") {
  if (existsSync(path.join(sideDir(box, side), "broken"))) refuse(`${box} won't start.`)
  rmSync(path.join(sideDir(box, side), "stopped"), { force: true })
  say({ box, where: side, status: "running" })
  process.exit(0)
}

if (command === "stop") {
  stop(box, side)
  say({ name: box, where: side, status: "stopped" })
  process.exit(0)
}

if (command === "exec") {
  if (stopped(box, side)) refuse(`${box} is stopped.`)
  if (argv.length === 0) refuse("exec needs a command after --")
  if (!own.includes("--detach")) refuse("the fake ds9 runs only exec --detach")
  const child = start(box, side, argv, { stdio: "ignore", detached: true })
  if (child.pid) appendFileSync(path.join(sideDir(box, side), "detached"), `${child.pid}\n`)
  child.unref()
  say({ run: `fake-${child.pid}`, box, where: side })
  process.exit(0)
}

refuse(`the fake ds9 doesn't know ${command}`)
