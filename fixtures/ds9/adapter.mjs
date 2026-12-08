#!/usr/bin/env node
import { createInterface } from "node:readline"

const send = (message) => process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`)
const reply = (id, result) => send({ id, result })
const resumes = !process.argv.includes("--no-resume")
let sessionId = null
let mode = "default"
const config = {}
let streaming = null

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
    return { sessionId, _meta: { cwd: params?.cwd, mcpServers: params?.mcpServers } }
  },
  "session/resume": (params) => {
    if (!resumes) return undefined
    sessionId = params?.sessionId ?? sessionId
    return { _meta: { pid: process.pid } }
  },
  "session/load": (params) => {
    sessionId = params?.sessionId ?? sessionId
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
