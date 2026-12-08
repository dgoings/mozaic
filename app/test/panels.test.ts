// @vitest-environment jsdom
import { Schema } from "effect"
import { afterEach, describe, expect, it } from "vitest"
import { type Arrangement, Layout, Panel } from "../src/generated/mozaic_ui.ts"
import type { Workspace } from "../src/generated/mozaic_workspace.ts"
import { overlap } from "../src/renderer/canvas.ts"
import { Connection } from "../src/renderer/connection.ts"
import {
  ADD_PANEL,
  JOIN_GROUP,
  LINK_PANEL,
  MAKE_GROUP,
  NOTE_OPENED,
  OPEN_WORKSPACE,
  RENAME_GROUP,
} from "../src/renderer/hosts.ts"
import { type Placing, placeBehind, placeWanted, type WantedPanel } from "../src/renderer/panels.ts"

type Asked = { readonly strm: string; readonly typ: string; readonly payload: unknown }

const channels: MessageChannel[] = []

const daemon = (replies: Record<string, string> = {}) => {
  const channel = new MessageChannel()
  channels.push(channel)
  const asked: Asked[] = []
  channel.port2.onmessage = ({ data }) => {
    const { id, strm, typ, payload } = JSON.parse(data)
    asked.push({ strm, typ, payload: JSON.parse(payload) })
    const value = JSON.stringify(replies[typ] ?? null)
    channel.port2.postMessage(JSON.stringify({ _tag: "replied", id, reply: `{"_tag":"ok","value":${value}}` }))
  }
  return { connection: new Connection(channel.port1), asked }
}

afterEach(() => {
  for (const channel of channels.splice(0)) {
    channel.port1.close()
    channel.port2.close()
  }
})

const layout = Schema.decodeUnknownSync(Layout)({
  arrangement: "arrangement",
  place: "place",
  placeAll: "place-all",
  camera: "camera",
  tabs: "tabs",
  view: "view",
  collapseGroup: "collapse-group",
  collapsePanel: "collapse-panel",
  sections: "sections",
})

const offered = (kind: string, more: Record<string, string> = {}) =>
  [kind, { pkg: kind, kind, panel: Schema.decodeUnknownSync(Panel)({ title: kind, query: "body", ...more }) }] as const

const WEB = offered("mozaic:web", { open: "open" })[1]

const FILE = offered("mozaic:file", { open: "open-path", key: "path", preview: "previewing", keep: "keep" })[1]

const placing = (connection: Connection, previewing: readonly string[] = []): Placing => ({
  laying: { connection, layout: { pkg: "mozaic:canvas", value: layout } },
  offered: new Map([offered("mozaic:terminal", { folder: "folder" }), offered("mozaic:web", { open: "open" })]),
  keys: new Map(),
  links: [],
  size: { w: 400, h: 300 },
  spreads: new Map(),
  now: () => 0,
  titleOf: (panel) => panel,
  previewing: new Set(previewing),
})

const forms: Workspace = {
  workspace: "forms",
  name: "forms",
  glyph: "◆",
  color: "peach",
  panels: [{ panel: "terminal:2", kind: "mozaic:terminal" }],
  groups: [],
  folders: [],
}

const laid = (tabs: Arrangement["tabs"]): Arrangement => ({
  panels: [{ panel: "terminal:2", x: 100, y: 50, w: 600, h: 400 }],
  camera: null,
  tabs,
  collapsed: [],
  view: "canvas",
  collapsedPanels: [],
  sections: null,
  split: null,
})

const page: WantedPanel = {
  kind: "mozaic:web",
  args: '{"url":"http://localhost:4201/"}',
  key: null,
  beside: "terminal:2",
  line: null,
  second: false,
  claude: false,
}

describe("a panel wanted beside one in a workspace behind the one in front", () => {
  it("is placed in that workspace beside it and linked to it, and nothing opens that workspace", async () => {
    const { connection, asked } = daemon()
    const tabs = { open: [], active: null, tiling: "one" } as const
    const panel = await placeBehind(placing(connection), forms, laid(tabs), WEB, page)
    expect(asked).toEqual([
      { strm: panel, typ: "mozaic:web/open", payload: { url: "http://localhost:4201/" } },
      { strm: "forms", typ: "mozaic:canvas/place", payload: { panel, x: 740, y: 50, w: 400, h: 300 } },
      { strm: "mozaic:workspace", typ: ADD_PANEL, payload: { workspace: "forms", panel, kind: "mozaic:web" } },
      { strm: "mozaic:workspace", typ: LINK_PANEL, payload: { panel, terminal: "terminal:2" } },
    ])
    expect(asked.map(({ typ }) => typ)).not.toContain(OPEN_WORKSPACE)
  })

  it("opens as that workspace's tab when it shows tabs, so it's in view when you go there", async () => {
    const { connection, asked } = daemon()
    const tabs = { open: ["terminal:2"], active: "terminal:2", tiling: "one" } as const
    const panel = await placeBehind(placing(connection), forms, laid(tabs), WEB, page)
    expect(asked.at(-1)).toEqual({
      strm: "forms",
      typ: "mozaic:canvas/tabs",
      payload: { open: ["terminal:2", panel], active: panel, tiling: "one" },
    })
    expect(asked.map(({ typ }) => typ)).not.toContain(OPEN_WORKSPACE)
  })
})

describe("a panel wanted beside a sketch, which has a folder but is not a terminal", () => {
  const sketched = (links: Placing["links"]): Placing => {
    const base = placing(daemon().connection)
    return { ...base, offered: new Map([...base.offered, offered("mozaic:sketch", { folder: "folder" })]), links }
  }
  const beside: WantedPanel = { ...page, kind: "mozaic:web", beside: "sketch:1" }
  const workspace: Workspace = {
    ...forms,
    panels: [...forms.panels, { panel: "sketch:1", kind: "mozaic:sketch" }],
  }

  it("is never linked to the sketch as if the sketch were a terminal", async () => {
    const { connection, asked } = daemon()
    await placeWanted({ ...sketched([]), laying: placing(connection).laying }, into(workspace, NO_TABS), WEB, beside)
    expect(asked.map(({ typ }) => typ)).not.toContain(LINK_PANEL)
  })

  it("is linked to the terminal the sketch is linked to", async () => {
    const { connection, asked } = daemon()
    const links = [{ panel: "sketch:1", terminal: "terminal:2" }]
    await placeWanted({ ...sketched(links), laying: placing(connection).laying }, into(workspace, NO_TABS), WEB, beside)
    expect(asked.find(({ typ }) => typ === LINK_PANEL)?.payload).toMatchObject({ terminal: "terminal:2" })
  })
})

const claude: WantedPanel = { ...page, claude: true }

const grouped = (panels: readonly string[]): Workspace => ({
  ...forms,
  groups: [{ group: "g0", name: "Release 1", color: "teal", panels }],
})

const into = (workspace: Workspace, tabs: Arrangement["tabs"]) => ({
  workspace,
  placed: laid(tabs).panels,
  tabs,
})

const NO_TABS = { open: [], active: null, tiling: "one" } as const

const placedRects = (asked: readonly Asked[]) =>
  asked
    .filter(({ typ }) => typ === "mozaic:canvas/place")
    .map(({ payload }) => payload as { x: number; y: number; w: number; h: number })

describe("a panel Claude opens beside a terminal", () => {
  it("forms a group named after the terminal with it when it has none, and tells the terminal's agent", async () => {
    const { connection, asked } = daemon({ [MAKE_GROUP]: "g1" })
    const panel = await placeWanted(placing(connection), into(forms, NO_TABS), WEB, claude)
    expect(asked.map(({ typ, payload }) => [typ, payload])).toEqual([
      ["mozaic:web/open", { url: "http://localhost:4201/" }],
      ["mozaic:canvas/place", { panel, x: 740, y: 50, w: 400, h: 300 }],
      [ADD_PANEL, { workspace: "forms", panel, kind: "mozaic:web" }],
      [LINK_PANEL, { panel, terminal: "terminal:2" }],
      [MAKE_GROUP, { workspace: "forms", panels: ["terminal:2", panel], name: null }],
      [RENAME_GROUP, { workspace: "forms", group: "g1", name: "terminal:2" }],
      [NOTE_OPENED, { panel }],
    ])
    expect(asked.at(-1)?.strm).toBe("terminal:2")
  })

  it("joins the terminal's group when it has one, without forming another", async () => {
    const { connection, asked } = daemon()
    const panel = await placeWanted(placing(connection), into(grouped(["terminal:2"]), NO_TABS), WEB, claude)
    const types = asked.map(({ typ }) => typ)
    expect(types).not.toContain(MAKE_GROUP)
    expect(asked.find(({ typ }) => typ === JOIN_GROUP)?.payload).toEqual({
      workspace: "forms",
      group: "g0",
      panels: [panel],
    })
  })

  it("never becomes the active tab, in the workspace in front or one behind it", async () => {
    const { connection, asked } = daemon()
    const tabs = { open: ["terminal:2"], active: "terminal:2", tiling: "one" } as const
    await placeWanted(placing(connection), into(forms, tabs), WEB, claude)
    await placeBehind(placing(connection), forms, laid(tabs), WEB, claude)
    expect(asked.map(({ typ }) => typ)).not.toContain("mozaic:canvas/tabs")
  })

  it("opens beside a terminal in the nearest clear spot, never on another panel", async () => {
    const { connection, asked } = daemon()
    const taken = { panel: "terminal:3", x: 740, y: 50, w: 400, h: 300 }
    const workspace = { ...forms, panels: [...forms.panels, { panel: "terminal:3", kind: "mozaic:terminal" }] }
    await placeWanted(
      placing(connection),
      { workspace, placed: [...laid(NO_TABS).panels, taken], tabs: NO_TABS },
      WEB,
      claude,
    )
    const [spot] = placedRects(asked)
    expect(spot).toMatchObject({ x: 100, y: 490, w: 400, h: 300 })
  })

  it("spread several opened together in a grid two across, in one group, without covering each other", async () => {
    const { connection, asked } = daemon({ [MAKE_GROUP]: "g1" })
    const together = placing(connection)
    const into_ = into(forms, NO_TABS)
    const panels = await Promise.all(
      [1, 2, 3, 4].map((each) =>
        placeWanted(together, into_, WEB, { ...claude, args: `{"url":"http://localhost:4201/${each}"}` }),
      ),
    )
    const rects = placedRects(asked)
    expect(rects.map(({ x, y }) => [x, y])).toEqual([
      [740, 50],
      [1180, 50],
      [740, 390],
      [1180, 390],
    ])
    for (const [at, rect] of rects.entries()) {
      for (const other of rects.slice(at + 1)) expect(overlap(rect, other)).toBe(0)
    }
    const types = asked.map(({ typ }) => typ)
    expect(types.filter((typ) => typ === MAKE_GROUP)).toHaveLength(1)
    expect(asked.filter(({ typ }) => typ === JOIN_GROUP).map(({ payload }) => payload)).toEqual(
      panels.slice(1).map((panel) => ({ workspace: "forms", group: "g1", panels: [panel] })),
    )
    expect(types.filter((typ) => typ === NOTE_OPENED)).toHaveLength(4)
  })

  it("starts a new grid once ten seconds have passed since the last", async () => {
    const { connection, asked } = daemon({ [MAKE_GROUP]: "g1" })
    let now = 0
    const later = { ...placing(connection), now: () => now }
    await placeWanted(later, into(forms, NO_TABS), WEB, claude)
    now = 10_001
    await placeWanted(later, into(forms, NO_TABS), WEB, claude)
    expect(placedRects(asked).map(({ x, y }) => [x, y])).toEqual([
      [740, 50],
      [740, 50],
    ])
  })

  it("doesn't group or tell anyone when you open the panel yourself", async () => {
    const { connection, asked } = daemon()
    await placeWanted(placing(connection), into(forms, NO_TABS), WEB, { ...claude, claude: false })
    const types = asked.map(({ typ }) => typ)
    for (const typ of [MAKE_GROUP, JOIN_GROUP, NOTE_OPENED]) expect(types).not.toContain(typ)
  })
})

describe("a file opened as a preview", () => {
  const showing = (...files: readonly string[]): Workspace => ({
    ...forms,
    panels: [...forms.panels, ...files.map((panel) => ({ panel, kind: "mozaic:file" }))],
  })
  const preview = (path: string): WantedPanel => ({
    kind: "mozaic:file",
    args: JSON.stringify({ path, preview: true }),
    key: path,
    beside: "terminal:2",
    line: null,
    second: false,
    claude: false,
  })
  const kept = (path: string): WantedPanel => ({ ...preview(path), args: JSON.stringify({ path }) })

  it("takes the panel that is already the preview instead of making another", async () => {
    const { connection, asked } = daemon()
    const panel = await placeWanted(
      placing(connection, ["file:1"]),
      into(showing("file:1"), NO_TABS),
      FILE,
      preview("/repo/b.rs"),
    )
    expect(panel).toBe("file:1")
    expect(asked).toEqual([
      { strm: "file:1", typ: "mozaic:file/open-path", payload: { path: "/repo/b.rs", preview: true } },
    ])
  })

  it("makes a panel of its own when there is no preview, and asks it to open as one", async () => {
    const { connection, asked } = daemon()
    const panel = await placeWanted(placing(connection), into(showing("file:1"), NO_TABS), FILE, preview("/repo/b.rs"))
    expect(panel).not.toBe("file:1")
    expect(asked[0]).toEqual({
      strm: panel,
      typ: "mozaic:file/open-path",
      payload: { path: "/repo/b.rs", preview: true },
    })
  })

  it("leaves a panel showing the file alone, and keeps it when the file is opened for keeps", async () => {
    const { connection, asked } = daemon()
    const together = { ...placing(connection, ["file:1"]), keys: new Map([["file:1", "/repo/a.rs"]]) }
    const workspace = into(showing("file:1"), NO_TABS)
    expect(await placeWanted(together, workspace, FILE, preview("/repo/a.rs"))).toBe("file:1")
    expect(asked).toEqual([])
    expect(await placeWanted(together, workspace, FILE, kept("/repo/a.rs"))).toBe("file:1")
    expect(asked).toEqual([{ strm: "file:1", typ: "mozaic:file/keep", payload: {} }])
  })

  it("never replaces a kept panel: another file opens in a panel of its own", async () => {
    const { connection, asked } = daemon()
    const panel = await placeWanted(placing(connection), into(showing("file:1"), NO_TABS), FILE, preview("/repo/c.rs"))
    expect(panel).not.toBe("file:1")
    expect(asked.map(({ strm }) => strm)).not.toContain("file:1")
  })

  it("is left as an ordinary open for a kind with no preview", async () => {
    const { connection, asked } = daemon()
    const panel = await placeWanted(placing(connection), into(forms, NO_TABS), WEB, {
      ...page,
      args: '{"url":"http://localhost:4201/","preview":true}',
    })
    expect(asked[0]?.strm).toBe(panel)
  })
})
