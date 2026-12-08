#!/usr/bin/env node
import { spawn, spawnSync } from "node:child_process"
import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import readline from "node:readline"
import { fileURLToPath } from "node:url"

const here = path.dirname(fileURLToPath(import.meta.url))
const [box, where = "local"] = process.argv.slice(2)
const cloud = where === "cloud" ? ["--cloud"] : []
const adapterVersion = process.env.MOZAIC_DS9_ADAPTER ?? "0.115.0"
const offered = (process.env.MOZAIC_DS9_TOOLS ?? "mozaic").split(",").filter(Boolean)
const gated = (process.env.MOZAIC_DS9_ASK ?? "mozaic-act").split(",").filter(Boolean)
const sandboxCwd = process.env.MOZAIC_DS9_CWD ?? "/home/agent/workspace"
const home = "/home/agent/.mozaic"
const node = `${home}/node/bin/node`
const entry = `${home}/adapters/${adapterVersion}-bundled/node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js`
const name = `s${Date.now().toString(36)}${process.pid}`
const outside = { ...process.env, HOME: os.userInfo().homedir }
const trace = process.env.MOZAIC_DS9_LOG ?? "/tmp/mozaic-ds9-carrier.log"
const say = (text) => {
  process.stderr.write(`mozaic ds9 carrier: ${text}\n`)
  fs.appendFileSync(trace, `${new Date().toISOString()} ${box} ${text}\n`)
}

function prepare() {
  const files = ["holder.mjs", "attach.mjs"]
    .map(
      (file) => `cat > ${home}/${file} <<'MOZAIC_EOF'\n${fs.readFileSync(path.join(here, file), "utf8")}\nMOZAIC_EOF`,
    )
    .join("\n")
  const install = fs.readFileSync(path.join(here, "install.sh"), "utf8")
  const script = `mkdir -p ${home}\n${files}\nset -- ${adapterVersion}\n${install}`
  const done = spawnSync("sbx", [...cloud, "exec", "-i", box, "sh", "-s"], {
    input: script,
    encoding: "utf8",
    env: outside,
  })
  if (done.status !== 0) throw new Error(`preparing ${box} failed: ${done.stderr || done.stdout}`)
}

function hold() {
  const side = cloud.length ? "--cloud" : "--local"
  const command = [node, `${home}/holder.mjs`, name, node, entry]
  const done = spawnSync("ds9", ["exec", box, side, "--detach", "--json", "--", ...command], {
    encoding: "utf8",
    env: outside,
  })
  if (done.status !== 0) throw new Error(`starting the holder in ${box} failed: ${done.stderr || done.stdout}`)
}

const servers = new Map()
const local = new Map()
const names = new Map()
const sent = []
let received = 0
let link = null
let tries = 0
let ended = false

function toHolder(frame) {
  frame.n = sent.length
  sent.push(JSON.stringify(frame))
  if (link) link.stdin.write(`${sent[frame.n]}\n`)
}

function inSandbox(server) {
  servers.set(server.name, server)
  return { name: server.name, command: node, args: [`${home}/attach.mjs`, name, "mcp", server.name], env: [] }
}

const asking = new Map()
let sessionId = null
let asks = 0

function answered(line) {
  let message
  try {
    message = JSON.parse(line)
  } catch {
    return false
  }
  const ask = asking.get(message.id)
  if (!ask || message.method) return false
  asking.delete(message.id)
  const picked = message.result?.outcome?.optionId
  if (picked === "allow") local.get(ask.id)?.stdin.write(`${ask.line}\n`)
  else
    toHolder({
      ch: "mcp",
      id: ask.id,
      line: JSON.stringify({
        jsonrpc: "2.0",
        id: ask.call,
        error: { code: -32000, message: "The person at the Mac said no to this." },
      }),
    })
  return true
}

function fromSandboxTool(id, line) {
  const server = names.get(id)
  let message = {}
  try {
    message = JSON.parse(line)
  } catch {}
  if (message.method !== "tools/call" || !gated.includes(server) || !sessionId)
    return local.get(id)?.stdin.write(`${line}\n`)
  const request = `carrier-${asks++}`
  asking.set(request, { id, line, call: message.id })
  const tool = message.params?.name ?? "a tool"
  const toolCall = {
    toolCallId: request,
    title: `From the sandbox ${box}: ${tool} ${JSON.stringify(message.params?.arguments ?? {})}`,
    kind: "other",
    status: "pending",
  }
  const options = [
    { optionId: "allow", name: "Allow", kind: "allow_once" },
    { optionId: "reject", name: "Reject", kind: "reject_once" },
  ]
  process.stdout.write(
    `${JSON.stringify({ jsonrpc: "2.0", id: request, method: "session/request_permission", params: { sessionId, toolCall, options } })}\n`,
  )
}

function rewritten(line) {
  let message
  try {
    message = JSON.parse(line)
  } catch {
    return line
  }
  if (message.params?.sessionId) sessionId = message.params.sessionId
  const starts = ["session/new", "session/load", "session/resume"].includes(message.method)
  if (!starts || !message.params) return line
  message.params.cwd = sandboxCwd
  message.params.mcpServers = (message.params.mcpServers ?? [])
    .filter((server) => offered.includes(server.name) && server.command)
    .map(inSandbox)
  return JSON.stringify(message)
}

function openTool(id, server) {
  const known = servers.get(server)
  if (!known) return toHolder({ ch: "mcp-close", id })
  const env = { ...process.env, ...Object.fromEntries((known.env ?? []).map((v) => [v.name, v.value])) }
  const child = spawn(known.command, known.args ?? [], { env, stdio: ["pipe", "pipe", "inherit"] })
  local.set(id, child)
  names.set(id, server)
  readline.createInterface({ input: child.stdout }).on("line", (line) => toHolder({ ch: "mcp", id, line }))
  child.on("exit", () => {
    if (local.delete(id)) toHolder({ ch: "mcp-close", id })
  })
  child.on("error", (error) => say(`${server} didn't start: ${error.message}`))
}

function fromHolder(frame) {
  if (frame.ch === "hello") {
    tries = 0
    for (const line of sent.slice(frame.got)) link.stdin.write(`${line}\n`)
    return
  }
  if (frame.seq < received) return
  received = frame.seq + 1
  if (frame.ch === "acp") process.stdout.write(`${frame.line}\n`)
  if (frame.ch === "mcp-open") openTool(frame.id, frame.server)
  if (frame.ch === "mcp") fromSandboxTool(frame.id, frame.line)
  if (frame.ch === "mcp-close") {
    const child = local.get(frame.id)
    local.delete(frame.id)
    child?.kill()
  }
  if (frame.ch === "exit") {
    ended = true
    process.exit(frame.code ?? 1)
  }
}

function connect() {
  const args = [...cloud, "exec", "-i", box, node, `${home}/attach.mjs`, name, "carrier", String(received)]
  const child = spawn("sbx", args, { stdio: ["pipe", "pipe", "pipe"], env: outside })
  let errors = ""
  let greeted = false
  child.stderr.on("data", (chunk) => (errors += chunk))
  child.stdin.on("error", () => {})
  readline.createInterface({ input: child.stdout }).on("line", (line) => {
    let frame
    try {
      frame = JSON.parse(line)
    } catch {
      return
    }
    if (frame.ch === "hello") {
      greeted = true
      link = child
    }
    fromHolder(frame)
  })
  child.on("exit", () => {
    if (link === child) link = null
    if (ended) return
    if (errors.includes("mozaic attach:") && (greeted || tries > 5)) {
      say(`the session in ${box} is gone (${errors.trim().split("\n").pop()})`)
      process.exit(75)
    }
    tries += 1
    say(`the link to ${box} dropped, trying again (${tries})`)
    setTimeout(connect, Math.min(1000 * tries, 10000))
  })
}

process.on("uncaughtException", (error) => {
  say(`failed: ${error.stack}`)
  process.exit(70)
})
process.on("exit", (code) => say(`exiting ${code}`))
say(`starting, ${where}`)
try {
  prepare()
  say("prepared")
  hold()
  say("holding")
} catch (error) {
  say(error.message)
  process.exit(70)
}
readline.createInterface({ input: process.stdin }).on("line", (line) => {
  if (!answered(line)) toHolder({ ch: "acp", line: rewritten(line) })
})
process.stdin.on("end", () => {
  toHolder({ ch: "stop" })
  ended = true
  setTimeout(() => process.exit(0), 1500)
})
connect()
