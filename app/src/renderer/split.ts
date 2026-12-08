import type { Pane, TabSplit } from "../generated/mozaic_ui.ts"
import { cycled, type Direction } from "./canvas.ts"
import { closed, opened, type TabState } from "./tabs.ts"

export const GRID = 24
export const LEAST = 3
export const TRACKS = `repeat(${GRID}, minmax(0, 1fr))`

export type Axis = "right" | "down"
export type PaneCell = { readonly pane: Pane; readonly at: number; readonly column: string; readonly row: string }

const MOST = GRID / LEAST

const edges = (count: number) => Array.from({ length: count + 1 }, (_, at) => Math.round((at * GRID) / count))

const spans = (count: number) => {
  const cuts = edges(count)
  return cuts.slice(0, -1).map((start, at) => ({ start, size: (cuts[at + 1] ?? GRID) - start }))
}

const pane = (panel: string | null, column: number, row: number, columns: number, rows: number): Pane => ({
  panel,
  column,
  row,
  columns,
  rows,
})

const focusOn = (panes: readonly Pane[], panel: string | null) =>
  Math.max(
    0,
    panes.findIndex((each) => each.panel === panel),
  )

const started = (panes: readonly Pane[], active: string | null): TabSplit => ({
  panes,
  focus: focusOn(panes, active),
  shown: true,
})

const sideBySide = (open: readonly string[]) =>
  spans(open.length).map(({ start, size }, at) => pane(open[at] ?? null, start, 0, size, GRID))

const grid = (open: readonly string[]) => {
  const columns = spans(2)
  const rows = spans(Math.ceil(open.length / 2))
  return rows.flatMap((row, down) =>
    columns.map((column, across) =>
      pane(open[down * 2 + across] ?? null, column.start, row.start, column.size, row.size),
    ),
  )
}

const mainStack = (active: string, stack: readonly string[], share: number) => {
  const main = Math.min(GRID - LEAST, Math.max(LEAST, Math.round((share * GRID) / 100)))
  return [
    pane(active, 0, 0, main, GRID),
    ...spans(stack.length).map(({ start, size }, at) => pane(stack[at] ?? null, main, start, GRID - main, size)),
  ]
}

export const fromTiling = ({ open, active, tiling }: TabState, share: number): TabSplit => {
  const front = active ?? open[0] ?? null
  if (front === null || tiling === "one" || open.length < 2) return started([pane(front, 0, 0, GRID, GRID)], front)
  if (tiling === "sideBySide") return started(sideBySide(open.slice(0, MOST)), front)
  if (tiling === "grid") return started(grid(open.slice(0, MOST * 2)), front)
  const stack = open.filter((panel) => panel !== front).slice(0, MOST)
  return started(stack.length === 0 ? [pane(front, 0, 0, GRID, GRID)] : mainStack(front, stack, share), front)
}

const halves = (size: number) => {
  const first = Math.ceil(size / 2)
  return size - first < LEAST ? undefined : { first, second: size - first }
}

export const splitPane = (split: TabSplit, at: number, axis: Axis): TabSplit | undefined => {
  const old = split.panes[at]
  if (!old) return undefined
  const cut = halves(axis === "right" ? old.columns : old.rows)
  if (!cut) return undefined
  const [kept, added] =
    axis === "right"
      ? [{ ...old, columns: cut.first }, pane(null, old.column + cut.first, old.row, cut.second, old.rows)]
      : [{ ...old, rows: cut.first }, pane(null, old.column, old.row + cut.first, old.columns, cut.second)]
  return {
    ...split,
    panes: [...split.panes.slice(0, at), kept, added, ...split.panes.slice(at + 1)],
    focus: at + 1,
  }
}

type Side = {
  readonly touches: (gone: Pane, other: Pane) => boolean
  readonly grown: (gone: Pane, other: Pane) => Pane
  readonly length: (pane: Pane) => number
}

const within = (start: number, size: number, outer: number, outerSize: number) =>
  start >= outer && start + size <= outer + outerSize

const SIDES: readonly Side[] = [
  {
    touches: (gone, other) =>
      other.column + other.columns === gone.column && within(other.row, other.rows, gone.row, gone.rows),
    grown: (gone, other) => ({ ...other, columns: other.columns + gone.columns }),
    length: (pane) => pane.rows,
  },
  {
    touches: (gone, other) =>
      other.row + other.rows === gone.row && within(other.column, other.columns, gone.column, gone.columns),
    grown: (gone, other) => ({ ...other, rows: other.rows + gone.rows }),
    length: (pane) => pane.columns,
  },
  {
    touches: (gone, other) =>
      other.column === gone.column + gone.columns && within(other.row, other.rows, gone.row, gone.rows),
    grown: (gone, other) => ({ ...other, column: gone.column, columns: other.columns + gone.columns }),
    length: (pane) => pane.rows,
  },
  {
    touches: (gone, other) =>
      other.row === gone.row + gone.rows && within(other.column, other.columns, gone.column, gone.columns),
    grown: (gone, other) => ({ ...other, row: gone.row, rows: other.rows + gone.rows }),
    length: (pane) => pane.columns,
  },
]

export const closePane = (split: TabSplit, at: number): TabSplit | undefined => {
  const gone = split.panes[at]
  if (!gone || split.panes.length < 2) return undefined
  const side = SIDES.find(({ touches, length }) => {
    const beside = split.panes.filter((other) => touches(gone, other))
    return beside.reduce((sum, other) => sum + length(other), 0) === length(gone)
  })
  if (!side) return undefined
  const grownAt = split.panes.findIndex((other) => side.touches(gone, other))
  const panes = split.panes
    .map((other) => (side.touches(gone, other) ? side.grown(gone, other) : other))
    .filter((_, each) => each !== at)
  return { ...split, panes, focus: grownAt > at ? grownAt - 1 : grownAt }
}

export const focused = (split: TabSplit, at: number): TabSplit => ({ ...split, focus: at })

export const fillPane = (split: TabSplit, at: number, panel: string): TabSplit => ({
  ...split,
  panes: split.panes.map((each, index) =>
    index === at ? { ...each, panel } : each.panel === panel ? { ...each, panel: null } : each,
  ),
  focus: at,
})

export const showing = (split: TabSplit, open: readonly string[]): TabSplit => {
  const stale = split.panes.some((each) => each.panel !== null && !open.includes(each.panel))
  if (!stale) return split
  return {
    ...split,
    panes: split.panes.map((each) =>
      each.panel !== null && !open.includes(each.panel) ? { ...each, panel: null } : each,
    ),
  }
}

export const inPanes = (split: TabSplit): ReadonlySet<string> =>
  new Set(split.panes.flatMap((each) => (each.panel === null ? [] : [each.panel])))

export const cells = (split: TabSplit): readonly PaneCell[] =>
  split.panes.map((each, at) => ({
    pane: each,
    at,
    column: `${each.column + 1} / span ${each.columns}`,
    row: `${each.row + 1} / span ${each.rows}`,
  }))

export const placed = (split: TabSplit, panel: string): number | undefined => {
  const at = split.panes.findIndex((each) => each.panel === panel)
  return at < 0 ? undefined : at
}

export const filled = (split: TabSplit, panel: string): TabSplit => {
  const held = placed(split, panel)
  if (held !== undefined) return focused(split, held)
  const focus = split.panes[split.focus] ? split.focus : 0
  const empty = split.panes.findIndex((each) => each.panel === null)
  const at = split.panes[focus]?.panel === null || empty < 0 ? focus : empty
  return fillPane(split, at, panel)
}

export const synced = (tabs: TabState, split: TabSplit): TabState => {
  const panel = split.panes[split.focus]?.panel ?? null
  return panel !== null && tabs.open.includes(panel) && panel !== tabs.active ? { ...tabs, active: panel } : tabs
}

export type Arranged = { readonly tabs: TabState; readonly split: TabSplit }

export const openedIn = (tabs: TabState, split: TabSplit, panel: string): Arranged => {
  const next = filled(split, panel)
  return { tabs: synced(opened(tabs, panel), next), split: next }
}

const emptied = (split: TabSplit, at: number): TabSplit => ({
  ...split,
  panes: split.panes.map((each, index) => (index === at ? { ...each, panel: null } : each)),
})

export const closedIn = (tabs: TabState, split: TabSplit, panel: string): Arranged => {
  const at = placed(split, panel)
  const next = at === undefined ? split : (closePane(split, at) ?? emptied(split, at))
  const left = closed(tabs, panel)
  return { tabs: synced(left, next), split: next }
}

export const returned = (split: TabSplit, active: string | null): TabSplit => {
  const at = active === null ? undefined : placed(split, active)
  return { ...(at === undefined ? split : focused(split, at)), shown: true }
}

export type Segment = {
  readonly vertical: boolean
  readonly at: number
  readonly start: number
  readonly end: number
  readonly before: readonly number[]
  readonly after: readonly number[]
}

const SNAPS: ReadonlyMap<number, string> = new Map([
  [6, "1/4"],
  [8, "1/3"],
  [12, "1/2"],
  [16, "2/3"],
  [18, "3/4"],
])

export const snapLabel = (at: number): string | undefined => SNAPS.get(at)

const owners = (split: TabSplit) => {
  const owned = Array.from({ length: GRID }, () => Array<number | undefined>(GRID).fill(undefined))
  split.panes.forEach((each, at) => {
    for (let row = each.row; row < each.row + each.rows; row += 1)
      for (let column = each.column; column < each.column + each.columns; column += 1) {
        const line = owned[row]
        if (line) line[column] = at
      }
  })
  return owned
}

const lines = (owned: readonly (readonly (number | undefined)[])[], vertical: boolean): Segment[] => {
  const side = (line: number, along: number) => (vertical ? owned[along]?.[line] : owned[line]?.[along])
  const found: Segment[] = []
  for (let at = 1; at < GRID; at += 1) {
    let run: { start: number; before: Set<number>; after: Set<number> } | undefined
    const close = (end: number) => {
      if (run) found.push({ vertical, at, start: run.start, end, before: [...run.before], after: [...run.after] })
      run = undefined
    }
    for (let along = 0; along < GRID; along += 1) {
      const before = side(at - 1, along)
      const after = side(at, along)
      if (before === undefined || after === undefined || before === after) {
        close(along)
        continue
      }
      run ??= { start: along, before: new Set(), after: new Set() }
      run.before.add(before)
      run.after.add(after)
    }
    close(GRID)
  }
  return found
}

export const dividers = (split: TabSplit): readonly Segment[] => {
  const owned = owners(split)
  return [...lines(owned, true), ...lines(owned, false)]
}

const startOf = (each: Pane, vertical: boolean) => (vertical ? each.column : each.row)
const sizeOf = (each: Pane, vertical: boolean) => (vertical ? each.columns : each.rows)

const sides = (split: TabSplit, { before, after }: Segment) => ({
  before: before.flatMap((at) => split.panes[at] ?? []),
  after: after.flatMap((at) => split.panes[at] ?? []),
})

export const reach = (split: TabSplit, segment: Segment) => {
  const { before, after } = sides(split, segment)
  const { vertical } = segment
  return {
    least: Math.max(...before.map((each) => startOf(each, vertical) + LEAST)),
    most: Math.min(...after.map((each) => startOf(each, vertical) + sizeOf(each, vertical) - LEAST)),
  }
}

const stuck = (cell: number) => {
  const near = [...SNAPS.keys()].filter((snap) => Math.abs(snap - cell) <= 1)
  const [first, ...rest] = near
  if (first === undefined) return cell
  return rest.reduce((best, snap) => (Math.abs(snap - cell) <= Math.abs(best - cell) ? snap : best), first)
}

export const dragged = (split: TabSplit, segment: Segment, cell: number, free: boolean): TabSplit => {
  const { vertical } = segment
  const { least, most } = reach(split, segment)
  const whole = Math.round(cell)
  const target = Math.min(most, Math.max(least, free ? whole : stuck(whole)))
  if (target === segment.at) return split
  const moved = (each: Pane, at: number): Pane => {
    const start = startOf(each, vertical)
    const size = sizeOf(each, vertical)
    if (segment.before.includes(at))
      return vertical ? { ...each, columns: target - start } : { ...each, rows: target - start }
    if (segment.after.includes(at))
      return vertical
        ? { ...each, column: target, columns: start + size - target }
        : { ...each, row: target, rows: start + size - target }
    return each
  }
  return { ...split, panes: split.panes.map(moved) }
}

export const middled = (split: TabSplit, segment: Segment): TabSplit => {
  const { least, most } = reach(split, segment)
  return dragged(split, segment, (least - LEAST + most + LEAST) / 2, true)
}

export const lineAt = (split: TabSplit, segment: Segment): number => {
  const first = split.panes[segment.after[0] ?? 0]
  return first ? startOf(first, segment.vertical) : segment.at
}

export const cellAt = (offset: number, size: number, gap: number): number => (offset - gap / 2) / ((size - gap) / GRID)

const lengthwise = (direction: Direction) => direction === "left" || direction === "right"

const forwards = (direction: Direction) => direction === "right" || direction === "down"

const overlap = (one: Pane, other: Pane, vertical: boolean) =>
  Math.min(startOf(one, vertical) + sizeOf(one, vertical), startOf(other, vertical) + sizeOf(other, vertical)) -
  Math.max(startOf(one, vertical), startOf(other, vertical))

export const neighbour = (split: TabSplit, at: number, direction: Direction): number | undefined => {
  const from = split.panes[at]
  if (!from) return undefined
  const vertical = lengthwise(direction)
  const edge = forwards(direction) ? startOf(from, vertical) + sizeOf(from, vertical) : startOf(from, vertical)
  const touching = split.panes.flatMap((other, index) => {
    const meets = forwards(direction) ? startOf(other, vertical) : startOf(other, vertical) + sizeOf(other, vertical)
    const shared = overlap(from, other, !vertical)
    return index !== at && meets === edge && shared > 0 ? [{ index, shared }] : []
  })
  return touching.reduce<{ index: number; shared: number } | undefined>(
    (best, each) => (best === undefined || each.shared > best.shared ? each : best),
    undefined,
  )?.index
}

export const paneAfter = (split: TabSplit, by: 1 | -1): number | undefined => {
  const order = split.panes
    .map((each, at) => ({ at, row: each.row, column: each.column }))
    .sort((a, b) => a.row - b.row || a.column - b.column || a.at - b.at)
    .map(({ at }) => at)
  return cycled(order, split.focus, by)
}

export const stepped = (split: TabSplit, at: number, direction: Direction): TabSplit | undefined => {
  const vertical = lengthwise(direction)
  const forward = forwards(direction)
  const along = dividers(split).filter((segment) => segment.vertical === vertical)
  const touching = (side: "before" | "after") => along.find((segment) => segment[side].includes(at))
  const segment = forward ? (touching("before") ?? touching("after")) : (touching("after") ?? touching("before"))
  if (!segment) return undefined
  const next = dragged(split, segment, segment.at + (forward ? 1 : -1), true)
  return next === split ? undefined : next
}
