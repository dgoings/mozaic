import { join } from "node:path"
import { describe, expect, it } from "vitest"
import { Reach } from "../src/mcp.ts"
import { freeReads, judged } from "../src/policy.ts"
import { alive, type Carrier, fakes, inWorld, until, type World } from "./world.ts"

const SOCKET = "/Users/someone/Library/Application Support/Mozaic/mozaicd.sock"
const MAC_TEXT = "When the person mentions something they ran, read it with terminal_command_output."

const given = (world: World, name: string) => {
  const server = (serverName: string) => ({
    name: serverName,
    command: "node",
    args: [join(fakes, "mcp.mjs")],
    env: [
      { name: "MOZAIC_SOCKET", value: SOCKET },
      { name: "MOZAIC_TERMINAL", value: "terminal-on-the-mac" },
      { name: "MOZAIC_MCP_INSTRUCTIONS", value: MAC_TEXT },
      { name: "MOZAIC_FAKE_MCP_LOG", value: join(world.root, `${name}.mcp.log`) },
    ],
  })
  return [server("mozaic"), server("mozaic-act")]
}

type Answer = { result?: Record<string, unknown>; error?: { message: string } }

const tool = async (carrier: Carrier, method: string, params: Record<string, unknown> = {}): Promise<Answer> => {
  const reply = await carrier.request("_fake/mcp", { server: "mozaic", method, params })
  if (reply.error) throw new Error(reply.error.message)
  return reply.result?.answer as Answer
}

const notify = (carrier: Carrier, method: string) =>
  carrier.request("_fake/mcp", { server: "mozaic", method, notify: true })

const initialize = (carrier: Carrier) =>
  tool(carrier, "initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "fake" } })

const textOf = (answer: Answer): string =>
  ((answer.result?.content as { text: string }[] | undefined) ?? []).map((part) => part.text).join("")

describe("the policy", () => {
  it("never frees memory, todo, agenda or settings tools, and refuses a tool it doesn't list", () => {
    const free = freeReads("catalog_about,memory_recall,todo_list,agenda_today,mozaic_change_setting,catalog_installed")
    expect([...free]).toEqual(["catalog_about", "catalog_installed"])
    expect(judged({ id: 1, method: "tools/call", params: { name: "terminal_command_output" } }, free).kind).toBe(
      "answer",
    )
    expect(judged({ id: 2, method: "tools/call", params: { name: "catalog_about" } }, free).kind).toBe("call")
    expect(judged({ id: 3, method: "resources/subscribe", params: {} }, free).kind).toBe("answer")
    expect(judged({ method: "notifications/roots/list_changed" }, free).kind).toBe("drop")
  })

  it("lists only the free tools even when the sandbox reuses a waiting id", async () => {
    const lines: string[] = []
    const reach = new Reach("/home/agent/.mozaic/ds9/link/x", "k", {
      free: freeReads(),
      send: (frame) => {
        if (frame.ch === "mcp") lines.push(frame.line)
        return true
      },
      log: () => {},
      started: () => true,
    })
    reach.rewrite([{ name: "mozaic", command: "node", args: [join(fakes, "mcp.mjs")], env: [] }])
    reach.open("c", "mozaic")
    const send = (m: Record<string, unknown>) => reach.line("c", JSON.stringify({ jsonrpc: "2.0", ...m }))
    send({ id: 1, method: "initialize", params: { protocolVersion: "2025-06-18", capabilities: {} } })
    send({ method: "notifications/initialized" })
    send({ id: 7, method: "tools/list" })
    send({ id: 7, method: "tools/call", params: { name: "catalog_about", arguments: {} } })
    try {
      await until("the tool list", () => lines.some((line) => line.includes('"tools":[')))
      expect(lines.join("\n")).toContain("still waiting")
      expect(lines.join("\n")).not.toMatch(/terminal_command_output|mozaic_change_setting|memory_recall/)
    } finally {
      reach.stop()
    }
  })
})

describe.concurrent("reaching Mozaic's tools from the sandbox", () => {
  it("lists and calls only the free catalog reads, and resources never cross", { timeout: 40_000 }, () =>
    inWorld(async (world) => {
      const carrier = world.carrier("terminal-reach")
      await carrier.initialize()
      const started = await carrier.request("session/new", {
        cwd: "/Users/someone/project",
        mcpServers: given(world, "reach"),
      })
      const shims = started.result?._meta?.mcpServers
      expect(shims).toEqual([
        {
          name: "mozaic",
          command: "node",
          args: [
            expect.stringMatching(/^\/home\/agent\/\.mozaic\/ds9\/link\/[0-9a-f]{16}\/attach\.mjs$/),
            "mcp",
            expect.stringMatching(/^[0-9a-f]{16}$/),
            "mozaic",
          ],
          env: [],
        },
      ])
      expect(JSON.stringify(shims)).not.toMatch(/Users|\.sock|MOZAIC_|fixtures/)

      const init = await initialize(carrier)
      expect(init.result?.capabilities).toEqual({ tools: {} })
      expect(init.result?.instructions).toContain("sandbox")
      expect(init.result?.instructions).not.toContain("terminal_command_output")
      await notify(carrier, "notifications/initialized")

      const listed = await tool(carrier, "tools/list")
      expect(((listed.result?.tools ?? []) as { name: string }[]).map((found) => found.name)).toEqual([
        "catalog_installed",
        "catalog_about",
      ])
      const about = await tool(carrier, "tools/call", { name: "catalog_about", arguments: { name: "zebra-git" } })
      expect(textOf(about)).toContain("catalog_about from the Mac")

      for (const name of ["terminal_command_output", "mozaic_change_setting", "memory_recall", "made_up_later"]) {
        const refused = await tool(carrier, "tools/call", { name, arguments: { terminal: "zebra-terminal" } })
        expect(refused.error?.message).toMatch(/doesn't offer/)
      }
      expect((await tool(carrier, "resources/list")).result).toEqual({ resources: [] })
      expect((await tool(carrier, "resources/templates/list")).result).toEqual({ resourceTemplates: [] })
      expect((await tool(carrier, "resources/read", { uri: "mozaic://git/records" })).error).toBeDefined()
      expect((await tool(carrier, "prompts/list")).error).toBeDefined()

      const mac = world.macLog("reach")
      expect(mac).toContain(`started socket=${SOCKET}`)
      expect(mac.match(/started/g)).toHaveLength(1)
      expect(mac).toContain("tools/call catalog_about")
      expect(mac).not.toMatch(/terminal_command_output|mozaic_change_setting|memory_recall|made_up_later/)
      expect(mac).not.toMatch(/resources|prompts/)
      const log = world.carrierLog("terminal-reach")
      expect(log).toContain("tools/call")
      expect(log).not.toMatch(/zebra|from the Mac|Users/)
    }),
  )

  it("holds a call made before the session id is known, then passes or refuses it", { timeout: 40_000 }, () =>
    inWorld(async (world) => {
      const call = async (carrier: Carrier) => {
        await initialize(carrier)
        await notify(carrier, "notifications/initialized")
        return tool(carrier, "tools/call", { name: "catalog_installed", arguments: {} })
      }

      const patient = world.carrier("terminal-held", ["--mcp-hold", "10"])
      await patient.initialize()
      let startedAt = 0
      const started = patient
        .request("session/new", { cwd: "/w", mcpServers: given(world, "held"), _meta: { delay: 1500 } })
        .then((reply) => {
          startedAt = Date.now()
          return reply
        })
      const passed = await call(patient)
      const answeredAt = Date.now()
      await started
      expect(textOf(passed)).toContain("catalog_installed from the Mac")
      expect(answeredAt).toBeGreaterThanOrEqual(startedAt)
      expect(startedAt).toBeGreaterThan(0)

      const hasty = world.carrier("terminal-hasty", ["--mcp-hold", "1"])
      await hasty.initialize()
      let hastyStarted = false
      const slow = hasty
        .request("session/new", { cwd: "/w", mcpServers: given(world, "hasty"), _meta: { delay: 4000 } })
        .then(() => {
          hastyStarted = true
        })
      const refused = await call(hasty)
      expect(hastyStarted).toBe(false)
      expect(refused.error?.message).toMatch(/session/)
      await slow
      expect(world.macLog("hasty")).not.toContain("tools/call")
    }),
  )

  it("stops the Mac server after its idle time and starts it again on the next call", { timeout: 40_000 }, () =>
    inWorld(async (world) => {
      const carrier = world.carrier("terminal-idle-mcp", ["--mcp-idle", "1"])
      await carrier.initialize()
      await carrier.request("session/new", { cwd: "/w", mcpServers: given(world, "idle") })
      await initialize(carrier)
      await notify(carrier, "notifications/initialized")
      const first = textOf(await tool(carrier, "tools/call", { name: "catalog_about", arguments: {} }))
      const firstPid = Number(first.match(/pid (\d+)/)?.[1])
      expect(firstPid).toBeGreaterThan(0)
      await until("the Mac server to stop", () => !alive(firstPid))
      expect(world.carrierLog("terminal-idle-mcp")).toContain("without a call")

      const again = textOf(await tool(carrier, "tools/call", { name: "catalog_installed", arguments: {} }))
      const againPid = Number(again.match(/pid (\d+)/)?.[1])
      expect(again).toContain("catalog_installed from the Mac")
      expect(againPid).not.toBe(firstPid)
      const second = world
        .macLog("idle")
        .split("\n")
        .filter((line) => line.startsWith(`${againPid} `))
        .map((line) => line.slice(`${againPid} `.length).replace(/ socket=.*/, ""))
      expect(second).toEqual(["started", "initialize", "notifications/initialized", "tools/call catalog_installed"])
    }),
  )
})
