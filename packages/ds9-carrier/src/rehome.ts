import { idKey, isReply, isRequest, type Message, SANDBOX_WORKSPACE } from "./acp.ts"

export const REHOME_WAITS = [5_000, 30_000, 120_000]
export const START_GRACE = 10_000
export const RESTING_POLL = 2_000
export const CALL_LIMIT = 120_000
export const RESTING = new Set(["moving", "unclear"])
const MAX_OPTIONS = 64
const MAX_ASKS = 1024

export const cutTurn = (box: string): string =>
  `${box} stopped while Claude was working. Its files and conversation are kept.`

export const movedTurn = (box: string, side: "local" | "cloud"): string =>
  `${box} moved to ${side === "cloud" ? "the cloud" : "the laptop"} while this turn ran. Ask Claude to carry on.`

export const timeLimit = (box: string): string => `${box} stopped at its time limit. Start it in Sandboxes.`

export type Call = { method: string; params: Record<string, unknown> }

type Fields = Record<string, unknown>

const fields = (value: unknown): Fields | null =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Fields) : null

const child = (parent: Fields, name: string): Fields => {
  const found = fields(parent[name])
  if (found) return found
  const made: Fields = {}
  parent[name] = made
  return made
}

export const remember = <T>(set: Set<T>, value: T, cap: number): void => {
  set.add(value)
  if (set.size > cap) set.delete(set.values().next().value as T)
}

export function waitsFrom(text: string | undefined): number[] {
  if (!text) return REHOME_WAITS
  const waits = text.split(",").map((part) => Number(part) * 1000)
  return waits.length > 0 && waits.every((wait) => wait >= 0) ? waits : REHOME_WAITS
}

export function canResume(initialized: Message): "resume" | "load" | null {
  const caps = fields(fields(initialized.result)?.agentCapabilities)
  if (fields(caps?.sessionCapabilities)?.resume != null) return "resume"
  return caps?.loadSession === true ? "load" : null
}

export class Session {
  initialize: Fields | null = null
  sessionId: string | null = null
  cwd = SANDBOX_WORKSPACE
  #mode: Fields | null = null
  readonly #options = new Map<string, Fields>()
  readonly #inits = new Set<string>()
  readonly #starts = new Map<string, string | null>()
  #asks = new Set<string>()
  #oldAsks = new Set<string>()

  fromMozaic(m: Message): void {
    const params = fields(m.params)
    if (isReply(m)) {
      this.#asks.delete(idKey(m.id))
      return
    }
    if (!isRequest(m) || !params) return
    const id = idKey(m.id)
    if (m.method === "initialize") {
      this.initialize = params
      remember(this.#inits, id, MAX_ASKS)
    }
    if (m.method === "session/new" || m.method === "session/resume" || m.method === "session/load") {
      if (typeof params.cwd === "string") this.cwd = params.cwd
      const named = typeof params.sessionId === "string" ? params.sessionId : null
      this.#starts.set(id, named)
      if (this.#starts.size > MAX_ASKS) this.#starts.delete(this.#starts.keys().next().value as string)
    }
    if (m.method === "session/set_mode") this.#mode = params
    if (m.method === "session/set_config_option" && typeof params.configId === "string") {
      this.#options.delete(params.configId)
      this.#options.set(params.configId, params)
      if (this.#options.size > MAX_OPTIONS) this.#options.delete(this.#options.keys().next().value as string)
    }
  }

  fromAdapter(m: Message): boolean {
    if (isRequest(m)) {
      this.#oldAsks.delete(idKey(m.id))
      remember(this.#asks, idKey(m.id), MAX_ASKS)
      return false
    }
    if (!isReply(m)) return false
    const id = idKey(m.id)
    if (this.#starts.has(id)) {
      const named = this.#starts.get(id) ?? null
      this.#starts.delete(id)
      const result = fields(m.result)
      if (result && typeof result.sessionId === "string") this.sessionId = result.sessionId
      else if (result && named) this.sessionId = named
    }
    if (!this.#inits.delete(id)) return false
    const result = fields(m.result)
    if (!result) return false
    child(child(result, "agentCapabilities"), "sessionCapabilities").close = {}
    return true
  }

  isOldAsk(m: Message): boolean {
    return isReply(m) && this.#oldAsks.delete(idKey(m.id))
  }

  retire(): void {
    for (const id of this.#asks) remember(this.#oldAsks, id, MAX_ASKS)
    this.#asks = new Set()
    this.#inits.clear()
    this.#starts.clear()
  }

  resumeCall(how: "resume" | "load", mcpServers: unknown[] = []): Call | null {
    if (!this.sessionId) return null
    return { method: `session/${how}`, params: { sessionId: this.sessionId, cwd: this.cwd, mcpServers } }
  }

  replays(): Call[] {
    const sessionId = this.sessionId
    const calls: Call[] = []
    if (this.#mode) calls.push({ method: "session/set_mode", params: { ...this.#mode, sessionId } })
    for (const option of this.#options.values())
      calls.push({ method: "session/set_config_option", params: { ...option, sessionId } })
    return calls
  }
}
