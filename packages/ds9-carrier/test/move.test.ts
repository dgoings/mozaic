import { existsSync } from "node:fs"
import { describe, expect, it } from "vitest"
import { alive, type Carrier, expectedChunks, inWorld, sleep, until, type World } from "./world.ts"

const movedToCloud = "box1 moved to the cloud while this turn ran. Ask Claude to carry on."
const cutTurn = "box1 stopped while Claude was working. Its files and conversation are kept."
const timeLimit = "box1 stopped at its time limit. Start it in Sandboxes."

const say = (text: string) => ({ prompt: [{ type: "text", text }] })

async function started(
  world: World,
  terminal: string,
  options = true,
): Promise<{ carrier: Carrier; sessionId: unknown }> {
  const carrier = world.carrier(terminal)
  await carrier.initialize()
  const made = await carrier.request("session/new", { cwd: "/Users/someone/project", mcpServers: [] })
  const sessionId = made.result?.sessionId
  if (options) {
    await carrier.request("session/set_mode", { sessionId, modeId: "plan" })
    await carrier.request("session/set_config_option", { sessionId, configId: "model", value: "opus" })
  }
  return { carrier, sessionId }
}

const settled = (promise: Promise<unknown>): (() => boolean) => {
  let done = false
  void promise.then(() => {
    done = true
  })
  return () => done
}

describe.concurrent("a sandbox moving while its sessions run", () => {
  it(
    "waits out a move, cuts the turn with the move's reason, and carries on in the same conversation in the cloud",
    { timeout: 40_000 },
    () =>
      inWorld(async (world) => {
        world.saveState("local", "running")
        const { carrier, sessionId } = await started(world, "terminal-move")
        const turn = carrier.request("session/prompt", { sessionId, ...say("stream 5") })
        const turnDone = settled(turn)
        await until("the turn to stream", () => carrier.chunks.length >= 3)
        world.saveState("local", "moving")
        const moved = await world.move("cloud")
        expect(moved.code).toBe(0)
        expect(moved.said).toMatchObject({ name: "box1", from: "local", to: "cloud" })
        await until("the carrier to wait out the move", () =>
          world.carrierLog("terminal-move").includes("is moving or unclear; waiting"),
        )
        const queued = carrier.request("session/prompt", { sessionId, ...say("stream 0.3") })
        await sleep(300)
        expect(turnDone()).toBe(false)
        expect(world.holdersOn("cloud")).toEqual([])
        world.saveState("cloud", "running")
        const cut = await turn
        expect(cut.error?.message).toBe(movedToCloud)
        const after = await queued
        expect(after.result?.stopReason).toBe("end_turn")
        expect(after.result?._meta).toMatchObject({ sessionId, mode: "plan", config: { model: "opus" } })
        const next = await carrier.request("session/prompt", { sessionId, ...say("stream 0.3") })
        expect(next.result?._meta).toMatchObject({ sessionId, mode: "plan", config: { model: "opus" } })
        expect(existsSync(world.homeOn("local"))).toBe(false)
        expect(world.holdersOn("cloud").length).toBe(1)
        expect(world.carrierLog("terminal-move")).toMatch(/session\/resume/)
      }),
  )

  it("lets the running turn finish in the old holder when the move is refused", { timeout: 40_000 }, () =>
    inWorld(async (world) => {
      world.saveState("local", "running")
      const { carrier, sessionId } = await started(world, "terminal-refused", false)
      const turn = carrier.request("session/prompt", { sessionId, ...say("stream 3") })
      await until("the turn to stream", () => carrier.chunks.length >= 3)
      const [holder] = world.holdersOn("local")
      world.saveState("local", "moving")
      world.order("drop")
      const moved = await world.move("cloud", "refuse")
      expect(moved.code).toBe(1)
      expect(String(moved.said.error)).toContain("Nothing was moved.")
      await until("the carrier to wait out the move", () =>
        world.carrierLog("terminal-refused").includes("is moving or unclear; waiting"),
      )
      world.saveState("local", "running")
      const done = await turn
      expect(done.result?.stopReason).toBe("end_turn")
      expect(carrier.chunks).toEqual(expectedChunks(30))
      expect(holder && alive(holder)).toBe(true)
      expect(world.holdersOn("local")).toEqual([holder])
      expect(existsSync(world.homeOn("cloud"))).toBe(false)
    }),
  )

  it(
    "fails the turn and answers new prompts at once when the cloud stops at its time limit, then carries on once it's back",
    { timeout: 40_000 },
    () =>
      inWorld(async (world) => {
        expect((await world.move("cloud")).code).toBe(0)
        world.saveState("cloud", "running")
        const { carrier, sessionId } = await started(world, "terminal-limit", false)
        const turn = carrier.request("session/prompt", { sessionId, ...say("stream 5") })
        await until("the turn to stream", () => carrier.chunks.length >= 3)
        world.saveState("cloud", "stopped")
        world.order("stop")
        expect((await turn).error?.message).toBe(timeLimit)
        const refused = await carrier.request("session/prompt", { sessionId, ...say("stream 0.3") })
        expect(refused.error?.message).toBe(timeLimit)
        expect(world.carrierLog("terminal-limit")).not.toContain("started box1")
        expect((await world.ds9(["start", "box1", "--cloud", "--json"])).code).toBe(0)
        world.saveState("cloud", "running")
        const next = await carrier.request("session/prompt", { sessionId, ...say("stream 0.3") })
        expect(next.result?.stopReason).toBe("end_turn")
        expect(next.result?._meta).toMatchObject({ sessionId })
      }),
  )

  it("starts no holder anywhere while a failed move leaves it unclear", { timeout: 40_000 }, () =>
    inWorld(async (world) => {
      world.saveState("local", "running")
      const { carrier, sessionId } = await started(world, "terminal-unclear", false)
      const turn = carrier.request("session/prompt", { sessionId, ...say("stream 5") })
      await until("the turn to stream", () => carrier.chunks.length >= 3)
      world.saveState("local", "moving")
      const moved = await world.move("cloud", "fail-after")
      expect(moved.code).toBe(1)
      expect(existsSync(world.homeOn("local")) && existsSync(world.homeOn("cloud"))).toBe(true)
      world.saveState("local", "unclear")
      await until("the carrier to wait", () =>
        world.carrierLog("terminal-unclear").includes("is moving or unclear; waiting"),
      )
      await sleep(2500)
      expect(world.holdersOn("cloud")).toEqual([])
      expect(world.holdersOn("local").length).toBe(1)
      world.saveState("local", "running")
      expect((await turn).error?.message).toBe(cutTurn)
      const next = await carrier.request("session/prompt", { sessionId, ...say("stream 0.3") })
      expect(next.result?._meta).toMatchObject({ sessionId })
      expect(world.holdersOn("cloud")).toEqual([])
    }),
  )
})
