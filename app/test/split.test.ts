import { describe, expect, it } from "vitest"
import type { Pane, TabSplit } from "../src/generated/mozaic_ui.ts"
import {
  cells,
  closedIn,
  closePane,
  filled,
  fromTiling,
  GRID,
  openedIn,
  placed,
  returned,
  splitPane,
} from "../src/renderer/split.ts"
import type { TabState } from "../src/renderer/tabs.ts"

const area = (split: TabSplit) => split.panes.reduce((sum, pane) => sum + pane.columns * pane.rows, 0)

const overlaps = (a: Pane, b: Pane) =>
  a.column < b.column + b.columns && b.column < a.column + a.columns && a.row < b.row + b.rows && b.row < a.row + a.rows

const tiles = (split: TabSplit) => {
  expect(area(split)).toBe(GRID * GRID)
  split.panes.forEach((pane, at) => {
    expect(pane.column + pane.columns).toBeLessThanOrEqual(GRID)
    expect(pane.row + pane.rows).toBeLessThanOrEqual(GRID)
    expect(Math.min(pane.columns, pane.rows)).toBeGreaterThanOrEqual(3)
    for (const other of split.panes.slice(at + 1)) expect(overlaps(pane, other)).toBe(false)
  })
}

const three: TabState = { open: ["a", "b", "c"], active: "b", tiling: "one" }

describe("a split", () => {
  it("starts from each tiling and covers the grid", () => {
    const one = fromTiling(three, 60)
    tiles(one)
    expect(one.panes).toEqual([{ panel: "b", column: 0, row: 0, columns: 24, rows: 24 }])
    expect(one.shown).toBe(true)

    const side = fromTiling({ ...three, tiling: "sideBySide" }, 60)
    tiles(side)
    expect(side.panes.map((pane) => [pane.panel, pane.column, pane.columns])).toEqual([
      ["a", 0, 8],
      ["b", 8, 8],
      ["c", 16, 8],
    ])
    expect(side.focus).toBe(1)

    const grid = fromTiling({ ...three, tiling: "grid" }, 60)
    tiles(grid)
    expect(grid.panes.map((pane) => pane.panel)).toEqual(["a", "b", "c", null])

    const main = fromTiling({ ...three, tiling: "mainStack" }, 60)
    tiles(main)
    expect(main.panes[0]).toEqual({ panel: "b", column: 0, row: 0, columns: 14, rows: 24 })
    expect(main.panes.slice(1).map((pane) => [pane.panel, pane.row, pane.rows])).toEqual([
      ["a", 0, 12],
      ["c", 12, 12],
    ])
  })

  it("rounds side by side columns to whole cells", () => {
    const five = fromTiling({ open: ["a", "b", "c", "d", "e"], active: "a", tiling: "sideBySide" }, 60)
    tiles(five)
    expect(five.panes.map((pane) => pane.columns)).toEqual([5, 5, 4, 5, 5])
  })

  it("halves a pane to whole cells and focuses the new empty one", () => {
    const one = fromTiling(three, 60)
    const right = splitPane(one, 0, "right")
    expect(right?.panes).toEqual([
      { panel: "b", column: 0, row: 0, columns: 12, rows: 24 },
      { panel: null, column: 12, row: 0, columns: 12, rows: 24 },
    ])
    expect(right?.focus).toBe(1)
    const odd = splitPane({ ...one, panes: [{ panel: "b", column: 0, row: 0, columns: 7, rows: 24 }] }, 0, "right")
    expect(odd?.panes.map((pane) => pane.columns)).toEqual([4, 3])
  })

  it("refuses a split that leaves a half under 3 cells", () => {
    const narrow: TabSplit = {
      panes: [
        { panel: "a", column: 0, row: 0, columns: 5, rows: 24 },
        { panel: "b", column: 5, row: 0, columns: 19, rows: 24 },
      ],
      focus: 0,
      shown: true,
    }
    expect(splitPane(narrow, 0, "right")).toBeUndefined()
    expect(splitPane(narrow, 0, "down")).toBeDefined()
  })

  it("closes a pane without leaving a hole after three halvings", () => {
    const start = fromTiling(three, 60)
    const first = splitPane(start, 0, "right")
    const second = first && splitPane(first, 1, "down")
    const third = second && splitPane(second, 0, "down")
    if (!third) throw new Error("the halvings were refused")
    tiles(third)
    for (const at of third.panes.keys()) {
      const closed = closePane(third, at)
      if (!closed) throw new Error(`closing pane ${at} was refused`)
      tiles(closed)
      expect(closed.panes).toHaveLength(third.panes.length - 1)
    }
  })

  it("refuses to close the last pane", () => {
    expect(closePane(fromTiling(three, 60), 0)).toBeUndefined()
  })

  it("places each pane on the CSS grid", () => {
    const side = fromTiling({ ...three, tiling: "sideBySide" }, 60)
    expect(cells(side).map(({ column, row }) => [column, row])).toEqual([
      ["1 / span 8", "1 / span 24"],
      ["9 / span 8", "1 / span 24"],
      ["17 / span 8", "1 / span 24"],
    ])
  })

  describe("with tabs", () => {
    const two = (focus: number, a: string | null, b: string | null, c: string | null = "x"): TabSplit => ({
      panes: [
        { panel: a, column: 0, row: 0, columns: 12, rows: 24 },
        { panel: b, column: 12, row: 0, columns: 12, rows: 12 },
        { panel: c, column: 12, row: 12, columns: 12, rows: 12 },
      ],
      focus,
      shown: true,
    })

    it("finds the pane holding a panel", () => {
      expect(placed(two(0, "a", "b"), "b")).toBe(1)
      expect(placed(two(0, "a", "b"), "z")).toBeUndefined()
    })

    it("puts a new tab in the focused pane when it is empty", () => {
      const next = filled(two(1, "a", null, null), "n")
      expect(next.panes.map((pane) => pane.panel)).toEqual(["a", "n", null])
      expect(next.focus).toBe(1)
    })

    it("puts a new tab in the first empty pane when the focused one is full", () => {
      const next = filled(two(0, "a", "b", null), "n")
      expect(next.panes.map((pane) => pane.panel)).toEqual(["a", "b", "n"])
      expect(next.focus).toBe(2)
    })

    it("replaces the focused pane's panel when no pane is empty, keeping it a tab", () => {
      const tabs: TabState = { open: ["a", "b", "x"], active: "a", tiling: "one" }
      const { tabs: after, split } = openedIn(tabs, two(0, "a", "b"), "n")
      expect(split.panes.map((pane) => pane.panel)).toEqual(["n", "b", "x"])
      expect(after).toEqual({ open: ["a", "b", "x", "n"], active: "n", tiling: "one" })
    })

    it("focuses the pane of a tab that is already in one, and leaves the panes alone", () => {
      const before = two(0, "a", "b")
      const next = filled(before, "b")
      expect(next.panes).toEqual(before.panes)
      expect(next.focus).toBe(1)
    })

    it("closes the pane of a closed tab and keeps every other tab", () => {
      const tabs: TabState = { open: ["a", "b", "x"], active: "b", tiling: "one" }
      const { tabs: after, split } = closedIn(tabs, two(1, "a", "b"), "b")
      tiles(split)
      expect(split.panes.map((pane) => pane.panel)).toEqual(["a", "x"])
      expect(after.open).toEqual(["a", "x"])
      expect(after.active).toBe(split.panes[split.focus]?.panel)
    })

    it("empties the only pane when its tab closes, so nothing is dropped from the grid", () => {
      const one = fromTiling({ open: ["a"], active: "a", tiling: "one" }, 60)
      const { tabs, split } = closedIn({ open: ["a"], active: "a", tiling: "one" }, one, "a")
      expect(split.panes).toEqual([{ panel: null, column: 0, row: 0, columns: 24, rows: 24 }])
      expect(tabs.open).toEqual([])
      expect(tabs.active).toBeNull()
    })

    it("closing a tab that is in no pane leaves the panes as they were", () => {
      const before = two(0, "a", "b")
      const tabs: TabState = { open: ["a", "b", "x", "loose"], active: "a", tiling: "one" }
      const { tabs: after, split } = closedIn(tabs, before, "loose")
      expect(split).toBe(before)
      expect(after.open).toEqual(["a", "b", "x"])
    })

    it("brings the split back with the shown tab focused and every pane kept", () => {
      const hidden = { ...two(0, "a", "b"), shown: false }
      const back = returned(hidden, "b")
      expect(back.shown).toBe(true)
      expect(back.focus).toBe(1)
      expect(back.panes).toEqual(hidden.panes)
      expect(returned(hidden, "loose").focus).toBe(0)
    })
  })
})
