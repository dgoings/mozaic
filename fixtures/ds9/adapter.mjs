#!/usr/bin/env node
import { spawn } from "node:child_process"
import { createInterface } from "node:readline"

const send = (message) => process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`)
const reply = (id, result) => send({ id, result })
const resumes = !process.argv.includes("--no-resume")
let sessionId = null
let mode = "default"
const config = {}
let streaming = null

const servers = new Map()
let mcpCalls = 0

const inHome = (text) => text.replace(/^\/home\/agent(?=\/|$)/, process.env.HOME ?? "/home/agent")

const startServers = (given) => {
  for (const server of Array.isArray(given) ? given : []) {
    if (typeof server?.command !== "string") continue
    servers.get(server.name)?.child.kill("SIGKILL")
    const env = { ...process.env, ...Object.fromEntries((server.env ?? []).map((pair) => [pair.name, pair.value])) }
    const child = spawn(inHome(server.command), (server.args ?? []).map(inHome), {
      env,
      stdio: ["pipe", "pipe", "ignore"],
    })
    const waiting = new Map()
    child.stdin.on("error", () => {})
    child.on("error", () => {})
    createInterface({ input: child.stdout }).on("line", (line) => {
      try {
        const answer = JSON.parse(line)
        waiting.get(answer.id)?.(answer)
        waiting.delete(answer.id)
      } catch {}
    })
    servers.set(server.name, { child, waiting })
  }
}

const mcp = (id, params) => {
  const server = servers.get(params?.server)
  if (!server) return send({ id, error: { code: -32000, message: `no server ${params?.server}` } })
  if (params.notify) {
    server.child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", method: params.method, params: params.params })}\n`)
    return reply(id, {})
  }
  mcpCalls += 1
  const call = `call-${mcpCalls}`
  server.waiting.set(call, (answer) => reply(id, { answer }))
  server.child.stdin.write(
    `${JSON.stringify({ jsonrpc: "2.0", id: call, method: params.method, params: params.params ?? {} })}\n`,
  )
}

const chunk = (text) =>
  send({
    method: "session/update",
    params: { sessionId, update: { sessionUpdate: "agent_message_chunk", content: { type: "text", text } } },
  })

const flooded = (id, megabytes) => {
  const line = "x".repeat(1024 * 1024)
  const timer = setTimeout(() => {
    for (let at = 0; at < megabytes; at += 1) chunk(line)
    streaming = null
    reply(id, { stopReason: "end_turn" })
  }, 1000)
  streaming = { id, timer, cancel: () => reply(id, { stopReason: "cancelled" }) }
}

const prompted = (id, params) => {
  const text = params?.prompt?.map((part) => part.text ?? "").join(" ") ?? ""
  const flood = text.match(/flood (\d+)/)?.[1]
  if (flood) return flooded(id, Number(flood))
  const seconds = Number(text.match(/stream (\d+(?:\.\d+)?)/)?.[1] ?? 1)
  const total = Math.max(1, Math.round(seconds * 10))
  let sent = 0
  const timer = setInterval(() => {
    chunk(`chunk ${sent} of the zebra reply`)
    sent += 1
    if (sent < total) return
    clearInterval(timer)
    streaming = null
    reply(id, { stopReason: "end_turn", _meta: { chunks: sent, pid: process.pid, sessionId, mode, config } })
  }, 100)
  streaming = { id, timer, cancel: () => reply(id, { stopReason: "cancelled", _meta: { chunks: sent } }) }
}

const answers = {
  initialize: () => ({
    protocolVersion: 1,
    agentCapabilities: { loadSession: true, sessionCapabilities: resumes ? { resume: {} } : {} },
    authMethods: [],
    _meta: { pid: process.pid },
  }),
  "session/new": (params) => {
    sessionId = `fake-${process.pid}`
    startServers(params?.mcpServers)
    return { sessionId, _meta: { cwd: params?.cwd, mcpServers: params?.mcpServers } }
  },
  "session/resume": (params) => {
    if (!resumes) return undefined
    sessionId = params?.sessionId ?? sessionId
    startServers(params?.mcpServers)
    return { _meta: { pid: process.pid, mcpServers: params?.mcpServers } }
  },
  "session/load": (params) => {
    sessionId = params?.sessionId ?? sessionId
    startServers(params?.mcpServers)
    for (let at = 0; at < 3; at += 1) chunk(`replayed history line ${at}`)
    return {}
  },
  "session/set_config_option": (params) => {
    if (typeof params?.configId === "string") config[params.configId] = params.value
    return {}
  },
  "session/set_mode": (params) => {
    mode = params?.modeId ?? mode
    return {}
  },
}

createInterface({ input: process.stdin }).on("line", (line) => {
  let message
  try {
    message = JSON.parse(line)
  } catch {
    return
  }
  if (message.method === "session/prompt") return prompted(message.id, message.params)
  if (message.method === "_fake/mcp") return mcp(message.id, message.params)
  if (message.method === "_fake/send") {
    send(message.params?.message ?? {})
    return reply(message.id, {})
  }
  const delay = Number(message.params?._meta?.delay ?? 0)
  if (message.method === "session/new" && delay > 0) {
    startServers(message.params?.mcpServers)
    return setTimeout(() => reply(message.id, answers["session/new"]({ ...message.params, mcpServers: [] })), delay)
  }
  if (message.method === "session/cancel" && streaming) {
    clearInterval(streaming.timer)
    streaming.cancel()
    streaming = null
    return
  }
  const answer = answers[message.method]?.(message.params)
  if (answer) return reply(message.id, answer)
  if (message.id !== undefined) send({ id: message.id, error: { code: -32601, message: "Method not found" } })
})
process.stdin.on("end", () => process.exit(0))
