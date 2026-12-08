import { existsSync } from "node:fs"
import { describe, expect, it } from "vitest"
import { alive, expectedChunks, inWorld, sleep, until } from "./world.ts"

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
          mcpServers: [
            { name: "mozaic-act", command: "/Applications/Mozaic.app/mozaic", args: ["mcp", "acts"], env: [] },
          ],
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

  it("stops the holder and its adapter on session/close and exits 0", { timeout: 30_000 }, () =>
    inWorld(async (world) => {
      const carrier = world.carrier("terminal-close")
      const adapter = await carrier.pid()
      const started = await carrier.request("session/new", { cwd: "/Users/someone/project", mcpServers: [] })
      const closed = await carrier.request("session/close", { sessionId: started.result?.sessionId })
      expect(closed.result).toEqual({})
      expect(await carrier.exited).toBe(0)
      await until("the holder to remove its socket", () => !existsSync(world.socket("terminal-close")))
      await until("the adapter to end", () => !alive(adapter))
      await until("the holder to end", () => world.holders().every((pid) => !alive(pid)))
      expect(world.holderLog("terminal-close")).toContain("the carrier asked")
    }),
  )

  it(
    "answers the prompt with an error when the holder dropped output while the link was down",
    { timeout: 40_000 },
    () =>
      inWorld(async (world) => {
        const carrier = world.carrier("terminal-gap", ["--silent-after", "2"])
        await carrier.initialize()
        const started = await carrier.request("session/new", { cwd: "/Users/someone/project", mcpServers: [] })
        const turn = carrier.request("session/prompt", {
          sessionId: started.result?.sessionId,
          prompt: [{ type: "text", text: "flood 20" }],
        })
        await sleep(300)
        world.order("hang")
        const done = await turn
        expect(done.error?.message).toBe(
          "Some of Claude's output was lost while the link to box1 was down. Its work in the sandbox is kept.",
        )
        expect(world.carrierLog("terminal-gap")).toContain("a gap")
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
