#!/usr/bin/env node
import { appendFileSync } from "node:fs"
import { createInterface } from "node:readline"

const record = process.env.MOZAIC_FAKE_MCP_LOG
const note = (text) => {
  if (record) appendFileSync(record, `${process.pid} ${text}\n`)
}
const send = (message) => process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`)
const reply = (id, result) => send({ id, result })
const fail = (id, message) => send({ id, error: { code: -32000, message } })

const tool = (name) => ({
  name,
  description: `The fake ${name}.`,
  inputSchema: { type: "object", properties: {} },
  annotations: { readOnlyHint: true },
})
const act = (name) => ({ name, description: `The fake ${name}.`, inputSchema: { type: "object", properties: {} } })
const tools = [
  ...["catalog_installed", "catalog_about", "terminal_command_output", "mozaic_settings", "memory_recall"].map(tool),
  ...["mozaic_change_setting", "mozaic_apply_preset", "terminal_run"].map(act),
]

let initialized = false
note(`started socket=${process.env.MOZAIC_SOCKET ?? ""}`)

createInterface({ input: process.stdin }).on("line", (line) => {
  let message
  try {
    message = JSON.parse(line)
  } catch {
    return
  }
  const { id, method, params } = message
  note(method === "tools/call" ? `tools/call ${params?.name}` : `${method}`)
  if (method === "initialize") {
    initialized = true
    return reply(id, {
      protocolVersion: params?.protocolVersion ?? "2025-06-18",
      capabilities: { tools: {}, resources: {}, prompts: {} },
      serverInfo: { name: "mozaic", version: "0.0.0" },
      instructions: process.env.MOZAIC_MCP_INSTRUCTIONS ?? "",
    })
  }
  if (id === undefined) return
  if (!initialized) return fail(id, "not initialized")
  if (method === "tools/list") return reply(id, { tools })
  if (method === "tools/call")
    return reply(id, {
      content: [{ type: "text", text: `${params?.name} from the Mac, pid ${process.pid}` }],
    })
  if (method === "resources/list") return reply(id, { resources: [{ uri: "mozaic://git/records", name: "git" }] })
  if (method === "resources/read")
    return reply(id, { contents: [{ uri: params?.uri, text: "the last 50 records of the Mac" }] })
  fail(id, "Mozaic has no such method")
})
process.stdin.on("end", () => process.exit(0))
