import { describe, expect, it } from "vitest"
import {
  askingEntries,
  commandKey,
  commandPayload,
  type Entry,
  fileQuery,
  filesWithAsking,
  grouped,
  helpItems,
  isCommandKey,
  matching,
  offeredCommands,
} from "../src/renderer/commands.ts"

const entry = (group: string, label: string, detail: string): Entry => ({
  key: `${group}/${label}`,
  group,
  label,
  detail,
  run: () => undefined,
})

const entries = [
  entry("Just dismissed", "ls -la", "Shell · 2 min ago"),
  entry("Recent", "lsof -i :4201", "Shell"),
  entry("Workspaces", "Open Finance UI", ""),
  entry("Panels", "finance", "Terminal"),
]

describe("the palette", () => {
  it("finds entries by their label or detail, ignoring case", () => {
    expect(matching(entries, "SHELL").map(({ label }) => label)).toEqual(["ls -la", "lsof -i :4201"])
    expect(matching(entries, "terminal").map(({ label }) => label)).toEqual(["finance"])
    expect(matching(entries, "  ")).toBe(entries)
  })

  it("keeps entries in order under their groups", () => {
    expect(grouped(matching(entries, "fin")).map(({ group, entries }) => [group, entries.length])).toEqual([
      ["Workspaces", 1],
      ["Panels", 1],
    ])
  })

  it("gathers a group's entries where it first appears, wherever they come from", () => {
    const gathered = grouped([...entries, entry("Workspaces", "New workspace", "")])
    expect(gathered.map(({ group }) => group)).toEqual(["Just dismissed", "Recent", "Workspaces", "Panels"])
    expect(gathered[2]?.entries.map(({ label }) => label)).toEqual(["Open Finance UI", "New workspace"])
  })
})

describe("asking and running", () => {
  it("end the list with a row to ask your agent and one to run it in a shell, each opening its own sheet", () => {
    const opened: unknown[] = []
    const rows = askingEntries("mozaic http :3000", "/work", "~/work", (sheet, keeping) =>
      opened.push([sheet.request, JSON.parse(sheet.payload), keeping]),
    )
    expect(rows.map(({ group, label, detail }) => [group, label, detail])).toEqual([
      ["Ask or run", "Ask your agent: mozaic http :3000", "~/work"],
      ["Ask or run", "Run in a shell: mozaic http :3000", "~/work"],
    ])
    rows[0]?.run(false)
    rows[1]?.run(true)
    expect(opened).toEqual([
      ["ask", { text: "mozaic http :3000", cwd: "/work" }, false],
      ["run", { command: "mozaic http :3000", cwd: "/work" }, true],
    ])
  })

  it("are never filtered out by what you typed", () => {
    const [ask] = askingEntries("zzz", "/work", "~/work", () => undefined)
    expect(ask && matching([ask], "zzz")).toHaveLength(1)
    expect(grouped([...matching(entries, "zzz"), ...askingEntries("zzz", "/", "/", () => undefined)])).toHaveLength(1)
  })
})

describe("files", () => {
  it("are looked for only after a slash, and what follows it is the name", () => {
    expect(fileQuery("/auth.ts")).toBe("auth.ts")
    expect(fileQuery("  /auth.ts ")).toBe("auth.ts")
    expect(fileQuery("/")).toBe("")
    expect(fileQuery("auth.ts")).toBeNull()
    expect(fileQuery("")).toBeNull()
  })

  it("list alone, with the one row to run what you typed kept last", () => {
    const rows = askingEntries("/usr/bin/env", "/work", "~/work", () => undefined)
    const files = [entry("Files", "env.ts", "src"), entry("Files", "envelope.ts", "lib")]
    const shown = filesWithAsking(files, rows, "/usr/bin/env")
    expect(shown.map(({ group, label }) => [group, label])).toEqual([
      ["Files", "env.ts"],
      ["Files", "envelope.ts"],
      ["Ask or run", "Run in a shell: /usr/bin/env"],
    ])
  })

  it("leave out that row when only the slash is typed", () => {
    const rows = askingEntries("/", "/work", "~/work", () => undefined)
    expect(filesWithAsking([], rows, "/")).toEqual([])
  })
})

describe("extension commands", () => {
  const table = (fields: Record<string, unknown>) => ({
    pkg: "mozaic:workspace",
    table: JSON.stringify({
      id: "new-workspace",
      label: "New workspace",
      group: "Workspaces",
      detail: null,
      request: "new-workspace",
      payload: null,
      ask: null,
      choices: null,
      here: null,
      strm: null,
      ...fields,
    }),
  })

  it("come from each extension's [[command]] tables, leaving out any that don't read", () => {
    const offered = offeredCommands([table({}), { pkg: "me:broken", table: "{" }])
    expect(offered.map(({ pkg, command }) => [pkg, command.label])).toEqual([["mozaic:workspace", "New workspace"]])
  })

  it("send their payload with where you are when they ask for it and what you typed on top", () => {
    const [plain] = offeredCommands([table({ payload: '{"kind":"blank"}' })])
    const [placed] = offeredCommands([table({ here: true })])
    const here = '{"here":{"workspace":"main"}}'
    expect(plain && JSON.parse(commandPayload(plain.command, here, { name: "Away" }))).toEqual({
      kind: "blank",
      name: "Away",
    })
    expect(placed && JSON.parse(commandPayload(placed.command, here, { name: "Away" }))).toEqual({
      here: { workspace: "main" },
      name: "Away",
    })
  })

  it("that say help go in the Help menu, which runs them as the palette does", () => {
    const offered = offeredCommands([
      table({}),
      { ...table({ id: "send-feedback", label: "Send feedback…", help: true }), pkg: "mozaic:devtools" },
    ])
    expect(helpItems(offered)).toEqual([{ command: "command/mozaic:devtools/send-feedback", label: "Send feedback…" }])
    expect(isCommandKey(commandKey("mozaic:devtools", "send-feedback"))).toBe(true)
    expect(isCommandKey("new-workspace")).toBe(false)
  })
})
