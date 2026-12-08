import { spawn } from "node:child_process"
import { createInterface } from "node:readline"

const SESSION = "limits-1"
const FIVE_HOURS = 5 * 3600
const WEEK = 4 * 86400
const now = () => Math.floor(Date.now() / 1000)

const account = { used: 0.3, resets: now() + 2 * 3600, week: now() + WEEK, reached: false }
const conversation = { resumed: false }

if (process.env.LIMITS_CHILD) spawn("/bin/sleep", ["600"], { stdio: "ignore" })

const send = (message) => process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`)
const update = (change) => send({ method: "session/update", params: { sessionId: SESSION, update: change } })
const say = (text) =>
  update({ sessionUpdate: "agent_message_chunk", content: { type: "text", text }, messageId: `msg_${Date.now()}` })

const current = () => {
  if (account.resets <= now()) {
    account.used = 0.01
    account.resets = now() + FIVE_HOURS
    account.reached = false
  }
}

const info = () => {
  const status = account.reached ? "rejected" : "allowed"
  return {
    status,
    resetsAt: account.resets,
    rateLimitType: "five_hour",
    utilization: account.used,
    overageStatus: "rejected",
    overageDisabledReason: "out_of_credits",
    isUsingOverage: false,
    unifiedWindows: {
      five_hour: { utilization: account.used, resetsAt: account.resets, status },
      seven_day: { utilization: 0.28, resetsAt: account.week, status: "allowed" },
    },
  }
}

const reading = () =>
  update({ sessionUpdate: "usage_update", used: 32668, size: 1000000, _meta: { "_claude/rateLimit": info() } })

const clock = (seconds) =>
  new Date(seconds * 1000).toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit" }).replace(" ", "").toLowerCase()

const seconds = (amount, unit) => Number(amount) * (unit === "h" ? 3600 : unit === "m" ? 60 : 1)

const refuse = (id) => {
  const words = `You've hit your limit · resets ${clock(account.resets)}`
  say(words)
  send({
    id,
    error: { code: -32603, message: `Internal error: ${words}`, data: { errorKind: "rate_limit", rateLimit: info() } },
  })
}

const prompted = (id, text) => {
  current()
  const usage = text.match(/^usage\s+(\d{1,3})\b/i)
  const limit = text.match(/^limit\s+(\d+)\s*([smh]?)\b/i)
  if (limit) {
    account.reached = true
    account.used = 1
    account.resets = now() + seconds(limit[1], limit[2] || "m")
    return refuse(id)
  }
  if (account.reached) return refuse(id)
  if (usage) account.used = Math.min(Number(usage[1]), 99) / 100
  reading()
  say(
    usage
      ? `Your 5-hour limit now reads ${Math.round(account.used * 100)}% used.`
      : conversation.resumed
        ? "I'm the scripted limits agent, carrying on the conversation I resumed."
        : "I'm the scripted limits agent. Try `usage 92` for a reading at 92%, or `limit 2m` for a limit that resets in two minutes.",
  )
  send({ id, result: { stopReason: "end_turn" } })
}

const answer = ({ id, method, params }) => {
  if (method === "initialize")
    return send({
      id,
      result: { protocolVersion: 1, agentCapabilities: { sessionCapabilities: { resume: {} } }, authMethods: [] },
    })
  if (method === "session/new") return send({ id, result: { sessionId: SESSION } })
  if (method === "session/resume" && params?.sessionId === SESSION) {
    conversation.resumed = true
    return send({ id, result: {} })
  }
  if (method === "session/prompt") {
    const text = (params?.prompt ?? []).map((part) => part.text ?? "").join("\n")
    return prompted(id, text.trim())
  }
  if (id !== undefined) send({ id, error: { code: -32601, message: `${method} isn't something this agent does` } })
}

createInterface({ input: process.stdin }).on("line", (line) => {
  if (line.trim()) answer(JSON.parse(line))
})
