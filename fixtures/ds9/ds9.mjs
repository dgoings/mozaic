#!/usr/bin/env node
import { spawnSync } from "node:child_process"
import { appendFileSync, cpSync, existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs"
import path from "node:path"
import { boxes, exists, homeOf, root, sideDir, sideOf, start, stop, stopped } from "./box.mjs"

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

const flag = (name) => {
  const at = own.indexOf(name)
  return at === -1 ? undefined : own[at + 1]
}

if (command === "create") {
  const name = flag("--name")
  if (!name) refuse("the fake ds9 creates only with --name")
  if (exists(name, side)) refuse(`${name} already exists`)
  const workspace = path.join(homeOf(name, side), "workspace")
  mkdirSync(workspace, { recursive: true })
  const upload = flag("--upload")
  if (upload) cpSync(upload, workspace, { recursive: true })
  else writeFileSync(path.join(workspace, "README.md"), `cloned ${flag("--repo")} at ${flag("--ref")}\n`)
  writeFileSync(path.join(sideDir(name, side), "agent"), flag("--agent") ?? "claude")
  const network = own.includes("--restricted") ? "restricted" : "open"
  writeFileSync(path.join(sideDir(name, side), "network"), network)
  say({ name, where: side, agent: flag("--agent"), network, warnings: [] })
  process.exit(0)
}
if (command === "rm") appendFileSync(path.join(root(), "rm.log"), `${own.join(" ")}\n`)
if (!box || !exists(box, side)) refuse(`No sandbox ${box} on the ${side} side.`)

if (command === "rm") {
  if (own.includes("--force")) refuse("the fake ds9 never removes with --force")
  const workspace = path.join(homeOf(box, side), "workspace")
  const git = (...words) =>
    spawnSync("git", ["-C", workspace, ...words], { encoding: "utf8", env: { PATH: process.env.PATH } })
  if (git("rev-parse", "--git-dir").status !== 0)
    refuse(`${box} has files in /home/agent/workspace that aren't in a checkout. Copy out what you need first.`)
  if (git("remote").stdout.trim() === "")
    refuse("Backing up /home/agent/workspace failed: it has no remote to push to. Nothing was removed.")
  rmSync(sideDir(box, side), { recursive: true, force: true })
  say({ name: box, removed: true, backedUp: ["/home/agent/workspace"], skipped: [] })
  process.exit(0)
}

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

function execHere() {
  const child = start(box, side, argv, { stdio: ["ignore", "pipe", "pipe"] })
  let stdout = ""
  let stderr = ""
  child.stdout.on("data", (chunk) => {
    stdout += chunk
  })
  child.stderr.on("data", (chunk) => {
    stderr += chunk
  })
  child.on("close", (code) => {
    say({ exitCode: code, stdout, stderr, blocked: [] })
    process.exit(code ?? 1)
  })
}

function execDetached() {
  const child = start(box, side, argv, { stdio: "ignore", detached: true })
  if (child.pid) appendFileSync(path.join(sideDir(box, side), "detached"), `${child.pid}\n`)
  child.unref()
  say({ run: `fake-${child.pid}`, box, where: side })
  process.exit(0)
}

if (command === "exec") {
  if (stopped(box, side)) refuse(`${box} is stopped.`)
  if (argv.length === 0) refuse("exec needs a command after --")
  if (own.includes("--detach")) execDetached()
  else execHere()
} else refuse(`the fake ds9 doesn't know ${command}`)
