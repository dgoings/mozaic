export const SANDBOX_HOME = "/home/agent"
export const SANDBOX_WORKSPACE = `${SANDBOX_HOME}/workspace`

export type Message = {
  id?: unknown
  method?: unknown
  params?: unknown
  result?: unknown
  error?: unknown
}

const starts = new Set(["session/new", "session/load", "session/resume"])

export function message(line: string): Message | null {
  try {
    const value: unknown = JSON.parse(line)
    return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Message) : null
  } catch {
    return null
  }
}

export const isRequest = (m: Message): boolean => typeof m.method === "string" && m.id !== undefined && m.id !== null

export const isReply = (m: Message): boolean => m.method === undefined && m.id !== undefined && m.id !== null

export const idKey = (id: unknown): string => JSON.stringify(id) ?? "null"

export function summary(m: Message | null, bytes: number): string {
  if (!m) return `a line that isn't JSON-RPC, ${bytes} bytes`
  const id = m.id === undefined ? "" : ` #${idKey(m.id).slice(0, 40)}`
  if (typeof m.method === "string") return `${m.method.slice(0, 80)}${id}, ${bytes} bytes`
  return `${m.error === undefined ? "reply" : "error"}${id}, ${bytes} bytes`
}

export const errorReply = (id: unknown, text: string): string =>
  JSON.stringify({ jsonrpc: "2.0", id, error: { code: -32000, message: text } })

export function forSandbox(m: Message, servers: (given: unknown) => unknown[] = () => []): boolean {
  if (typeof m.method !== "string" || !starts.has(m.method)) return false
  const params = m.params
  if (typeof params !== "object" || params === null) return false
  const fields = params as Record<string, unknown>
  fields.mcpServers = servers(fields.mcpServers)
  const cwd = fields.cwd
  if (typeof cwd !== "string" || !(cwd === SANDBOX_HOME || cwd.startsWith(`${SANDBOX_HOME}/`)))
    fields.cwd = SANDBOX_WORKSPACE
  return true
}
