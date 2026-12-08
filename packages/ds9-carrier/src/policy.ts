import type { Message } from "./acp.ts"

export const FREE_READS = "catalog_installed,catalog_about"
export const READS_SERVER = "mozaic"
export const ACTS_SERVER = "mozaic-act"

const NEVER_FREE = /^(memory|todo|agenda)_/
const NEVER = new Set(["mozaic_change_setting", "mozaic_apply_preset"])
const PASSED = new Set(["initialize", "ping", "tools/list"])
const NOTICES = new Set(["notifications/initialized", "notifications/cancelled"])
const STREAM_ARGS = ["terminal", "strm", "stream", "panel", "panels", "beside"]
const MAX_KNOWN = 512
const DESCRIBED = 2000

export const SANDBOX_INSTRUCTIONS =
  "You are running in a sandbox, away from the person's Mac. Mozaic, the terminal app they use there, lends you a few of its tools over the sandbox's link. When they ask what Mozaic or one of its extensions does, look it up with these tools rather than answering from memory: a name like git or terminal may mean Mozaic's extension rather than the program. The files you change and the commands you run are in the sandbox, not on the Mac."

export type Rules = { free: Set<string>; acts: boolean; own: string | null }
export type ToolInfo = { description: string; reads: boolean }
export type Known = Map<string, ToolInfo>
export type Class = "free" | "ask" | "act" | "refused"

type Fields = Record<string, unknown>

export type Asked = {
  name: string
  act: boolean
  remember: boolean
  target: string | null
  args: Fields
}

export type Judged =
  | { kind: "pass" }
  | { kind: "call"; name: string }
  | ({ kind: "ask" } & Asked)
  | { kind: "answer"; result?: unknown; error?: string }
  | { kind: "drop" }

const fields = (value: unknown): Fields | null =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Fields) : null

export const offered = (acts: boolean): Set<string> => new Set(acts ? [READS_SERVER, ACTS_SERVER] : [READS_SERVER])

export function freeReads(list: string = FREE_READS): Set<string> {
  const names = list
    .split(",")
    .map((name) => name.trim())
    .filter((name) => name && !NEVER_FREE.test(name) && !NEVER.has(name))
  return new Set(names)
}

export const refusal = (name: string): string => `Mozaic doesn't offer ${name.slice(0, 80)} to a sandbox.`

export function classOf(name: string, tool: ToolInfo | undefined, rules: Rules): Class {
  if (NEVER.has(name)) return "refused"
  if (rules.free.has(name) && tool?.reads !== false) return "free"
  if (!tool) return "refused"
  if (tool.reads) return "ask"
  return rules.acts ? "act" : "refused"
}

export function elsewhere(args: Fields, own: string | null): string | null {
  for (const key of STREAM_ARGS) {
    const value = args[key]
    if (value === undefined || value === null) continue
    const other = (Array.isArray(value) ? value : [value]).find((named) => named !== own)
    if (other === undefined) continue
    return typeof other === "string" ? other : (JSON.stringify(other) ?? "?")
  }
  return null
}

function called(name: string, args: Fields, rules: Rules, known: Known, allowed: Set<string>): Judged {
  const sort = classOf(name, known.get(name), rules)
  if (sort === "refused") return { kind: "answer", error: refusal(name) }
  const target = elsewhere(args, rules.own)
  if (target === null && (sort === "free" || (sort === "ask" && allowed.has(name)))) return { kind: "call", name }
  return { kind: "ask", name, act: sort === "act", remember: sort === "ask" && target === null, target, args }
}

export function judged(m: Message, rules: Rules, known: Known = new Map(), allowed = new Set<string>()): Judged {
  const method = typeof m.method === "string" ? m.method : null
  const isCall = method !== null && m.id !== undefined && m.id !== null
  if (!method) return { kind: "drop" }
  if (!isCall) return NOTICES.has(method) ? { kind: "pass" } : { kind: "drop" }
  if (PASSED.has(method)) return { kind: "pass" }
  if (method === "tools/call") {
    const params = fields(m.params)
    const name = params?.name
    if (typeof name !== "string") return { kind: "answer", error: "Which tool?" }
    return called(name, fields(params?.arguments) ?? {}, rules, known, allowed)
  }
  if (method === "resources/list") return { kind: "answer", result: { resources: [] } }
  if (method === "resources/templates/list") return { kind: "answer", result: { resourceTemplates: [] } }
  if (method === "resources/read") return { kind: "answer", error: "Mozaic's records don't reach a sandbox." }
  return { kind: "answer", error: `Mozaic doesn't offer ${method.slice(0, 80)} to a sandbox.` }
}

const infoOf = (tool: Fields): ToolInfo => ({
  description: typeof tool.description === "string" ? tool.description.slice(0, DESCRIBED) : "",
  reads: fields(tool.annotations)?.readOnlyHint === true,
})

export function toolsIn(result: unknown): [string, ToolInfo][] {
  const tools = fields(result)?.tools
  const named: [string, ToolInfo][] = []
  for (const tool of Array.isArray(tools) ? tools : []) {
    const found = fields(tool)
    if (found && typeof found.name === "string") named.push([found.name, infoOf(found)])
  }
  return named.slice(0, MAX_KNOWN)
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

function listedFor(result: Fields, rules: Rules): Fields {
  const tools = Array.isArray(result.tools) ? result.tools : []
  const offers = (tool: unknown): boolean => {
    const found = fields(tool)
    if (!found || typeof found.name !== "string") return false
    return classOf(found.name, infoOf(found), rules) !== "refused"
  }
  const shaped: Fields = { tools: tools.filter(offers).slice(0, MAX_KNOWN) }
  if (typeof result.nextCursor === "string") shaped.nextCursor = result.nextCursor
  return shaped
}

export function shaped(asked: string, reply: Message, rules: Rules): Message {
  const result = fields(reply.result)
  if (!result) return reply
  if (asked === "initialize") return { ...reply, result: initializedFor(result) }
  if (asked === "tools/list") return { ...reply, result: listedFor(result, rules) }
  return reply
}
