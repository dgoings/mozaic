import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { describe, expect, it } from "vitest"
import { NO_ANSWER, OPEN_LINE, SAID_NO, TOO_LONG } from "../src/cards.ts"
import { Reach } from "../src/mcp.ts"
import { classOf, freeReads, judged, type Rules, shaped, toolsIn } from "../src/policy.ts"
import { fakes, until } from "./world.ts"

type Fields = Record<string, unknown>
type Option = { optionId: string; kind: string }
type ToolCall = {
  toolCallId: string
  title: string
  kind: string
  rawInput: { description: string; tool: string; arguments: Record<string, string> }
}
type Line = {
  id?: unknown
  method?: string
  params: { sessionId: string; toolCall: ToolCall; options: Option[]; update: Fields }
  result: { content: { text: string }[] }
  error: { message: string }
}

const read = (name: string) => ({
  name,
  description: `The fake ${name}.`,
  inputSchema: {},
  annotations: { readOnlyHint: true },
})
const act = (name: string) => ({ name, description: `The fake ${name}.`, inputSchema: {} })
const sample = {
  tools: [
    read("catalog_installed"),
    read("catalog_about"),
    read("terminal_command_output"),
    read("mozaic_settings"),
    read("memory_recall"),
    read("todo_list"),
    read("agenda_today"),
    act("mozaic_change_setting"),
    act("mozaic_apply_preset"),
    act("terminal_run"),
  ],
}

const rules = (acts = false, free = "catalog_installed,catalog_about,memory_recall,todo_list,agenda_today"): Rules => ({
  free: freeReads(free),
  acts,
  own: "own-terminal",
})
const names = (result: unknown) => ((result as { tools: { name: string }[] }).tools ?? []).map((tool) => tool.name)

function rig(options: { acts?: boolean; network?: string | null; side?: "local" | "cloud" } = {}) {
  const root = mkdtempSync(join(tmpdir(), "mozaic-ds9-policy-"))
  const macLog = join(root, "mac.log")
  const sandbox: Line[] = []
  const mozaic: Line[] = []
  const logs: string[] = []
  const reach = new Reach("/home/agent/.mozaic/ds9/link/x", "k", {
    free: freeReads(),
    acts: options.acts,
    own: "own-terminal",
    send: (frame) => {
      if (frame.ch === "mcp") sandbox.push(JSON.parse(frame.line))
      return true
    },
    toMozaic: (line) => mozaic.push(JSON.parse(line)),
    log: (text) => logs.push(text),
    sessionId: () => "session-1",
    place: () => ({
      box: "ds9-api",
      side: options.side ?? "cloud",
      network: options.network === undefined ? "restricted" : options.network,
    }),
  })
  const server = (name: string) => ({
    name,
    command: "node",
    args: [join(fakes, "mcp.mjs")],
    env: [{ name: "MOZAIC_FAKE_MCP_LOG", value: macLog }],
  })
  const shims = reach.rewrite([server("mozaic"), server("mozaic-act")])
  let next = 1
  let channel = "c"
  const send = (m: Fields) => reach.line(channel, JSON.stringify({ jsonrpc: "2.0", ...m }))
  const reply = async (id: number): Promise<Line> => {
    await until(`the reply to ${id}`, () => sandbox.some((line) => line.id === id))
    return sandbox.find((line) => line.id === id) as Line
  }
  const call = (name: string, args: Fields = {}): number => {
    const id = next++
    send({ id, method: "tools/call", params: { name, arguments: args } })
    return id
  }
  const cards = () => mozaic.filter((line) => line.method === "session/request_permission")
  const card = async (count: number): Promise<Line> => {
    await until(`card ${count}`, () => cards().length >= count)
    return cards()[count - 1] as Line
  }
  const answer = (cardId: unknown, optionId?: string) =>
    reach.answered({
      id: cardId,
      result: { outcome: optionId ? { outcome: "selected", optionId } : { outcome: "cancelled" } },
    })
  const mac = (): string => (existsSync(macLog) ? readFileSync(macLog, "utf8") : "")
  const settle = async (): Promise<void> => {
    const id = call("catalog_about")
    await reply(id)
  }
  const open = async (id = "c", server = "mozaic"): Promise<string[]> => {
    channel = id
    reach.open(id, server)
    const init = next++
    send({ id: init, method: "initialize", params: { protocolVersion: "2025-06-18", capabilities: {} } })
    await reply(init)
    send({ method: "notifications/initialized" })
    const list = next++
    send({ id: list, method: "tools/list" })
    return names((await reply(list)).result)
  }
  const end = () => {
    reach.stop()
    rmSync(root, { recursive: true, force: true })
  }
  return { reach, shims, sandbox, mozaic, logs, send, reply, call, cards, card, answer, mac, settle, open, end }
}

async function inRig(
  options: Parameters<typeof rig>[0],
  test: (world: ReturnType<typeof rig>) => Promise<void>,
): Promise<void> {
  const world = rig(options)
  try {
    await test(world)
  } finally {
    world.end()
  }
}

describe("the classes", () => {
  it("lists free and asking reads, lists acts only when they're on, and never lists settings changes", () => {
    const off = shaped("tools/list", { id: 1, result: sample }, rules())
    expect(names(off.result)).toEqual([
      "catalog_installed",
      "catalog_about",
      "terminal_command_output",
      "mozaic_settings",
      "memory_recall",
      "todo_list",
      "agenda_today",
    ])
    const on = shaped("tools/list", { id: 1, result: sample }, rules(true))
    expect(names(on.result)).toEqual([...names(off.result), "terminal_run"])
    const known = new Map(toolsIn(sample))
    for (const name of ["memory_recall", "todo_list", "agenda_today", "terminal_command_output"])
      expect(classOf(name, known.get(name), rules(true))).toBe("ask")
    expect(classOf("catalog_about", known.get("catalog_about"), rules())).toBe("free")
    expect(classOf("terminal_run", known.get("terminal_run"), rules())).toBe("refused")
    expect(classOf("terminal_run", known.get("terminal_run"), rules(true))).toBe("act")
    expect(classOf("terminal_run", { description: "", reads: false }, rules(true))).toBe("act")
    expect(classOf("added_later", undefined, rules(true))).toBe("refused")
    expect(classOf("terminal_run", known.get("terminal_run"), rules(false, "catalog_about,terminal_run"))).toBe(
      "refused",
    )
    expect(classOf("terminal_run", known.get("terminal_run"), rules(true, "catalog_about,terminal_run"))).toBe("act")
    expect(classOf("added_later", { description: "", reads: true }, rules(true))).toBe("ask")
    for (const name of ["mozaic_change_setting", "mozaic_apply_preset"]) {
      expect(classOf(name, known.get(name), rules(true))).toBe("refused")
      expect(classOf(name, { description: "", reads: true }, rules(true, `catalog_about,${name}`))).toBe("refused")
    }
  })

  it("asks about a free read that names another terminal, with no way to remember it", () => {
    const known = new Map(toolsIn(sample))
    const naming = (args: Fields) =>
      judged({ id: 1, method: "tools/call", params: { name: "catalog_about", arguments: args } }, rules(), known)
    expect(naming({}).kind).toBe("call")
    expect(naming({ terminal: "own-terminal" }).kind).toBe("call")
    expect(naming({ terminal: "another" })).toMatchObject({ kind: "ask", remember: false, target: "another" })
    expect(naming({ panels: ["own-terminal", "another"] })).toMatchObject({ kind: "ask", target: "another" })
    expect(naming({ strm: "another" })).toMatchObject({ kind: "ask", target: "another" })
  })
})

describe.concurrent("asking the person at the Mac", () => {
  it("holds an unknown read on a plain card, and a rejected one never reaches the Mac", { timeout: 20_000 }, () =>
    inRig({ network: "open" }, async (world) => {
      await world.open()
      const id = world.call("terminal_command_output", { command: 3 })
      const card = await world.card(1)
      expect(card.id).toMatch(/^ds9-/)
      expect(card.params.sessionId).toBe("session-1")
      expect(card.params.toolCall).toMatchObject({
        toolCallId: card.id,
        title: `ds9-api (cloud) wants to read the output of a command in this terminal\n${OPEN_LINE}`,
        kind: "read",
        rawInput: { tool: "terminal_command_output", arguments: { command: 3 } },
      })
      expect(card.params.options.map((option: Option) => option.kind)).toEqual([
        "allow_once",
        "allow_always",
        "reject_once",
      ])
      const update = world.mozaic.find((line) => line.method === "session/update")
      expect(update?.params.update).toMatchObject({ sessionUpdate: "tool_call", toolCallId: card.id, kind: "read" })
      await world.settle()
      expect(world.sandbox.some((line) => line.id === id)).toBe(false)
      expect(world.mac()).not.toContain("terminal_command_output")

      world.answer(card.id, "reject")
      expect((await world.reply(id)).error.message).toBe(SAID_NO)
      await world.settle()
      expect(world.mac()).not.toContain("terminal_command_output")
      expect(world.reach.waitingCards).toBe(0)
      expect(world.mozaic.at(-1)?.params.update).toMatchObject({ toolCallId: card.id, status: "failed" })
    }),
  )

  it("puts the network line on the card only when the network is open", { timeout: 20_000 }, () =>
    inRig({ network: "restricted", side: "local" }, async (world) => {
      await world.open()
      world.call("mozaic_settings")
      const card = await world.card(1)
      expect(card.params.toolCall.title).toBe("ds9-api (laptop) wants to read your settings")
      expect(JSON.stringify(card)).not.toContain(OPEN_LINE)
    }),
  )

  it("puts the network line on the card when the network can't be told", { timeout: 20_000 }, () =>
    inRig({ network: null }, async (world) => {
      await world.open()
      world.call("mozaic_settings")
      const card = await world.card(1)
      expect(card.params.toolCall.title).toBe(`ds9-api (cloud) wants to read your settings\n${OPEN_LINE}`)
    }),
  )

  it("remembers Allow for this session for that tool only, never for another terminal", { timeout: 20_000 }, () =>
    inRig({}, async (world) => {
      await world.open()
      const first = world.call("terminal_command_output")
      world.answer((await world.card(1)).id, "allow-session")
      expect((await world.reply(first)).result.content[0]?.text).toContain("terminal_command_output from the Mac")
      const again = world.call("terminal_command_output")
      expect((await world.reply(again)).result).toBeDefined()
      expect(world.cards()).toHaveLength(1)

      const once = world.call("mozaic_settings")
      const asked = await world.card(2)
      expect(asked.params.toolCall.title).toBe("ds9-api (cloud) wants to read your settings")
      world.answer(asked.id, "allow-once")
      await world.reply(once)
      const other = world.call("mozaic_settings")
      world.answer((await world.card(3)).id, "reject")
      expect((await world.reply(other)).error.message).toBe(SAID_NO)

      const elsewhere = world.call("terminal_command_output", { terminal: "zebra-terminal" })
      const card = await world.card(4)
      expect(card.params.toolCall.title).toBe(
        "ds9-api (cloud) wants to read the output of a command in your terminal “zebra-terminal”",
      )
      expect(card.params.options.map((option: Option) => option.optionId)).toEqual(["allow-once", "reject"])
      world.answer(card.id, "allow-session")
      expect((await world.reply(elsewhere)).error.message).toBe(SAID_NO)
      const elsewhereAgain = world.call("terminal_command_output", { terminal: "zebra-terminal" })
      world.answer((await world.card(5)).id, "reject")
      await world.reply(elsewhereAgain)
      await world.settle()
      expect(world.mac().match(/terminal_command_output/g)).toHaveLength(2)
      expect(world.mac().match(/mozaic_settings/g)).toHaveLength(1)
    }),
  )

  it("forgets Allow for this session once the carrier is done with the sandbox side", { timeout: 20_000 }, () =>
    inRig({}, async (world) => {
      await world.open()
      const first = world.call("terminal_command_output")
      world.answer((await world.card(1)).id, "allow-session")
      await world.reply(first)
      world.reach.stop()
      await world.open("c2")
      world.call("terminal_command_output")
      await world.card(2)
    }),
  )

  it("doesn't offer acts by default, and asks about every act when they're on", { timeout: 20_000 }, () =>
    inRig({}, async (world) => {
      expect(world.shims.map((shim) => shim.name)).toEqual(["mozaic"])
      expect(await world.open()).not.toContain("terminal_run")
      const refused = world.call("terminal_run", { command: "rm -rf zebra" })
      expect((await world.reply(refused)).error.message).toMatch(/doesn't offer/)
      for (const name of ["mozaic_change_setting", "mozaic_apply_preset"]) {
        const id = world.call(name, { key: ["zebra"] })
        expect((await world.reply(id)).error.message).toMatch(/doesn't offer/)
      }
      await world.settle()
      expect(world.cards()).toHaveLength(0)
      expect(world.mac()).not.toMatch(/terminal_run|mozaic_change_setting|mozaic_apply_preset/)
    }).then(() =>
      inRig({ acts: true }, async (world) => {
        expect(world.shims.map((shim) => shim.name)).toEqual(["mozaic", "mozaic-act"])
        const listed = await world.open("a", "mozaic-act")
        expect(listed).toContain("terminal_run")
        expect(listed).not.toContain("mozaic_change_setting")
        expect(listed).not.toContain("mozaic_apply_preset")
        const command = `echo ${"zebra ".repeat(1000)}`
        const first = world.call("terminal_run", { command })
        const card = await world.card(1)
        expect(card.params.toolCall.kind).toBe("execute")
        expect(card.params.toolCall.rawInput.arguments.command).toBe(command)
        expect(card.params.options.map((option: Option) => option.kind)).toEqual(["allow_once", "reject_once"])
        world.answer(card.id, "allow-once")
        await world.reply(first)
        const second = world.call("terminal_run", { command: "ls" })
        world.answer((await world.card(2)).id, "allow-session")
        expect((await world.reply(second)).error.message).toBe(SAID_NO)
        const third = world.call("terminal_run", { command: "ls" })
        world.answer((await world.card(3)).id, "allow-once")
        await world.reply(third)
        const settings = world.call("mozaic_change_setting", { key: ["zebra"] })
        expect((await world.reply(settings)).error.message).toMatch(/doesn't offer/)
        const huge = world.call("terminal_run", { command: "x".repeat(70_000) })
        expect((await world.reply(huge)).error.message).toBe(TOO_LONG)
        expect(world.cards()).toHaveLength(3)
        expect(world.mac().match(/tools\/call terminal_run/g)).toHaveLength(2)
        expect(world.mac()).not.toContain("mozaic_change_setting")
      }),
    ),
  )

  it("cuts a long read argument for the card and marks it cut", { timeout: 20_000 }, () =>
    inRig({}, async (world) => {
      await world.open()
      world.call("mozaic_settings", { filter: "z".repeat(5000), description: "Read the catalog" })
      const card = await world.card(1)
      const given = card.params.toolCall.rawInput
      expect(given.arguments.filter).toMatch(/^z{2000}… \(cut: 5000 characters in all\)$/)
      expect(given.description).toBe("ds9-api (cloud) wants to read your settings")
    }),
  )

  it("refuses a card nobody answers, a withdrawn one, and too many at once, and clears them", { timeout: 20_000 }, () =>
    inRig({}, async (world) => {
      await world.open()
      const unanswered = world.call("terminal_command_output")
      world.answer((await world.card(1)).id)
      expect((await world.reply(unanswered)).error.message).toBe(NO_ANSWER)

      const withdrawn = world.call("terminal_command_output")
      const card = await world.card(2)
      world.send({ method: "notifications/cancelled", params: { requestId: withdrawn } })
      await until("the card to go", () => world.reach.waitingCards === 0)
      world.answer(card.id, "allow-once")

      const waiting = [1, 2, 3, 4].map(() => world.call("mozaic_settings"))
      await world.card(6)
      const over = world.call("mozaic_settings")
      expect((await world.reply(over)).error.message).toMatch(/Too many/)
      const reused = world.call("catalog_about")
      world.send({ id: waiting[0], method: "tools/call", params: { name: "catalog_about", arguments: {} } })
      await world.reply(reused)
      expect(world.sandbox.filter((line) => line.id === waiting[0])[0]?.error.message).toMatch(/still waiting/)

      world.reach.stop()
      expect(world.reach.waitingCards).toBe(0)
      for (const asked of world.cards()) world.answer(asked.id, "allow-once")
      await world.open("c2")
      await world.settle()
      expect(world.mac()).not.toMatch(/terminal_command_output|mozaic_settings/)
      expect(world.logs.filter((line) => line.includes("isn't waiting")).length).toBeGreaterThanOrEqual(5)
      expect(world.logs.join("\n")).not.toMatch(/zebra|"terminal"|arguments/)
    }),
  )
})
