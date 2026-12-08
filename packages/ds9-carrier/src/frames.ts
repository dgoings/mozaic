export const VERSION = 2
export const MAX_LINE = 8 * 1024 * 1024

type Numbered = { n?: number; seq?: number }

export type CarrierHello = { v: 2; ch: "hello"; role: "carrier"; key: string; gen: string; from: number }
export type McpHello = { v: 2; ch: "hello"; role: "mcp"; key: string; server: string }
export type HolderHello = {
  v: 2
  ch: "hello"
  role?: undefined
  holder: string
  gen: string
  got: number
  first: number
}

export type Frame =
  | CarrierHello
  | McpHello
  | HolderHello
  | ({ v: 2; ch: "acp"; line: string } & Numbered)
  | { v: 2; ch: "ping"; t: number }
  | { v: 2; ch: "pong"; t: number; got: number }
  | { v: 2; ch: "ack"; seq: number }
  | { v: 2; ch: "gap"; first: number }
  | { v: 2; ch: "stop" }
  | { v: 2; ch: "stopped" }
  | ({ v: 2; ch: "exit"; code: number | null } & Numbered)
  | ({ v: 2; ch: "mcp-open"; id: string; server: string } & Numbered)
  | ({ v: 2; ch: "mcp"; id: string; line: string } & Numbered)
  | ({ v: 2; ch: "mcp-close"; id: string } & Numbered)

type Fields = Record<string, "string" | "number" | "code">

const shapes: Record<string, Fields> = {
  acp: { line: "string" },
  ping: { t: "number" },
  pong: { t: "number", got: "number" },
  ack: { seq: "number" },
  gap: { first: "number" },
  stop: {},
  stopped: {},
  exit: { code: "code" },
  "mcp-open": { id: "string", server: "string" },
  mcp: { id: "string", line: "string" },
  "mcp-close": { id: "string" },
}

const carrierHello: Fields = { key: "string", gen: "string", from: "number" }
const mcpHello: Fields = { key: "string", server: "string" }
const holderHello: Fields = { holder: "string", gen: "string", got: "number", first: "number" }

const fits = (value: unknown, kind: Fields[string]): boolean => {
  if (kind === "string") return typeof value === "string"
  if (kind === "number") return typeof value === "number" && Number.isSafeInteger(value) && value >= 0
  return value === null || typeof value === "number"
}

const hasAll = (frame: Record<string, unknown>, fields: Fields): boolean =>
  Object.entries(fields).every(([name, kind]) => fits(frame[name], kind))

const numbered = (frame: Record<string, unknown>): boolean =>
  ["n", "seq"].every((name) => frame[name] === undefined || fits(frame[name], "number"))

const shapeOf = (frame: Record<string, unknown>): Fields | undefined => {
  if (frame.ch !== "hello") return typeof frame.ch === "string" ? shapes[frame.ch] : undefined
  if (frame.role === "carrier") return carrierHello
  if (frame.role === "mcp") return mcpHello
  return frame.role === undefined ? holderHello : undefined
}

export function parsed(line: string, note: (why: string) => void = () => {}): Frame | null {
  if (line.length > MAX_LINE) {
    note(`refused a line of ${line.length} bytes, over the 8 MB limit`)
    return null
  }
  let value: unknown
  try {
    value = JSON.parse(line)
  } catch {
    note(`dropped a line of ${line.length} bytes that isn't JSON`)
    return null
  }
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    note(`dropped a line of ${line.length} bytes that isn't a frame`)
    return null
  }
  const frame = value as Record<string, unknown>
  if (frame.v !== VERSION) {
    note(`dropped a frame of version ${String(frame.v)}`)
    return null
  }
  const shape = shapeOf(frame)
  if (!shape) {
    note(`dropped a frame on an unknown channel ${JSON.stringify(String(frame.ch)).slice(0, 40)}`)
    return null
  }
  if (!hasAll(frame, shape) || !numbered(frame)) {
    note(`dropped a ${String(frame.ch)} frame missing a field`)
    return null
  }
  return frame as Frame
}

type Unversioned<T> = T extends unknown ? Omit<T, "v"> : never

export const encoded = (frame: Unversioned<Frame>): string => JSON.stringify({ v: VERSION, ...frame })
