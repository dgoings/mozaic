import { describe, expect, it } from "vitest"
import { expectedChunks, inWorld, sleep, until } from "./world.ts"

const cutTurn = "box1 stopped while Claude was working. Its files and conversation are kept."

describe.concurrent("rehoming through the fakes", () => {
  it(
    "cuts the turn a stopped box was running and continues the conversation in a new holder",
    { timeout: 40_000 },
    () =>
      inWorld(async (world) => {
        world.saveSide("local")
        const carrier = world.carrier("terminal-stopped")
        const init = await carrier.initialize()
        expect(init.result?.agentCapabilities).toMatchObject({ sessionCapabilities: { resume: {}, close: {} } })
        const firstAdapter = Number(init.result?._meta?.pid)
        const started = await carrier.request("session/new", { cwd: "/Users/someone/project", mcpServers: [] })
        const sessionId = started.result?.sessionId
        await carrier.request("session/set_mode", { sessionId, modeId: "plan" })
        await carrier.request("session/set_config_option", { sessionId, configId: "model", value: "opus" })
        const turn = carrier.request("session/prompt", { sessionId, prompt: [{ type: "text", text: "stream 5" }] })
        await sleep(800)
        world.order("stop")
        const cut = await turn
        expect(cut.error?.message).toBe(cutTurn)
        const next = await carrier.request("session/prompt", {
          sessionId,
          prompt: [{ type: "text", text: "stream 0.3" }],
        })
        expect(next.result?.stopReason).toBe("end_turn")
        expect(next.result?._meta).toMatchObject({ sessionId, mode: "plan", config: { model: "opus" } })
        expect(next.result?._meta?.pid).not.toBe(firstAdapter)
        expect(world.carrierLog("terminal-stopped")).toContain("started box1")
      }),
  )

  it("loads an adapter that can't resume, and its replayed history never reaches Mozaic", { timeout: 40_000 }, () =>
    inWorld(async (world) => {
      world.saveSide("local")
      const carrier = world.carrier("terminal-load", [], ["--no-resume"])
      await carrier.initialize()
      const started = await carrier.request("session/new", { cwd: "/Users/someone/project", mcpServers: [] })
      const sessionId = started.result?.sessionId
      const first = await carrier.request("session/prompt", {
        sessionId,
        prompt: [{ type: "text", text: "stream 0.3" }],
      })
      expect(first.result?.stopReason).toBe("end_turn")
      world.killHolders()
      let next = await carrier.request("session/prompt", { sessionId, prompt: [{ type: "text", text: "stream 0.3" }] })
      if (next.error) {
        expect(next.error.message).toBe(cutTurn)
        next = await carrier.request("session/prompt", { sessionId, prompt: [{ type: "text", text: "stream 0.3" }] })
      }
      expect(next.result?.stopReason).toBe("end_turn")
      expect(next.result?._meta).toMatchObject({ sessionId })
      expect(carrier.chunks).toEqual([...expectedChunks(3), ...expectedChunks(3)])
      expect(world.carrierLog("terminal-load")).toContain("session/load")
    }),
  )

  it(
    "keeps a started conversation after three failed rehomes, and tries again on the next prompt",
    { timeout: 30_000 },
    () =>
      inWorld(async (world) => {
        world.saveSide("local")
        const carrier = world.carrier("terminal-parked", ["--rehome-waits", "0.2,0.2,0.2"])
        await carrier.initialize()
        const started = await carrier.request("session/new", { cwd: "/Users/someone/project", mcpServers: [] })
        const sessionId = started.result?.sessionId
        world.breakStart()
        world.order("stop")
        await until("the carrier to wait for a prompt", () =>
          world.carrierLog("terminal-parked").includes("waiting for a prompt"),
        )
        expect(carrier.child.exitCode).toBeNull()
        const refused = await carrier.request("session/prompt", {
          sessionId,
          prompt: [{ type: "text", text: "stream 0.3" }],
        })
        expect(refused.error?.message).toContain("box1")
        expect(carrier.child.exitCode).toBeNull()
        world.mendStart()
        const next = await carrier.request("session/prompt", {
          sessionId,
          prompt: [{ type: "text", text: "stream 0.3" }],
        })
        expect(next.result?.stopReason).toBe("end_turn")
        expect(next.result?._meta).toMatchObject({ sessionId })
      }),
  )

  it("exits 75 with the reason after three failed rehomes before a session started", { timeout: 30_000 }, () =>
    inWorld(async (world) => {
      world.saveSide("local")
      const carrier = world.carrier("terminal-fail", ["--rehome-waits", "0.2,0.2,0.2"])
      await carrier.initialize()
      world.breakStart()
      world.order("stop")
      expect(await carrier.exited).toBe(75)
      expect(carrier.stderr).toContain("box1")
      expect(world.carrierLog("terminal-fail").match(/a rehome failed/g)?.length).toBe(4)
    }),
  )

  it("refuses a prompt at once while the link is down and the buffer is full", { timeout: 30_000 }, () =>
    inWorld(async (world) => {
      world.saveSide("local")
      const carrier = world.carrier("terminal-full")
      await carrier.initialize()
      world.breakStart()
      world.order("stop")
      await until("a failed rehome", () => world.carrierLog("terminal-full").includes("a rehome failed"))
      for (let at = 0; at < 50_000; at += 1) carrier.notify("fake/nudge", { at })
      const refused = await carrier.request("session/prompt", { prompt: [{ type: "text", text: "stream 1" }] })
      expect(refused.error?.message).toContain("fill the buffer")
    }),
  )
})
