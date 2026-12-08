import type { Message } from "./acp.ts"

export const FREE_READS = "catalog_installed,catalog_about"
export const READS_SERVER = "mozaic"
export const OFFERED_SERVERS = new Set([READS_SERVER])

const NEVER_FREE = /^(memory|todo|agenda)_/
const NEVER = new Set(["mozaic_change_setting", "mozaic_apply_preset"])
const PASSED = new Set(["initialize", "ping", "tools/list"])
const NOTICES = new Set(["notifications/initialized", "notifications/cancelled"])

export const SANDBOX_INSTRUCTIONS =
  "You are running in a sandbox, away from the person's Mac. Mozaic, the terminal app they use there, lends you a few of its tools over the sandbox's link. When they ask what Mozaic or one of its extensions does, look it up with these tools rather than answering from memory: a name like git or terminal may mean Mozaic's extension rather than the program. The files you change and the commands you run are in the sandbox, not on the Mac."

export type Judged =
  | { kind: "pass" }
  | { kind: "call"; name: string }
  | { kind: "answer"; result?: unknown; error?: string }
  | { kind: "drop" }

type Fields = Record<string, unknown>

const fields = (value: unknown): Fields | null =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Fields) : null

export function freeReads(list: string = FREE_READS): Set<string> {
  const names = list
    .split(",")
    .map((name) => name.trim())
    .filter((name) => name && !NEVER_FREE.test(name) && !NEVER.has(name))
  return new Set(names)
}

export const refusal = (name: string): string => `Mozaic doesn't offer ${name.slice(0, 80)} to a sandbox.`

export function judged(m: Message, free: Set<string>): Judged {
  const method = typeof m.method === "string" ? m.method : null
  const isCall = method !== null && m.id !== undefined && m.id !== null
  if (!method) return { kind: "drop" }
  if (!isCall) return NOTICES.has(method) ? { kind: "pass" } : { kind: "drop" }
  if (PASSED.has(method)) return { kind: "pass" }
  if (method === "tools/call") {
    const name = fields(m.params)?.name
    if (typeof name !== "string") return { kind: "answer", error: "Which tool?" }
    return free.has(name) ? { kind: "call", name } : { kind: "answer", error: refusal(name) }
  }
  if (method === "resources/list") return { kind: "answer", result: { resources: [] } }
  if (method === "resources/templates/list") return { kind: "answer", result: { resourceTemplates: [] } }
  if (method === "resources/read") return { kind: "answer", error: "Mozaic's records don't reach a sandbox." }
  return { kind: "answer", error: `Mozaic doesn't offer ${method.slice(0, 80)} to a sandbox.` }
}

function initializedFor(result: Fields): Fields {
  const capabilities = fields(result.capabilities)
  const shaped: Fields = {
    protocolVersion: result.protocolVersion,
    capabilities: capabilities?.tools === undefined ? {} : { tools: capabilities.tools },
    instructions: SANDBOX_INSTRUCTIONS,
  }
  if (result.serverInfo !== undefined) shaped.serverInfo = result.serverInfo
  return shaped
}

function listedFor(result: Fields, free: Set<string>): Fields {
  const tools = Array.isArray(result.tools) ? result.tools : []
  const shaped: Fields = { tools: tools.filter((tool) => free.has(String(fields(tool)?.name))) }
  if (typeof result.nextCursor === "string") shaped.nextCursor = result.nextCursor
  return shaped
}

export function shaped(asked: string, reply: Message, free: Set<string>): Message {
  const result = fields(reply.result)
  if (!result) return reply
  if (asked === "initialize") return { ...reply, result: initializedFor(result) }
  if (asked === "tools/list") return { ...reply, result: listedFor(result, free) }
  return reply
}
