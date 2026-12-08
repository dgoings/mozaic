import { describe, expect, it } from "vitest"
import type { Pane, TabSplit } from "../src/generated/mozaic_ui.ts"
import {
  cellAt,
  cells,
  closedIn,
  closePane,
  dividers,
  dragged,
  filled,
  fromTiling,
  GRID,
  lineAt,
  middled,
  neighbour,
  openedIn,
  paneAfter,
  placed,
  returned,
  snapLabel,
  splitPane,
  stepped,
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

  describe("dividers", () => {
    const at = (column: number, row: number, columns: number, rows: number): Pane => ({
      panel: `${column}-${row}`,
      column,
      row,
      columns,
      rows,
    })
    const cross: TabSplit = {
      panes: [at(0, 0, 12, 12), at(12, 0, 12, 12), at(0, 12, 12, 12), at(12, 12, 12, 12)],
      focus: 0,
      shown: true,
    }
    const tee: TabSplit = {
      panes: [at(0, 0, 12, 24), at(12, 0, 12, 12), at(12, 12, 12, 12)],
      focus: 0,
      shown: true,
    }

    it("lists one line each way for a cross of four panes, with the panes on each side", () => {
      const lines = dividers(cross)
      expect(lines).toHaveLength(2)
      const [across, down] = lines
      expect(across).toMatchObject({ vertical: true, at: 12, start: 0, end: 24, before: [0, 2], after: [1, 3] })
      expect(down).toMatchObject({ vertical: false, at: 12, start: 0, end: 24, before: [0, 1], after: [2, 3] })
    })

    it("lists a line shared by three panes as one segment and the stacked edge as another", () => {
      const lines = dividers(tee)
      expect(lines).toHaveLength(2)
      expect(lines[0]).toMatchObject({ vertical: true, at: 12, before: [0], after: [1, 2] })
      expect(lines[1]).toMatchObject({ vertical: false, at: 12, start: 12, end: 24, before: [1], after: [2] })
    })

    it("has no lines for a single pane", () => {
      expect(dividers({ panes: [at(0, 0, 24, 24)], focus: 0, shown: true })).toEqual([])
    })

    it("sticks to the sizes within one cell, and not further", () => {
      const line = dividers(cross)[0]
      if (!line) throw new Error("no line")
      expect(dragged(cross, line, 7, false).panes[0]?.columns).toBe(8)
      expect(dragged(cross, line, 13, false).panes[0]?.columns).toBe(12)
      expect(dragged(cross, line, 15, false).panes[0]?.columns).toBe(16)
      expect(dragged(cross, line, 10, false).panes[0]?.columns).toBe(10)
      expect(dragged(cross, line, 10, true).panes[0]?.columns).toBe(10)
      expect(dragged(cross, line, 7, true).panes[0]?.columns).toBe(7)
      expect(dragged(cross, line, 13, true).panes[0]?.columns).toBe(13)
    })

    it("names the snap sizes and nothing between them", () => {
      expect([6, 8, 12, 16, 18].map(snapLabel)).toEqual(["1/4", "1/3", "1/2", "2/3", "3/4"])
      expect(snapLabel(10)).toBeUndefined()
    })

    it("moves every pane edge on the line and leaves the grid covered, whatever the shape", () => {
      for (const split of [cross, tee]) {
        for (const line of dividers(split)) {
          for (let cell = -2; cell <= GRID + 2; cell += 1) {
            for (const free of [true, false]) {
              const next = dragged(split, line, cell, free)
              tiles(next)
              expect(next.panes).toHaveLength(split.panes.length)
              expect(next.focus).toBe(split.focus)
            }
          }
        }
      }
    })

    it("keeps three cells in every pane that touches the line", () => {
      const line = dividers(tee)[0]
      if (!line) throw new Error("no line")
      expect(dragged(tee, line, 0, true).panes.map((pane) => pane.column)).toEqual([0, 3, 3])
      expect(dragged(tee, line, 99, true).panes.map((pane) => pane.columns)).toEqual([21, 3, 3])
    })

    it("moves a segment that spans only some panes without touching the others", () => {
      const line = dividers(tee)[1]
      if (!line) throw new Error("no line")
      const next = dragged(tee, line, 6, true)
      expect(next.panes[0]).toEqual(tee.panes[0])
      expect(next.panes[1]).toMatchObject({ rows: 6 })
      expect(next.panes[2]).toMatchObject({ row: 6, rows: 18 })
    })

    it("returns the same split when the line does not move", () => {
      const line = dividers(cross)[0]
      if (!line) throw new Error("no line")
      expect(dragged(cross, line, 12, true)).toBe(cross)
    })

    it("puts a line midway between the far edges of its two sides", () => {
      const line = dividers(tee)[1]
      if (!line) throw new Error("no line")
      const moved = dragged(tee, line, 18, true)
      const again = dividers(moved)[1]
      if (!again) throw new Error("no line")
      expect(middled(moved, again).panes[1]?.rows).toBe(12)
    })
  })

  describe("pointer cells", () => {
    it("reads the cell under the pointer from the gap's centre, with and without a gap", () => {
      expect(cellAt(250, 500, 0)).toBeCloseTo(12)
      expect(cellAt((12 * (500 - 8)) / 24 + 4, 500, 8)).toBeCloseTo(12)
      expect(cellAt(4, 500, 8)).toBeCloseTo(0)
    })

    it("reads where a dragged line now sits", () => {
      const split: TabSplit = {
        panes: [
          { panel: "a", column: 0, row: 0, columns: 12, rows: 24 },
          { panel: "b", column: 12, row: 0, columns: 12, rows: 24 },
        ],
        focus: 0,
        shown: true,
      }
      const line = dividers(split)[0]
      if (!line) throw new Error("no line")
      expect(lineAt(dragged(split, line, 8, true), line)).toBe(8)
    })
  })
})

const pane = (panel: string, column: number, row: number, columns: number, rows: number): Pane => ({
  panel,
  column,
  row,
  columns,
  rows,
})

const tee: TabSplit = {
  panes: [pane("a", 0, 0, 12, 24), pane("b", 12, 0, 12, 12), pane("c", 12, 12, 12, 12)],
  focus: 0,
  shown: true,
}

describe("moving focus and stepping a divider", () => {
  it("finds the neighbour each way in a three-pane split, and none at an edge", () => {
    expect(neighbour(tee, 0, "right")).toBe(1)
    expect(neighbour(tee, 1, "left")).toBe(0)
    expect(neighbour(tee, 2, "left")).toBe(0)
    expect(neighbour(tee, 1, "down")).toBe(2)
    expect(neighbour(tee, 2, "up")).toBe(1)
    expect(neighbour(tee, 0, "left")).toBeUndefined()
    expect(neighbour(tee, 0, "up")).toBeUndefined()
    expect(neighbour(tee, 0, "down")).toBeUndefined()
    expect(neighbour(tee, 1, "up")).toBeUndefined()
    expect(neighbour(tee, 1, "right")).toBeUndefined()
    expect(neighbour(tee, 2, "down")).toBeUndefined()
    expect(neighbour(tee, 5, "left")).toBeUndefined()
  })

  it("cycles panes in reading order", () => {
    const stacked: TabSplit = {
      panes: [pane("c", 12, 12, 12, 12), pane("a", 0, 0, 12, 24), pane("b", 12, 0, 12, 12)],
      focus: 1,
      shown: true,
    }
    expect(paneAfter(stacked, 1)).toBe(2)
    expect(paneAfter({ ...stacked, focus: 2 }, 1)).toBe(0)
    expect(paneAfter({ ...stacked, focus: 0 }, 1)).toBe(1)
    expect(paneAfter(stacked, -1)).toBe(0)
  })

  it("steps the divider on the side the key points to one cell, and covers the grid", () => {
    const right = stepped(tee, 0, "right")
    expect(right?.panes.map((each) => [each.column, each.columns])).toEqual([
      [0, 13],
      [13, 11],
      [13, 11],
    ])
    if (right) tiles(right)
    const left = stepped(tee, 1, "left")
    expect(left?.panes.map((each) => [each.column, each.columns])).toEqual([
      [0, 11],
      [11, 13],
      [11, 13],
    ])
    const down = stepped(tee, 1, "down")
    expect(down?.panes.map((each) => [each.row, each.rows])).toEqual([
      [0, 24],
      [0, 13],
      [13, 11],
    ])
    if (down) tiles(down)
  })

  it("uses the other side's divider when there is none that way, and nothing when there is no divider", () => {
    expect(stepped(tee, 0, "left")?.panes[0]?.columns).toBe(11)
    expect(stepped(fromTiling(three, 60), 0, "right")).toBeUndefined()
  })

  it("stops at the floor and sends nothing once there", () => {
    let now: TabSplit | undefined = tee
    let presses = 0
    while (now) {
      const next = stepped(now, 1, "left")
      if (!next) break
      now = next
      presses += 1
      expect(presses).toBeLessThan(30)
    }
    expect(now?.panes[1]?.column).toBe(3)
    expect(stepped(now ?? tee, 1, "left")).toBeUndefined()
    tiles(now ?? tee)
  })
})
