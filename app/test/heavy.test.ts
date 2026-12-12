import { type ChildProcess, spawn, spawnSync } from "node:child_process"
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import path from "node:path"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

const heavy = path.join(import.meta.dirname, "../../scripts/heavy")

let home: string

beforeEach(() => {
  home = mkdtempSync(path.join(tmpdir(), "mz-heavy-"))
})

afterEach(() => {
  rmSync(home, { recursive: true, force: true })
})

const environment = (extra: Record<string, string> = {}) => {
  const { MOZAIC_HEAVY_HELD: _held, MOZAIC_HEAVY_SLOTS: _slots, ...rest } = process.env
  return { ...rest, HOME: home, MOZAIC_HEAVY_LOCKS: path.join(home, "lock"), ...extra }
}

const holdFor = (seconds: number, extra: Record<string, string>) =>
  spawn(heavy, ["sh", "-c", `touch "${path.join(home, "holding")}"; sleep ${seconds}`], {
    env: environment(extra),
    stdio: "ignore",
    detached: true,
  })

const stop = (command: ChildProcess) => {
  if (command.pid !== undefined) process.kill(-command.pid)
}

const waitUntilHolding = async () => {
  for (let attempt = 0; attempt < 400; attempt++) {
    if (existsSync(path.join(home, "holding"))) return
    await new Promise((resolve) => setTimeout(resolve, 50))
  }
  throw new Error("the first command never took its slot")
}

const secondRunsWithin = async (extra: Record<string, string>, milliseconds: number) => {
  const first = holdFor(15, extra)
  await waitUntilHolding()
  const second = spawn(heavy, ["true"], { env: environment(extra), stdio: "ignore" })
  const ran = await Promise.race([
    new Promise<boolean>((resolve) => second.on("exit", () => resolve(true))),
    new Promise<boolean>((resolve) => setTimeout(() => resolve(false), milliseconds)),
  ])
  stop(first)
  second.kill()
  return ran
}

vi.setConfig({ testTimeout: 30_000 })

describe("scripts/heavy's slots", () => {
  it("runs the command and passes its exit status", () => {
    expect(spawnSync(heavy, ["sh", "-c", "exit 3"], { env: environment() }).status).toBe(3)
  })

  it("makes a second command wait while the one slot is taken", async () => {
    expect(await secondRunsWithin({}, 1500)).toBe(false)
  })

  it("lets a second command run beside the first with two slots from the environment", async () => {
    expect(await secondRunsWithin({ MOZAIC_HEAVY_SLOTS: "2" }, 10_000)).toBe(true)
  })

  it("reads the slot count from the build-slots file when the environment has none", async () => {
    mkdirSync(path.join(home, ".config/mozaic"), { recursive: true })
    writeFileSync(path.join(home, ".config/mozaic/build-slots"), "2\n")
    expect(await secondRunsWithin({}, 10_000)).toBe(true)
  })

  it("prefers the environment over the file", async () => {
    mkdirSync(path.join(home, ".config/mozaic"), { recursive: true })
    writeFileSync(path.join(home, ".config/mozaic/build-slots"), "2\n")
    expect(await secondRunsWithin({ MOZAIC_HEAVY_SLOTS: "1" }, 1500)).toBe(false)
  })

  it("falls back to one slot when the count isn't a positive number", async () => {
    expect(await secondRunsWithin({ MOZAIC_HEAVY_SLOTS: "lots" }, 1500)).toBe(false)
  })

  it("keeps its parent's slot when run inside another heavy command", () => {
    const inner = `${heavy} sh -c 'echo $MOZAIC_BUILD_JOBS'`
    const ran = spawnSync(heavy, ["sh", "-c", inner], { env: environment(), encoding: "utf8" })
    expect(ran.stdout.trim()).toBe("3")
  })
})
