import { type ChildProcessWithoutNullStreams, execFile, spawn } from "node:child_process"
import { createHash } from "node:crypto"
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { createInterface } from "node:readline"
import { fileURLToPath } from "node:url"

const repo = fileURLToPath(new URL("../../../", import.meta.url))
export const fakes = join(repo, "fixtures", "ds9")
const carrierBundle = join(repo, "extensions", "ds9", "link", "carrier.mjs")
export const BOX = "box1"

export type Moved = { code: number; said: Record<string, unknown> }

export type Reply = {
  result?: Record<string, unknown> & { _meta?: Record<string, unknown> }
  error?: { message: string }
}

const keyOf = (terminal: string): string => createHash("sha256").update(terminal).digest("hex").slice(0, 16)
export const sleep = (ms: number): Promise<void> => new Promise((done) => setTimeout(done, ms))

export async function until(what: string, test: () => boolean, ms = 10_000): Promise<void> {
  const deadline = Date.now() + ms
  while (!test()) {
    if (Date.now() > deadline) throw new Error(`timed out waiting for ${what}`)
    await sleep(50)
  }
}

export const alive = (pid: number): boolean => {
  try {
    process.kill(pid, 0)
    return true
  } catch {
    return false
  }
}

const live = new Set<World>()

const killed = (pid: number): void => {
  for (const target of [-pid, pid])
    try {
      process.kill(target, "SIGKILL")
    } catch {}
}

process.once("exit", () => {
  for (const world of live) world.killNow()
})

export class World {
  readonly root = mkdtempSync(join(tmpdir(), "mozaic-ds9-"))
  readonly sandboxes = join(this.root, "sandboxes")
  readonly state = join(this.root, "state")
  readonly logs = join(this.root, "logs")
  readonly home = join(this.sandboxes, BOX, "local", "home")
  readonly carriers: Carrier[] = []

  constructor() {
    live.add(this)
    mkdirSync(join(this.home, "workspace"), { recursive: true })
    mkdirSync(join(this.state, "boxes"), { recursive: true })
    mkdirSync(join(this.root, "bin"))
    for (const fake of ["sbx", "ds9"]) {
      const wrapper = join(this.root, "bin", fake)
      writeFileSync(
        wrapper,
        `#!/bin/sh\nexport MOZAIC_DS9_FAKE_ROOT='${this.sandboxes}'\nexec node '${join(fakes, `${fake}.mjs`)}' "$@"\n`,
      )
      chmodSync(wrapper, 0o755)
    }
  }

  macLog(name: string): string {
    const file = join(this.root, `${name}.mcp.log`)
    return existsSync(file) ? readFileSync(file, "utf8") : ""
  }

  saveSide(side: string, network?: string): void {
    writeFileSync(join(this.state, "boxes", `${BOX}.json`), JSON.stringify({ side, state: "running", network }))
  }

  saveState(side: string, state: string): void {
    writeFileSync(join(this.state, "boxes", `${BOX}.json`), JSON.stringify({ side, state }))
  }

  homeOn(side: string): string {
    return join(this.sandboxes, BOX, side, "home")
  }

  holdersOn(side: string): number[] {
    const file = join(this.sandboxes, BOX, side, "detached")
    return existsSync(file) ? readFileSync(file, "utf8").split("\n").filter(Boolean).map(Number) : []
  }

  ds9(args: string[]): Promise<Moved> {
    return new Promise((done) => {
      execFile(
        "node",
        [join(fakes, "ds9.mjs"), ...args],
        { env: { PATH: process.env.PATH, MOZAIC_DS9_FAKE_ROOT: this.sandboxes } },
        (error, stdout) => {
          const code = error ? Number((error as { code?: unknown }).code ?? 1) : 0
          done({ code, said: JSON.parse(stdout.trim().split("\n").pop() || "{}") })
        },
      )
    })
  }

  move(to: "cloud" | "local", order?: "refuse" | "unclear" | "fail-after"): Promise<Moved> {
    if (order) writeFileSync(join(this.sandboxes, BOX, "move"), order)
    return this.ds9(["move", BOX, "--to", to, "--json"])
  }

  order(what: "drop" | "hang" | "stop"): void {
    writeFileSync(join(this.sandboxes, BOX, "control"), what)
  }

  breakStart(): void {
    writeFileSync(join(this.sandboxes, BOX, "local", "broken"), "")
  }

  mendStart(): void {
    rmSync(join(this.sandboxes, BOX, "local", "broken"), { force: true })
  }

  carrier(
    terminal: string,
    more: string[] = [],
    adapter: string[] = [],
    command: string[] = ["node", join(fakes, "adapter.mjs"), ...adapter],
  ): Carrier {
    const args = [
      carrierBundle,
      ...["--box", BOX, "--state", this.state, "--logs", this.logs],
      ...["--sbx", join(this.root, "bin", "sbx"), "--ds9", join(this.root, "bin", "ds9"), "--idle", "1"],
      ...more,
      "--",
      ...command,
    ]
    const carrier = new Carrier(
      spawn("node", args, { env: { ...process.env, MOZAIC_TERMINAL: terminal }, detached: true }),
    )
    this.carriers.push(carrier)
    return carrier
  }

  socket(terminal: string): string {
    return join(this.home, ".mozaic", "ds9", "sessions", `${keyOf(terminal)}.sock`)
  }

  carrierLog(terminal: string): string {
    return readFileSync(join(this.logs, `${keyOf(terminal)}.log`), "utf8")
  }

  holderLog(terminal: string): string {
    return readFileSync(join(this.home, ".mozaic", "ds9", "logs", `${keyOf(terminal)}.log`), "utf8")
  }

  holders(): number[] {
    const file = join(this.sandboxes, BOX, "local", "detached")
    return existsSync(file) ? readFileSync(file, "utf8").split("\n").filter(Boolean).map(Number) : []
  }

  killHolders(): void {
    for (const pid of this.holders())
      try {
        process.kill(-pid, "SIGKILL")
      } catch {}
  }

  pids(): number[] {
    return ["local", "cloud"].flatMap((side) => {
      const file = join(this.sandboxes, BOX, side, "pids")
      return existsSync(file) ? readFileSync(file, "utf8").split("\n").filter(Boolean).map(Number) : []
    })
  }

  killNow(): void {
    for (const carrier of this.carriers) if (carrier.child.pid) killed(carrier.child.pid)
    for (const pid of this.pids()) killed(pid)
  }

  async end(): Promise<void> {
    const pids = this.pids()
    this.killNow()
    await until("every fake process to end", () => pids.every((pid) => !alive(pid)))
    await until("every carrier to end", () =>
      this.carriers.every((carrier) => carrier.child.exitCode !== null || carrier.child.signalCode !== null),
    )
    live.delete(this)
    rmSync(this.root, { recursive: true, force: true })
  }
}

export class Carrier {
  readonly child: ChildProcessWithoutNullStreams
  readonly chunks: string[] = []
  readonly heard: Record<string, unknown>[] = []
  readonly exited: Promise<number | null>
  stderr = ""
  readonly #waiting = new Map<number, (reply: Reply) => void>()
  #next = 1

  constructor(child: ChildProcessWithoutNullStreams) {
    this.child = child
    this.exited = new Promise((done) => child.on("exit", (code) => done(code)))
    child.stderr.on("data", (chunk: Buffer) => {
      this.stderr += chunk.toString("utf8")
    })
    createInterface({ input: child.stdout }).on("line", (line) => {
      const message = JSON.parse(line)
      if (message.params?.update?.sessionUpdate !== "agent_message_chunk") this.heard.push(message)
      if (message.method === "session/update") {
        const text = message.params?.update?.content?.text
        if (typeof text === "string") this.chunks.push(text)
        return
      }
      this.#waiting.get(message.id)?.(message)
      this.#waiting.delete(message.id)
    })
  }

  request(method: string, params: Record<string, unknown> = {}): Promise<Reply> {
    const id = this.#next++
    this.child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`)
    return new Promise((done) => this.#waiting.set(id, done))
  }

  asks(): Record<string, unknown>[] {
    return this.heard.filter((message) => message.method === "session/request_permission")
  }

  answer(id: unknown, result: Record<string, unknown>): void {
    this.child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, result })}\n`)
  }

  notify(method: string, params: Record<string, unknown> = {}): void {
    this.child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", method, params })}\n`)
  }

  initialize(): Promise<Reply> {
    return this.request("initialize", { protocolVersion: 1, clientCapabilities: {} })
  }

  async pid(): Promise<number> {
    return Number((await this.initialize()).result?._meta?.pid)
  }
}

export const expectedChunks = (count: number): string[] =>
  Array.from({ length: count }, (_, at) => `chunk ${at} of the zebra reply`)

export async function inWorld(test: (world: World) => Promise<void>): Promise<void> {
  const world = new World()
  try {
    await test(world)
  } finally {
    await world.end()
  }
}
