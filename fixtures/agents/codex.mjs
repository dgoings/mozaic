import { createInterface } from "node:readline"

const sessions = new Map()
let made = 0

const send = (message) => process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`)
const update = (sessionId, change) => send({ method: "session/update", params: { sessionId, update: change } })

const modes = {
  availableModes: [
    { id: "read-only", name: "Read-only", description: "Requires approval to edit files and access the internet." },
    { id: "agent", name: "Auto review", description: "Only ask for actions detected as potentially unsafe" },
  ],
  currentModeId: "agent",
}

const capabilities = {
  protocolVersion: 1,
  agentInfo: { name: "fake-codex-acp", title: "Codex", version: "2.13.0" },
  agentCapabilities: {
    auth: { logout: {}, status: {} },
    loadSession: true,
    promptCapabilities: { embeddedContext: true, image: true },
    sessionCapabilities: { resume: {}, close: {}, list: {} },
  },
  authMethods: [],
}

const opened = (sessionId, cwd) => {
  sessions.set(sessionId, { cwd, turns: 0, used: 20000 })
  return { modes }
}

const prompted = (id, sessionId, text) => {
  const session = sessions.get(sessionId)
  if (!session) return send({ id, error: { code: -32002, message: `Session ${sessionId} not found` } })
  session.turns += 1
  session.used += 1500
  const call = `call_patch_${session.turns}`
  const path = `${session.cwd}/notes.txt`
  update(sessionId, { sessionUpdate: "agent_thought_chunk", messageId: `rs_${session.turns}`, content: { type: "text", text: "**Editing notes.txt**" } })
  update(sessionId, {
    sessionUpdate: "tool_call",
    toolCallId: call,
    title: "Editing files",
    kind: "edit",
    status: "in_progress",
    content: [{ type: "diff", oldText: "one\n", newText: `one\nturn ${session.turns}\n`, path, _meta: { kind: "update" } }],
    locations: [{ path }],
  })
  update(sessionId, { sessionUpdate: "tool_call_update", toolCallId: call, status: "completed" })
  update(sessionId, { sessionUpdate: "usage_update", used: session.used, size: 258400 })
  update(sessionId, {
    sessionUpdate: "agent_message_chunk",
    messageId: `msg_${session.turns}`,
    content: { type: "text", text: `I'm the fake Codex. Turn ${session.turns}: you said "${text}".` },
  })
  send({ id, result: { stopReason: "end_turn" } })
}

const answer = ({ id, method, params }) => {
  if (method === "initialize") return send({ id, result: capabilities })
  if (method === "session/new") {
    made += 1
    const sessionId = `fake-codex-${process.pid}-${made}`
    return send({ id, result: { sessionId, ...opened(sessionId, params.cwd) } })
  }
  if (method === "session/resume" || method === "session/load")
    return send({ id, result: opened(params.sessionId, params.cwd) })
  if (method === "session/close") {
    sessions.delete(params.sessionId)
    return send({ id, result: {} })
  }
  if (method === "session/prompt") {
    const text = (params?.prompt ?? []).map((part) => part.text ?? "").join("\n")
    return prompted(id, params.sessionId, text.trim())
  }
  if (method === "session/cancel") return
  if (id !== undefined) send({ id, error: { code: -32601, message: `${method} isn't something this agent does` } })
}

createInterface({ input: process.stdin }).on("line", (line) => {
  if (line.trim()) answer(JSON.parse(line))
})
