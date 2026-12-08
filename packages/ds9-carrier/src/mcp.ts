import { type ChildProcess, spawn } from "node:child_process"
import { errorReply, idKey, isReply, isRequest, type Message, message, summary } from "./acp.ts"
import { MAX_LINE } from "./frames.ts"
import { eachLine } from "./lines.ts"
import { judged, OFFERED_SERVERS, SANDBOX_INSTRUCTIONS, shaped } from "./policy.ts"

export const MCP_IDLE = 300_000
export const MCP_HOLD = 60_000
const MAX_CHANNELS = 16
const MAX_PENDING = 1024
const MAX_QUEUED = 256
const MAX_HELD = 64
const WRITE_CAP = 16 * 1024 * 1024
const OWN = "mozaic-ds9-mcp-"

export type Shim = { name: string; command: string; args: string[]; env: never[] }
export type ToSandbox = { ch: "mcp"; id: string; line: string } | { ch: "mcp-close"; id: string }

export type ReachOptions = {
  free: Set<string>
  send: (frame: ToSandbox) => boolean
  log: (text: string) => void
  started: () => boolean
  idleMs?: number
  holdMs?: number
}

type Given = { command: string; args: string[]; env: Record<string, string> }
type Asked = { method: string }
type Channel = {
  id: string
  server: string
  given: Given
  child: ChildProcess | null
  init: unknown
  pending: Map<string, Asked>
  own: string | null
  queue: string[]
  idle: ReturnType<typeof setTimeout> | undefined
}
type Held = { channel: string; m: Message; text: string; timer: ReturnType<typeof setTimeout> }

type Fields = Record<string, unknown>

const fields = (value: unknown): Fields | null =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Fields) : null

export const shim = (link: string, key: string, name: string): Shim => ({
  name,
  command: "node",
  args: [`${link}/attach.mjs`, "mcp", key, name],
  env: [],
})

function givenFrom(server: Fields): Given | null {
  if (typeof server.command !== "string") return null
  const args = Array.isArray(server.args) ? server.args.filter((arg): arg is string => typeof arg === "string") : []
  const env: Record<string, string> = {}
  for (const pair of Array.isArray(server.env) ? server.env : []) {
    const named = fields(pair)
    if (named && typeof named.name === "string" && typeof named.value === "string") env[named.name] = named.value
  }
  return { command: server.command, args, env }
}

export class Reach {
  readonly #options: ReachOptions
  readonly #idleMs: number
  readonly #holdMs: number
  readonly #link: string
  readonly #key: string
  #given = new Map<string, Given>()
  #shims: Shim[] = []
  readonly #channels = new Map<string, Channel>()
  #held: Held[] = []
  #count = 0

  constructor(link: string, key: string, options: ReachOptions) {
    this.#link = link
    this.#key = key
    this.#options = options
    this.#idleMs = options.idleMs ?? MCP_IDLE
    this.#holdMs = options.holdMs ?? MCP_HOLD
  }

  get shims(): Shim[] {
    return this.#shims
  }

  rewrite(servers: unknown): Shim[] {
    this.#given = new Map()
    for (const server of Array.isArray(servers) ? servers : []) {
      const named = fields(server)
      const name = named?.name
      if (!named || typeof name !== "string" || !OFFERED_SERVERS.has(name)) continue
      const given = givenFrom(named)
      if (given) this.#given.set(name, given)
    }
    this.#shims = [...this.#given.keys()].map((name) => shim(this.#link, this.#key, name))
    return this.#shims
  }

  open(id: string, server: string): void {
    if (this.#channels.has(id)) return
    const given = this.#given.get(server)
    if (!given || this.#channels.size >= MAX_CHANNELS) {
      this.#options.log(`refused a tool channel to ${server.slice(0, 40)}`)
      this.#options.send({ ch: "mcp-close", id })
      return
    }
    const channel: Channel = {
      id,
      server,
      given,
      child: null,
      init: null,
      pending: new Map(),
      own: null,
      queue: [],
      idle: undefined,
    }
    this.#channels.set(id, channel)
    this.#options.log(`a tool channel opened for ${server}`)
    this.#start(channel)
  }

  line(id: string, text: string): void {
    const channel = this.#channels.get(id)
    if (!channel) {
      this.#options.send({ ch: "mcp-close", id })
      return
    }
    const m = message(text)
    if (!m || isReply(m)) return
    const verdict = judged(m, this.#options.free)
    if (verdict.kind === "drop") return
    if (verdict.kind === "answer") {
      this.#options.log(`refused the sandbox's ${summary(m, text.length)}`)
      if (verdict.error !== undefined) this.#answer(channel, errorReply(m.id, verdict.error))
      else this.#answer(channel, JSON.stringify({ jsonrpc: "2.0", id: m.id, result: verdict.result }))
      return
    }
    if (verdict.kind === "call" && !this.#options.started()) {
      this.#hold(channel, m, text)
      return
    }
    if (m.method === "initialize") channel.init = m.params
    this.#forward(channel, m, text)
  }

  closed(id: string): void {
    const channel = this.#channels.get(id)
    if (!channel) return
    this.#channels.delete(id)
    this.#stopServer(channel, "its shim closed")
    this.#held = this.#held.filter((held) => {
      if (held.channel !== id) return true
      clearTimeout(held.timer)
      return false
    })
  }

  sessionKnown(): void {
    if (this.#held.length === 0) return
    const held = this.#held
    this.#held = []
    this.#options.log(`the session started; passing ${held.length} held call(s)`)
    for (const call of held) {
      clearTimeout(call.timer)
      const channel = this.#channels.get(call.channel)
      if (channel) this.#forward(channel, call.m, call.text)
    }
  }

  stop(): void {
    for (const held of this.#held) clearTimeout(held.timer)
    this.#held = []
    for (const channel of this.#channels.values()) this.#stopServer(channel, "the carrier is done with it")
    this.#channels.clear()
  }

  #hold(channel: Channel, m: Message, text: string): void {
    if (this.#held.length >= MAX_HELD) {
      this.#answer(channel, errorReply(m.id, "Too many of Mozaic's tools are waiting for the session to start."))
      return
    }
    this.#options.log(`holding ${summary(m, text.length)} until the session starts`)
    const timer = setTimeout(() => {
      this.#held = this.#held.filter((held) => held.timer !== timer)
      this.#options.log(`refused ${summary(m, text.length)}: the session didn't start`)
      const seconds = Math.round(this.#holdMs / 1000)
      this.#answer(
        channel,
        errorReply(m.id, `Mozaic's tools wait for the session to start, and it didn't within ${seconds} s.`),
      )
    }, this.#holdMs)
    this.#held.push({ channel: channel.id, m, text, timer })
  }

  #forward(channel: Channel, m: Message, text: string): void {
    if (isRequest(m)) {
      if (channel.pending.size >= MAX_PENDING) {
        this.#answer(channel, errorReply(m.id, "Too many calls to Mozaic's tools are waiting."))
        return
      }
      if (channel.pending.has(idKey(m.id))) {
        this.#answer(channel, errorReply(m.id, "A call with that id is still waiting."))
        return
      }
      channel.pending.set(idKey(m.id), { method: String(m.method) })
      if (m.method === "tools/call") this.#options.log(`passing ${summary(m, text.length)}`)
    }
    if (!channel.child && !isRequest(m)) return
    if (!channel.child) this.#start(channel, m.method !== "initialize")
    this.#touch(channel)
    if (channel.own !== null) {
      if (channel.queue.length >= MAX_QUEUED) {
        if (isRequest(m)) this.#fail(channel, m.id, "Too many calls to Mozaic's tools are waiting.")
        return
      }
      channel.queue.push(text)
      return
    }
    this.#write(channel, text)
  }

  #write(channel: Channel, text: string): void {
    const stdin = channel.child?.stdin
    if (!stdin || stdin.destroyed) return
    if (stdin.writableLength > WRITE_CAP) {
      this.#stopServer(channel, "it isn't reading what's written to it")
      return
    }
    stdin.write(`${text}\n`)
  }

  #start(channel: Channel, handshake = false): void {
    const { command, args, env } = channel.given
    const child = spawn(command, args, {
      env: { ...process.env, ...env, MOZAIC_MCP_INSTRUCTIONS: SANDBOX_INSTRUCTIONS },
      stdio: ["pipe", "pipe", "ignore"],
    })
    channel.child = child
    channel.own = null
    this.#options.log(`started the ${channel.server} tool server, pid ${child.pid ?? "none"}`)
    child.stdin?.on("error", () => {})
    if (child.stdout)
      eachLine(child.stdout, MAX_LINE, {
        line: (line) => {
          if (channel.child === child) this.#fromServer(channel, line)
        },
        oversize: (bytes) => this.#options.log(`dropped a tool server line of ${bytes} bytes, over the 8 MB limit`),
      })
    const gone = (how: string): void => {
      if (channel.child !== child) return
      this.#serverGone(channel, how)
    }
    child.on("error", (error) => {
      if (child.pid === undefined) gone(`didn't start: ${error.message}`)
    })
    child.on("exit", (code, signal) => gone(`exited ${code ?? signal}`))
    if (handshake && channel.init !== null) {
      this.#count += 1
      channel.own = idKey(`${OWN}${this.#count}`)
      this.#write(
        channel,
        JSON.stringify({ jsonrpc: "2.0", id: `${OWN}${this.#count}`, method: "initialize", params: channel.init }),
      )
    }
  }

  #fromServer(channel: Channel, line: string): void {
    const m = message(line)
    if (!m || !isReply(m)) return
    const key = idKey(m.id)
    if (key === channel.own) {
      channel.own = null
      if (m.error !== undefined) {
        this.#stopServer(channel, "it didn't start again")
        return
      }
      this.#write(channel, JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized" }))
      const queued = channel.queue
      channel.queue = []
      for (const text of queued) this.#write(channel, text)
      return
    }
    const asked = channel.pending.get(key)
    if (!asked) return
    channel.pending.delete(key)
    this.#touch(channel)
    const text = JSON.stringify(shaped(asked.method, m, this.#options.free))
    if (!this.#options.send({ ch: "mcp", id: channel.id, line: text })) {
      this.#options.log(`an answer of ${text.length} bytes is too large for the link`)
      this.#answer(channel, errorReply(m.id, "That answer is too large to send to the sandbox."))
    }
  }

  #answer(channel: Channel, text: string): void {
    this.#options.send({ ch: "mcp", id: channel.id, line: text })
  }

  #fail(channel: Channel, id: unknown, why: string): void {
    channel.pending.delete(idKey(id))
    this.#answer(channel, errorReply(id, why))
  }

  #touch(channel: Channel): void {
    clearTimeout(channel.idle)
    channel.idle = setTimeout(
      () => this.#stopServer(channel, `after ${Math.round(this.#idleMs / 1000)} s without a call`),
      this.#idleMs,
    )
  }

  #serverGone(channel: Channel, how: string): void {
    this.#options.log(`the ${channel.server} tool server ${how}`)
    channel.child = null
    channel.own = null
    clearTimeout(channel.idle)
    const waiting = [...channel.pending.keys()]
    for (const key of waiting) this.#fail(channel, JSON.parse(key), "Mozaic's tools stopped. Try again.")
    channel.queue = []
  }

  #stopServer(channel: Channel, why: string): void {
    const child = channel.child
    clearTimeout(channel.idle)
    if (!child) return
    this.#options.log(`stopped the ${channel.server} tool server ${why}`)
    this.#serverGone(channel, "was stopped")
    child.kill("SIGTERM")
    setTimeout(() => child.kill("SIGKILL"), 3000).unref()
  }
}
