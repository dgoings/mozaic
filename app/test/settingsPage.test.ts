import { Schema } from "effect"
import { describe, expect, it } from "vitest"
import { SettingChoices, SettingEditor } from "../src/generated/mozaic_ui.ts"
import { rowsOf, type SettingRow, type Shape } from "../src/renderer/settingRows.ts"
import {
  alsoOn,
  arrange,
  choicesFor,
  claimedKeys,
  editedBy,
  groupsOf,
  railsArgs,
  rowSpecsOf,
  tabOf,
  tabsOf,
  themeChoicesFor,
} from "../src/renderer/settingsPage.ts"

describe("an extension's part of Settings", () => {
  it("tells a rail editor each rail's buttons, what its setting keeps for absent ones, and what's hidden", () => {
    const described = new Map([
      ["palette", { title: "Command palette", icon: "bolt", kind: "app", opens: "popover" }],
      ["mozaic:attention/inbox", { title: "Inbox", icon: "bell", kind: "app" }],
    ])
    const rails = { left: [], top: ["palette", "mozaic:attention/inbox", "unknown"], right: [] }
    const away = { left: ["me:gone/app"], top: [], right: [] }
    const chosen = { sidebar: [], dialog: ["mozaic:attention/inbox"], panel: [], popover: [] }
    expect(
      railsArgs(
        rails,
        away,
        ["palette"],
        described,
        (app, standard) => (app.endsWith("inbox") ? "dialog" : standard),
        chosen,
      ),
    ).toEqual({
      left: { buttons: [], away: ["me:gone/app"] },
      top: {
        buttons: [
          { key: "palette", title: "Command palette", icon: "bolt", opens: "popover" },
          { key: "mozaic:attention/inbox", title: "Inbox", icon: "bell", opens: "dialog" },
        ],
        away: [],
      },
      right: { buttons: [], away: [] },
      hidden: ["palette"],
      chosen,
    })
  })

  it("finds an editor's settings and a row's asked choices by their WIT names", () => {
    const editor = Schema.decodeUnknownSync(SettingEditor)({
      request: "rail-editor",
      settings: ["hidden-apps", "left-rail"],
      rails: true,
    })
    expect([...editedBy(editor)]).toEqual(["hiddenApps", "leftRail"])
    const choices = [
      Schema.decodeUnknownSync(SettingChoices)({ setting: "provider", request: "provider-choices", empty: null }),
    ]
    expect(choicesFor(choices, ["provider"])?.request).toBe("provider-choices")
    expect(choicesFor(choices, ["openFiles", "provider"])).toBeUndefined()
  })
})

const table = (pkg: string, value: object) => ({ pkg, table: JSON.stringify(value) })

describe("Settings' tabs", () => {
  it("are titled and ordered as each extension says, then by name, with Shortcuts last and Mozaic's own under Advanced", () => {
    const tabs = tabsOf(
      ["mozaic", "mozaic:web", "mozaic:canvas", "mozaic:attention"],
      [
        table("mozaic:canvas", { title: "Appearance", order: 10 }),
        table("mozaic:attention", { title: "Notifications", order: 50 }),
      ],
    )
    expect(tabs.map(({ title }) => title)).toEqual(["Appearance", "Notifications", "Advanced", "Web", "Shortcuts"])
  })

  it("are shared by extensions that give the same title, sorted by the lowest order, with the first named leading", () => {
    const tabs = tabsOf(
      ["mozaic:ask-and-run", "mozaic:terminal", "mozaic:containers", "mozaic:web"],
      [
        table("mozaic:ask-and-run", { title: "Terminal", order: 32 }),
        table("mozaic:terminal", { title: "Terminal", order: 30 }),
        table("mozaic:containers", { title: "Terminal", order: 31 }),
        table("mozaic:web", { title: "Web pages", order: 70 }),
      ],
    )
    expect(tabs.map(({ title, pkgs }) => [title, pkgs])).toEqual([
      ["Terminal", ["mozaic:terminal", "mozaic:containers", "mozaic:ask-and-run"]],
      ["Web pages", ["mozaic:web"]],
      ["Shortcuts", ["shortcuts"]],
    ])
    expect(tabOf(tabs, "mozaic:containers")?.title).toBe("Terminal")
    expect(tabOf(tabs, "Web pages")?.title).toBe("Web pages")
    expect(tabOf(tabs, undefined)?.title).toBe("Terminal")
  })

  it("show another extension's setting too where it asks, and never on its own tab twice", () => {
    const tables = [
      table("mozaic:terminal", { setting: "announce-after", on: "mozaic:attention" }),
      table("mozaic:terminal", { setting: "announce-interrupted", on: "mozaic:attention" }),
      table("mozaic:agent", { setting: "announce-after", on: "mozaic:attention" }),
      table("mozaic:attention", { setting: "notify", on: "mozaic:attention" }),
    ]
    expect(alsoOn(tables, "mozaic:attention").map(({ pkg, keys }) => [pkg, [...keys]])).toEqual([
      ["mozaic:terminal", ["announceAfter", "announceInterrupted"]],
      ["mozaic:agent", ["announceAfter"]],
    ])
    expect(alsoOn(tables, "mozaic:terminal")).toEqual([])
  })

  it("offer the installed themes for the theme settings, and following macOS for the main one", () => {
    const theme = (id: string, appearance: "light" | "dark") =>
      ({ id, name: id.toUpperCase(), appearance }) as unknown as Parameters<typeof themeChoicesFor>[0][number]
    const themes = [theme("latte", "light"), theme("mocha", "dark")]
    expect(themeChoicesFor(themes, ["theme"])?.map(({ value, group }) => [value, group])).toEqual([
      ["system", null],
      ["latte", "Light"],
      ["mocha", "Dark"],
    ])
    expect(themeChoicesFor(themes, ["darkTheme"])?.map(({ value }) => value)).toEqual(["latte", "mocha"])
    expect(themeChoicesFor(themes, ["fontSize"])).toBeUndefined()
  })
})

const shape = (fields: Record<string, Shape>): Shape => ({
  kind: "group",
  fields: Object.entries(fields).map(([key, of]) => ({
    key,
    name: key.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`),
    shape: of,
  })),
})

const rowsFor = (pkg: string, fields: Record<string, Shape>): readonly SettingRow[] =>
  rowsOf(pkg, shape(fields), {}, {})

const SWITCH: Shape = { kind: "switch" }

const NUMBER: Shape = { kind: "number", whole: true, wide: false }

describe("Settings' groups", () => {
  const titles = new Map([
    ["mozaic:terminal", { title: "Terminal", order: 30 }],
    ["mozaic:containers", { title: "Terminal", order: 31 }],
    ["mozaic:attention", { title: "Notifications", order: 50 }],
  ])
  const rows = new Map([
    [
      "mozaic:terminal",
      rowsFor("mozaic:terminal", { density: SWITCH, announceAfter: NUMBER, showPorts: SWITCH, left: SWITCH }),
    ],
    ["mozaic:containers", rowsFor("mozaic:containers", { showChip: SWITCH })],
    ["mozaic:attention", rowsFor("mozaic:attention", { bounceDock: SWITCH })],
  ])
  const groups = groupsOf([
    table("mozaic:terminal", { title: "Customize", settings: ["density"], order: 10, fold: true }),
    table("mozaic:terminal", { title: "Prompt line", settings: ["show-ports"], order: 30 }),
    table("mozaic:containers", { title: "Prompt line", settings: ["show-chip"], order: 31 }),
    table("mozaic:terminal", {
      title: "Tell me when",
      settings: ["announce-after"],
      order: 10,
      on: "mozaic:attention",
    }),
    table("mozaic:attention", { title: "On your Mac", settings: ["bounce-dock"], order: 20 }),
  ])
  const specs = rowSpecsOf([
    table("mozaic:terminal", { settings: ["announce-after"], label: "A command takes longer than" }),
  ])
  const source = (title: string) => ({ title, rows, titles, groups, specs, editors: [] })
  const shown = (title: string) =>
    arrange(source(title)).map(({ title: name, fold, lines }) => [name, fold, lines.map(({ lead }) => lead.label)])

  it("put each extension's settings in titled groups in order, a fold marked, and what it names left over", () => {
    expect(shown("Terminal")).toEqual([
      ["Customize", true, ["Density"]],
      ["Prompt line", false, ["Show ports", "Show chip"]],
    ])
    expect([...claimedKeys(groups, "mozaic:terminal")]).toEqual(["density", "showPorts", "announceAfter"])
  })

  it("show a setting only on the tab a group sends it to, under the name its row gives", () => {
    expect(shown("Notifications")).toEqual([
      ["Tell me when", false, ["A command takes longer than"]],
      ["On your Mac", false, ["Bounce dock"]],
    ])
    const terminal = arrange(source("Terminal"))
    expect(terminal.flatMap(({ lines }) => lines.map(({ lead }) => lead.key[0]))).not.toContain("announceAfter")
  })
})

describe("Settings' combined rows", () => {
  const rows = rowsFor("p", {
    carryOnATurn: SWITCH,
    carryOnAfter: NUMBER,
    panelWidth: NUMBER,
    panelHeight: NUMBER,
    tools: SWITCH,
    reads: SWITCH,
  })
  const titles = new Map([["p", { title: "T", order: 1 }]])
  const lines = (specs: readonly object[], settings: readonly string[]) =>
    arrange({
      title: "T",
      rows: new Map([["p", rows]]),
      titles,
      groups: groupsOf([table("p", { title: "G", settings, order: 1 })]),
      specs: rowSpecsOf(specs.map((spec) => table("p", spec))),
      editors: [],
    })[0]?.lines ?? []

  it("lead with the first setting and follow it with the rest, shown only while the first has the value asked", () => {
    const [line, ...others] = lines(
      [{ settings: ["carry-on-a-turn", "carry-on-after"], label: "Carry on after a restart", when: "true" }],
      ["carry-on-a-turn", "carry-on-after"],
    )
    expect(others).toEqual([])
    expect(line?.lead.label).toBe("Carry on after a restart")
    expect(line?.rest.map((row) => row.key[0])).toEqual(["carryOnAfter"])
    expect(line?.when).toBe("true")
    expect(line?.captions).toEqual(["", "after"])
  })

  it("name each part of a size by what it adds to the words they share", () => {
    const [line] = lines(
      [{ settings: ["panel-width", "panel-height"], label: "New panel size" }],
      ["panel-width", "panel-height"],
    )
    expect(line?.captions).toEqual(["width", "height"])
    expect(line?.when).toBeNull()
  })

  it("draw a setting under another as its own row when asked", () => {
    const [line] = lines([{ settings: ["tools", "reads"], under: true }], ["tools", "reads"])
    expect(line?.under).toBe(true)
    expect(line?.rest.map((row) => row.label)).toEqual(["Reads"])
  })
})
