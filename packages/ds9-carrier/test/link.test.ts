import { type ChildProcessWithoutNullStreams, spawn } from "node:child_process"
import { createHash } from "node:crypto"
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { createInterface } from "node:readline"
import { fileURLToPath } from "node:url"
import { describe, expect, it } from "vitest"

const repo = fileURLToPath(new URL("../../../", import.meta.url))
const fakes = join(repo, "fixtures", "ds9")
const carrierBundle = join(repo, "packages", "ds9-carrier", "bundle", "carrier.mjs")
const BOX = "box1"

type Reply = { result?: Record<string, unknown> & { _meta?: Record<string, unknown> }; error?: { message: string } }

const keyOf = (terminal: string): string => createHash("sha256").update(terminal).digest("hex").slice(0, 16)
const sleep = (ms: number): Promise<void> => new Promise((done) => setTimeout(done, ms))

async function until(what: string, test: () => boolean, ms = 10_000): Promise<void> {
  const deadline = Date.now() + ms
  while (!test()) {
    if (Date.now() > deadline) throw new Error(`timed out waiting for ${what}`)
    await sleep(50)
  }
}

const alive = (pid: number): boolean => {
  try {
    process.kill(pid, 0)
    return true
  } catch {
    return false
  }
}

class World {
  readonly root = mkdtempSync(join(tmpdir(), "mozaic-ds9-"))
  readonly sandboxes = join(this.root, "sandboxes")
  readonly state = join(this.root, "state")
  readonly logs = join(this.root, "logs")
  readonly home = join(this.sandboxes, BOX, "local", "home")
  readonly carriers: Carrier[] = []

  constructor() {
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

  saveSide(side: string): void {
    writeFileSync(join(this.state, "boxes", `${BOX}.json`), JSON.stringify({ side, state: "running" }))
  }

  order(what: "drop" | "hang"): void {
    writeFileSync(join(this.sandboxes, BOX, "control"), what)
  }

  carrier(terminal: string, more: string[] = []): Carrier {
    const args = [
      carrierBundle,
      ...["--box", BOX, "--state", this.state, "--logs", this.logs],
      ...["--sbx", join(this.root, "bin", "sbx"), "--ds9", join(this.root, "bin", "ds9"), "--idle", "1"],
      ...more,
      "--",
      "node",
      join(fakes, "adapter.mjs"),
    ]
    const carrier = new Carrier(spawn("node", args, { env: { ...process.env, MOZAIC_TERMINAL: terminal } }))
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

  pids(): number[] {
    const file = join(this.sandboxes, BOX, "local", "pids")
    return existsSync(file) ? readFileSync(file, "utf8").split("\n").filter(Boolean).map(Number) : []
  }

  async end(): Promise<void> {
    for (const carrier of this.carriers) carrier.child.kill("SIGKILL")
    const pids = this.pids()
    for (const pid of pids)
      for (const target of [-pid, pid])
        try {
          process.kill(target, "SIGKILL")
        } catch {}
    await until("every fake process to end", () => pids.every((pid) => !alive(pid)))
    await until("every carrier to end", () =>
      this.carriers.every((carrier) => carrier.child.exitCode !== null || carrier.child.signalCode !== null),
    )
    rmSync(this.root, { recursive: true, force: true })
  }
}

class Carrier {
  readonly child: ChildProcessWithoutNullStreams
  readonly chunks: string[] = []
  readonly #waiting = new Map<number, (reply: Reply) => void>()
  #next = 1

  constructor(child: ChildProcessWithoutNullStreams) {
    this.child = child
    createInterface({ input: child.stdout }).on("line", (line) => {
      const message = JSON.parse(line)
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

  async pid(): Promise<number> {
    const reply = await this.request("initialize", { protocolVersion: 1, clientCapabilities: {} })
    return Number(reply.result?._meta?.pid)
  }
}

const expectedChunks = (count: number): string[] =>
  Array.from({ length: count }, (_, at) => `chunk ${at} of the zebra reply`)

async function inWorld(test: (world: World) => Promise<void>): Promise<void> {
  const world = new World()
  try {
    await test(world)
  } finally {
    await world.end()
  }
}

describe.concurrent("the link through the fakes", () => {
  it(
    "carries a turn through two link drops and a hang without losing or repeating a line",
    {
      timeout: 40_000,
    },
    () =>
      inWorld(async (world) => {
        world.saveSide("local")
        const carrier = world.carrier("terminal-drops", ["--silent-after", "3"])
        await carrier.pid()
        const started = await carrier.request("session/new", {
          cwd: "/Users/someone/project",
          mcpServers: [{ name: "mozaic", command: "/Applications/Mozaic.app/mozaic", args: ["mcp"], env: [] }],
        })
        expect(started.result?._meta).toEqual({ cwd: "/home/agent/workspace", mcpServers: [] })
        const turn = carrier.request("session/prompt", {
          sessionId: started.result?.sessionId,
          prompt: [{ type: "text", text: "stream 8" }],
        })
        await sleep(1000)
        world.order("drop")
        await sleep(1500)
        world.order("drop")
        await sleep(1500)
        world.order("hang")
        const done = await turn
        expect(done.result?.stopReason).toBe("end_turn")
        expect(carrier.chunks).toEqual(expectedChunks(80))
        const log = world.carrierLog("terminal-drops")
        expect(log.match(/the link to box1 closed/g)?.length).toBeGreaterThanOrEqual(3)
        expect(log).toContain("replacing the link: nothing heard")
      }),
  )

  it(
    "restarts the adapter for a new carrier generation and keeps it for a dropped link",
    {
      timeout: 30_000,
    },
    () =>
      inWorld(async (world) => {
        const first = world.carrier("terminal-gen")
        const adapter = await first.pid()
        world.order("drop")
        await until("a second attach", () => (world.carrierLog("terminal-gen").match(/attached;/g)?.length ?? 0) >= 2)
        expect(await first.pid()).toBe(adapter)
        first.child.kill("SIGKILL")
        const second = world.carrier("terminal-gen")
        const restarted = await second.pid()
        expect(restarted).not.toBe(adapter)
        await until("the first adapter to end", () => !alive(adapter))
        expect(world.holderLog("terminal-gen")).toContain("a new carrier generation")
      }),
  )

  it("ends the holder and its adapter after its idle time with no carrier", { timeout: 30_000 }, () =>
    inWorld(async (world) => {
      const carrier = world.carrier("terminal-idle", ["--idle", "0.02"])
      const adapter = await carrier.pid()
      expect(existsSync(world.socket("terminal-idle"))).toBe(true)
      carrier.child.kill("SIGKILL")
      await until("the holder to remove its socket", () => !existsSync(world.socket("terminal-idle")))
      await until("the adapter to end", () => !alive(adapter))
      expect(world.holderLog("terminal-idle")).toContain("no carrier for 0.02 minutes")
    }),
  )

  it("logs methods and sizes but no prompt or reply text", { timeout: 30_000 }, () =>
    inWorld(async (world) => {
      const carrier = world.carrier("terminal-quiet")
      await carrier.pid()
      const started = await carrier.request("session/new", { cwd: "/Users/someone/project", mcpServers: [] })
      const done = await carrier.request("session/prompt", {
        sessionId: started.result?.sessionId,
        prompt: [{ type: "text", text: "stream 0.5 about the purple elephants" }],
      })
      expect(done.result?.stopReason).toBe("end_turn")
      expect(carrier.chunks).toEqual(expectedChunks(5))
      for (const log of [world.carrierLog("terminal-quiet"), world.holderLog("terminal-quiet")]) {
        expect(log).toContain("session/prompt")
        expect(log).not.toMatch(/purple|elephants|zebra/)
      }
    }),
  )
})
