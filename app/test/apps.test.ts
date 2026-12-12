import { describe, expect, it } from "vitest"
import {
  appOfPanel,
  appPanel,
  chosenOpening,
  closedApp,
  currentApp,
  dockedStillOnCanvases,
  dockHoverOf,
  dockingSide,
  dockKey,
  droppedApp,
  dueToDock,
  hiddenApp,
  leftTheDock,
  movedApp,
  openedApp,
  openingOf,
  PALETTE,
  panelOfDock,
  railsOf,
  releasedOver,
  storedApps,
  takenOver,
  WORKSPACE_ZONE,
  withoutDock,
  withoutStaleDocks,
} from "../src/renderer/apps.ts"
import { FINISHED_WHILE_AWAY, WORKSPACES } from "../src/renderer/hosts.ts"

const CHANGES = "mozaic:git/changes"

describe("sidebar apps", () => {
  it("open once, at the end, and close", () => {
    expect(openedApp([CHANGES], "mozaic:devtools/builder")).toEqual([CHANGES, "mozaic:devtools/builder"])
    const once = [CHANGES]
    expect(openedApp(once, CHANGES)).toBe(once)
    expect(closedApp([CHANGES, "mozaic:devtools/builder"], CHANGES)).toEqual(["mozaic:devtools/builder"])
  })

  it("read the sections an older window kept, leaving out the retired Claude app", () => {
    expect(storedApps(["question", "ask", "claude", "mozaic:devtools/builder"])).toEqual(["mozaic:devtools/builder"])
    expect(storedApps(["updates", FINISHED_WHILE_AWAY, "mozaic:git/changes"])).toEqual(["mozaic:git/changes"])
    expect(storedApps(null)).toEqual([WORKSPACES])
    expect(currentApp("scratch")).toBe(PALETTE)
    expect(currentApp("scratches")).toBe(PALETTE)
    expect(currentApp("workspaces")).toBe(WORKSPACES)
  })

  const BUILDER = "mozaic:devtools/builder"
  const STACK = "acme:stack/slots"
  const apps = [WORKSPACES, CHANGES, BUILDER, STACK, PALETTE]
  const none = { left: [], top: [], right: [] }

  it("sit on their own side until you place them, new ones after yours", () => {
    expect(railsOf(apps, none)).toEqual({ left: [WORKSPACES], top: [PALETTE], right: [CHANGES, BUILDER, STACK] })
    expect(railsOf(apps, { left: [CHANGES], top: [], right: [STACK, WORKSPACES, CHANGES] })).toEqual({
      left: [CHANGES],
      top: [PALETTE],
      right: [STACK, WORKSPACES, BUILDER],
    })
    expect(railsOf([CHANGES], { left: ["gone:app/x"], top: [], right: [CHANGES] })).toEqual({
      left: [],
      top: [],
      right: [CHANGES],
    })
  })

  it("drop onto either rail before a button or at the end, keeping apps that aren't installed now", () => {
    expect(droppedApp(apps, none, CHANGES, "left", WORKSPACES)).toEqual({
      left: [CHANGES, WORKSPACES],
      top: [PALETTE],
      right: [BUILDER, STACK],
    })
    expect(droppedApp(apps, none, WORKSPACES, "top", PALETTE)).toEqual({
      left: [],
      top: [WORKSPACES, PALETTE],
      right: [CHANGES, BUILDER, STACK],
    })
    expect(droppedApp(apps, { left: [], top: [], right: ["gone:app/x"] }, STACK, "right", CHANGES)).toEqual({
      left: [WORKSPACES],
      top: [PALETTE],
      right: [STACK, CHANGES, BUILDER, "gone:app/x"],
    })
  })

  it("move past the next shown button on their own rail", () => {
    expect(movedApp(apps, none, [], STACK, -1)).toEqual({
      left: [WORKSPACES],
      top: [PALETTE],
      right: [CHANGES, STACK, BUILDER],
    })
    expect(movedApp(apps, none, [BUILDER], STACK, -1)).toEqual({
      left: [WORKSPACES],
      top: [PALETTE],
      right: [STACK, BUILDER, CHANGES],
    })
    expect(movedApp(apps, none, [], WORKSPACES, 1)).toBe(none)
  })

  it("hide and show once", () => {
    expect(hiddenApp([], BUILDER, true)).toEqual([BUILDER])
    const hidden = [BUILDER]
    expect(hiddenApp(hidden, BUILDER, true)).toBe(hidden)
    expect(hiddenApp([BUILDER, CHANGES], BUILDER, false)).toEqual([CHANGES])
  })
})

describe("where an app opens", () => {
  const BUILDER = "mozaic:devtools/builder"
  const nowhere = { sidebar: [], dialog: [], panel: [], popover: [] }

  it("is where its extension puts it until you choose, and choosing again moves it", () => {
    expect(openingOf(BUILDER, "panel", nowhere)).toBe("panel")
    const dialog = chosenOpening(nowhere, BUILDER, "dialog")
    expect(dialog).toEqual({ sidebar: [], dialog: [BUILDER], panel: [], popover: [] })
    expect(openingOf(BUILDER, "panel", dialog)).toBe("dialog")
    const sidebar = chosenOpening(dialog, BUILDER, "sidebar")
    expect(sidebar).toEqual({ sidebar: [BUILDER], dialog: [], panel: [], popover: [] })
    expect(openingOf(BUILDER, "panel", sidebar)).toBe("sidebar")
  })

  it("as a panel, is named by the app", () => {
    expect(appPanel(BUILDER)).toBe("app:mozaic:devtools/builder")
    expect(appOfPanel(appPanel(BUILDER))).toBe(BUILDER)
    expect(appOfPanel("file:1")).toBeUndefined()
  })
})

describe("docked panels on the rails", () => {
  it("are named apart from apps, and dock only to the side rails", () => {
    expect(dockKey("panel:1")).toBe("dock:panel:1")
    expect(panelOfDock(dockKey("panel:1"))).toBe("panel:1")
    expect(panelOfDock("mozaic:catalog/extensions")).toBeUndefined()
    expect(dockingSide("left")).toBe("left")
    expect(dockingSide("right")).toBe("right")
    expect(dockingSide("top")).toBeUndefined()
    expect(dockingSide("tabs")).toBeUndefined()
  })

  const docked = dockKey("panel:1")
  const undocked = [WORKSPACES, CHANGES]

  it("dock again with one button, where dropped, though Put back left the old one on its rail", () => {
    expect(droppedApp(undocked, { left: [], top: [], right: [CHANGES, docked] }, docked, "right", CHANGES)).toEqual({
      left: [WORKSPACES],
      top: [],
      right: [docked, CHANGES],
    })
    expect(droppedApp(undocked, { left: [], top: [], right: [CHANGES, docked] }, docked, "left", null)).toEqual({
      left: [WORKSPACES, docked],
      top: [],
      right: [CHANGES],
    })
  })

  it("leave a rail when the panel is put back, and when no docked panel owns the key", () => {
    const other = dockKey("panel:2")
    const placed = { left: [docked, WORKSPACES], top: [other], right: [CHANGES, docked, other] }
    expect(withoutDock(placed, "panel:1")).toEqual({ left: [WORKSPACES], top: [other], right: [CHANGES, other] })
    expect(withoutStaleDocks(placed, ["panel:2"])).toEqual({
      left: [WORKSPACES],
      top: [other],
      right: [CHANGES, other],
    })
    expect(withoutStaleDocks(placed, [])).toEqual({ left: [WORKSPACES], top: [], right: [CHANGES] })
    expect(withoutStaleDocks(placed, ["panel:1", "panel:2"])).toBe(placed)
  })

  it("light up the side a drag is over only when it docks there", () => {
    expect(dockHoverOf("left")).toBe("left")
    expect(dockHoverOf("right")).toBe("right")
    expect(dockHoverOf("top")).toBeNull()
    expect(dockHoverOf("tabs")).toBeNull()
    expect(dockHoverOf(null)).toBeNull()
  })

  it("show one button for a key a rail saved twice", () => {
    expect(railsOf([CHANGES, docked], { left: [], top: [], right: [docked, CHANGES, docked] })).toEqual({
      left: [],
      top: [],
      right: [docked, CHANGES],
    })
  })
})

describe("a panel kind that starts docked", () => {
  const files = { kind: "files/explorer", dock: "left" as const }
  const notes = { kind: "notes/board", dock: null }

  it("is docked once, and not when a window already docked one", () => {
    expect(dueToDock([files, notes], [], [])).toEqual([files])
    expect(dueToDock([files], [{ kind: "files/explorer" }], [])).toEqual([])
    expect(dueToDock([files], [], ["files/explorer"])).toEqual([])
  })

  it("takes the place of the app it replaces on the rails, or else goes at the end of its side", () => {
    const placed = { left: [WORKSPACES, "files/files", CHANGES], top: [], right: [] }
    expect(takenOver([WORKSPACES, CHANGES], placed, "files/files", "dock:panel:1", "left")).toEqual({
      left: [WORKSPACES, "dock:panel:1", CHANGES],
      top: [],
      right: [],
    })
    const unplaced = { left: [], top: [], right: [] }
    expect(takenOver([WORKSPACES], unplaced, "files/files", "dock:panel:1", "left").left).toEqual([
      WORKSPACES,
      "dock:panel:1",
    ])
    expect(takenOver([WORKSPACES], unplaced, null, "dock:panel:1", "left").left).toEqual([WORKSPACES, "dock:panel:1"])
  })
})

describe("a panel docked or put back by someone other than the window", () => {
  const terminal = { panel: "panel:t" }
  const web = { panel: "panel:w" }
  const forms = { name: "forms", panels: [terminal, web] }
  const sales = { name: "sales", panels: [{ panel: "panel:s" }] }

  it("is found on the canvases it still sits on once it is docked", () => {
    expect(dockedStillOnCanvases([web], [forms, sales])).toEqual([{ workspace: forms, panel: "panel:w" }])
    expect(dockedStillOnCanvases([], [forms, sales])).toEqual([])
  })

  it("is put back when it leaves the dock and sits on no canvas, unless the window is already putting it back", () => {
    const before = [web, terminal]
    expect(leftTheDock(before, [terminal], [sales], new Set())).toEqual([web])
    expect(leftTheDock(before, [terminal], [forms], new Set())).toEqual([])
    expect(leftTheDock(before, [terminal], [sales], new Set(["panel:w"]))).toEqual([])
    expect(leftTheDock(before, before, [sales], new Set())).toEqual([])
  })
})

describe("releasing a panel dragged by its title", () => {
  it("docks into the sidebar or rail it is over, before the item under the pointer", () => {
    expect(releasedOver({ zone: "right", before: "dock:panel:w" })).toEqual({
      docks: { side: "right", before: "dock:panel:w" },
    })
    expect(releasedOver({ zone: "left", before: null })).toEqual({ docks: { side: "left", before: null } })
  })

  it("stays on the canvas anywhere else, including the top rail", () => {
    expect(releasedOver({ zone: "top", before: null })).toEqual({ docks: undefined })
    expect(releasedOver({ zone: WORKSPACE_ZONE, before: null })).toEqual({ docks: undefined })
    expect(releasedOver(null)).toEqual({ docks: undefined })
  })
})
