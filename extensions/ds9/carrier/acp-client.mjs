import { spawn } from "node:child_process"
import readline from "node:readline"

const [cwd, prompt, ...cmd] = process.argv.slice(2)
const t0 = Date.now()
const at = () => ((Date.now() - t0) / 1000).toFixed(1).padStart(6)
const child = spawn(cmd[0], cmd.slice(1), { stdio: ["pipe", "pipe", "inherit"] })
child.on("exit", (code, sig) => {
  console.log(at(), "carrier exit", code, sig)
  process.exit(code ?? 1)
})
let id = 0
const waiting = new Map()
const send = (m) => child.stdin.write(JSON.stringify(m) + "\n")
const ask = (method, params) =>
  new Promise((res, rej) => {
    const i = ++id
    waiting.set(i, [res, rej])
    send({ jsonrpc: "2.0", id: i, method, params })
  })
let text = ""
readline.createInterface({ input: child.stdout }).on("line", (line) => {
  let m
  try {
    m = JSON.parse(line)
  } catch {
    console.log(at(), "non-json:", line.slice(0, 200))
    return
  }
  if (m.id !== undefined && m.method === undefined) {
    const w = waiting.get(m.id)
    waiting.delete(m.id)
    if (m.error) w?.[1](new Error(JSON.stringify(m.error)))
    else w?.[0](m.result)
    return
  }
  if (m.method === "session/request_permission") {
    const opt =
      m.params.options.find((o) => o.kind.startsWith(process.env.REJECT ? "reject" : "allow")) ?? m.params.options[0]
    console.log(at(), "permission asked:", m.params.toolCall?.title, "->", opt.optionId)
    send({ jsonrpc: "2.0", id: m.id, result: { outcome: { outcome: "selected", optionId: opt.optionId } } })
    return
  }
  if (m.method === "session/update") {
    const u = m.params.update
    if (u.sessionUpdate === "agent_message_chunk") text += u.content?.text ?? ""
    else if (u.sessionUpdate === "tool_call") console.log(at(), "tool_call:", u.title)
    else if (u.sessionUpdate === "tool_call_update") console.log(at(), "tool_update:", u.status ?? "")
    return
  }
  if (m.id !== undefined) {
    send({ jsonrpc: "2.0", id: m.id, error: { code: -32601, message: "no" } })
  }
})
const init = await ask("initialize", { protocolVersion: 1, clientCapabilities: {} })
console.log(at(), "initialized:", JSON.stringify(init.agentInfo ?? {}), "load:", init.agentCapabilities?.loadSession)
const resume = process.env.RESUME
let sessionId = resume
if (resume) {
  await ask("session/load", { sessionId: resume, cwd, mcpServers: JSON.parse(process.env.MCP ?? "[]") })
  console.log(at(), "loaded", resume)
} else {
  ;({ sessionId } = await ask("session/new", { cwd, mcpServers: JSON.parse(process.env.MCP ?? "[]") }))
  console.log(at(), "session", sessionId)
}
const done = await ask("session/prompt", { sessionId, prompt: [{ type: "text", text: prompt }] })
console.log(at(), "stop:", done.stopReason, "| said:", text.trim().slice(0, 600))
child.stdin.end()
