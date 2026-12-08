import { describe, expect, it } from "vitest"
import { closed, inFront, members, NO_TABS, only, opened, preferred, stepped, tiled } from "../src/renderer/tabs.ts"

describe("tabs", () => {
  it("go to the open panel you're looking at, then one open as a tab, then the newest", () => {
    const showing = [{ panel: "a" }, { panel: "b" }, { panel: "c" }]
    const tabs = { open: ["b", "c"], active: "c", tiling: "one" } as const
    expect(preferred(tabs, showing)?.panel).toBe("c")
    expect(preferred({ ...tabs, active: "x" }, showing)?.panel).toBe("b")
    expect(preferred(NO_TABS, showing)?.panel).toBe("c")
    expect(preferred(tabs, [])).toBeUndefined()
  })

  it("step from Overview through the open tabs and around again", () => {
    const tabs = { open: ["a", "b"], active: null, tiling: "one" } as const
    expect(stepped(tabs, 1).active).toBe("a")
    expect(stepped({ ...tabs, active: "b" }, 1).active).toBeNull()
    expect(stepped(tabs, -1).active).toBe("b")
    expect(stepped(NO_TABS, 1)).toEqual(NO_TABS)
  })

  it("opens a panel once, makes it active, and closing it moves to its neighbour", () => {
    const tabs = opened(opened(opened(NO_TABS, "a"), "b"), "a")
    expect(tabs).toEqual({ open: ["a", "b"], active: "a", tiling: "one" })
    expect(closed(tabs, "a")).toEqual({ open: ["b"], active: "b", tiling: "one" })
    expect(closed(opened(tabs, "b"), "b").active).toBe("a")
    expect(closed(closed(tabs, "a"), "b")).toEqual(NO_TABS)
    expect(closed({ ...tabs, active: null }, "a").active).toBeNull()
  })

  it("put the tiled panels in front, or every panel when the canvas or list is showing", () => {
    const panels = ["a", "b", "c"]
    const tabs = { open: ["a", "b", "gone"], active: "b", tiling: "one" } as const
    expect(inFront(tabs, panels)).toEqual(["b"])
    expect(inFront({ ...tabs, tiling: "sideBySide" }, panels)).toEqual(["a", "b"])
    expect(inFront({ ...tabs, active: null }, panels)).toEqual(panels)
    expect(inFront({ ...tabs, active: "gone" }, panels)).toEqual(panels)
  })

  it("puts the panels in panes in front while a split is shown, and only those", () => {
    const panels = ["a", "b", "c"]
    const tabs = { open: ["a", "b", "c"], active: "a", tiling: "one" } as const
    const split = {
      panes: [
        { panel: "a", column: 0, row: 0, columns: 12, rows: 24 },
        { panel: "gone", column: 12, row: 0, columns: 12, rows: 12 },
        { panel: null, column: 12, row: 12, columns: 12, rows: 12 },
      ],
      focus: 0,
      shown: true,
    }
    expect(inFront(tabs, panels, split)).toEqual(["a"])
    expect(inFront(tabs, panels, { ...split, shown: false })).toEqual(["a"])
    expect(inFront({ ...tabs, active: null }, panels, split)).toEqual(panels)
    expect(inFront({ ...tabs, tiling: "sideBySide" }, panels, { ...split, shown: false })).toEqual(["a", "b", "c"])
  })

  it("shows only the panels still in the workspace", () => {
    const tabs = { open: ["a", "b"], active: "b", tiling: "grid" } as const
    expect(members(tabs, ["a", "b"])).toBe(tabs)
    expect(members(tabs, ["a"])).toEqual({ open: ["a"], active: null, tiling: "grid" })
  })

  it("lays out one pane, side by side, 2 × 2, or the active one as main beside a stack", () => {
    const three = { open: ["a", "b", "c"], active: "b", tiling: "one" } as const
    expect(tiled(three).cells).toEqual([{ panel: "b", column: "1", row: "1" }])
    expect(tiled({ ...three, tiling: "sideBySide" }).cells.map((cell) => cell.column)).toEqual(["1", "2", "3"])
    const grid = tiled({ ...three, tiling: "grid" })
    expect(grid.rows).toBe("repeat(2, minmax(0, 1fr))")
    expect(grid.cells.map((cell) => `${cell.column},${cell.row}`)).toEqual(["1,1", "2,1", "1,2"])
    const stacked = tiled({ ...three, tiling: "mainStack" })
    expect(stacked.columns).toBe("minmax(0, 60fr) minmax(0, 40fr)")
    expect(tiled({ ...three, tiling: "mainStack" }, 70).columns).toBe("minmax(0, 70fr) minmax(0, 30fr)")
    expect(stacked.cells).toEqual([
      { panel: "b", column: "1", row: "1 / span 2" },
      { panel: "a", column: "2", row: "1" },
      { panel: "c", column: "2", row: "2" },
    ])
    expect(tiled({ ...three, active: null }).cells).toEqual([])
    expect(only({ ...three, tiling: "grid" }, "c")).toEqual({ open: ["a", "b", "c"], active: "c", tiling: "one" })
  })
})
