import type { TabSplit, Tabs, Tiling } from "../generated/mozaic_ui.ts"

export type TabState = Tabs
export type Cell = { readonly panel: string; readonly column: string; readonly row: string }
export type Tiled = { readonly columns: string; readonly rows: string; readonly cells: readonly Cell[] }

export const NO_TABS: TabState = { open: [], active: null, tiling: "one" }

export const TILINGS: readonly { readonly tiling: Tiling; readonly name: string }[] = [
  { tiling: "one", name: "One at a time" },
  { tiling: "sideBySide", name: "Side by side" },
  { tiling: "grid", name: "2 × 2" },
  { tiling: "mainStack", name: "Main + stack" },
]

export const opened = (tabs: TabState, panel: string): TabState => ({
  ...tabs,
  open: tabs.open.includes(panel) ? tabs.open : [...tabs.open, panel],
  active: panel,
})

export const preferred = <A extends { readonly panel: string }>(tabs: TabState, showing: readonly A[]) =>
  showing.find(({ panel }) => panel === tabs.active) ??
  showing.find(({ panel }) => tabs.open.includes(panel)) ??
  showing.at(-1)

export const closed = (tabs: TabState, panel: string): TabState => {
  const at = tabs.open.indexOf(panel)
  const open = tabs.open.filter((each) => each !== panel)
  const active = tabs.active === panel ? (open[Math.min(at, open.length - 1)] ?? null) : tabs.active
  return { ...tabs, open, active }
}

export const stepped = (tabs: TabState, by: 1 | -1): TabState => {
  const order = [null, ...tabs.open]
  const at = Math.max(0, order.indexOf(tabs.active))
  return { ...tabs, active: order[(at + by + order.length) % order.length] ?? null }
}

export const only = (tabs: TabState, panel: string): TabState => ({ ...tabs, active: panel, tiling: "one" })

export const members = (tabs: TabState, panels: readonly string[]): TabState => {
  const open = tabs.open.filter((panel) => panels.includes(panel))
  const active = tabs.active !== null && open.includes(tabs.active) ? tabs.active : null
  return open.length === tabs.open.length && active === tabs.active ? tabs : { ...tabs, open, active }
}

export const inFront = (
  tabs: TabState,
  panels: readonly string[],
  split: TabSplit | null = null,
): readonly string[] => {
  const shown = members(tabs, panels)
  if (shown.active === null) return panels
  if (split?.shown !== true) return tiled(shown).cells.map(({ panel }) => panel)
  return split.panes.flatMap(({ panel }) => (panel !== null && shown.open.includes(panel) ? [panel] : []))
}

const repeat = (count: number, size: string) => `repeat(${Math.max(count, 1)}, ${size})`

export const tiled = (tabs: TabState, share = 60): Tiled => {
  const { open, active, tiling } = tabs
  if (active === null) return { columns: "1fr", rows: "1fr", cells: [] }
  if (tiling === "one" || open.length === 1) {
    return { columns: "minmax(0, 1fr)", rows: "minmax(0, 1fr)", cells: [{ panel: active, column: "1", row: "1" }] }
  }
  if (tiling === "sideBySide") {
    return {
      columns: repeat(open.length, "minmax(0, 1fr)"),
      rows: "minmax(0, 1fr)",
      cells: open.map((panel, at) => ({ panel, column: `${at + 1}`, row: "1" })),
    }
  }
  if (tiling === "grid") {
    const columns = Math.min(2, open.length)
    return {
      columns: repeat(columns, "minmax(0, 1fr)"),
      rows: repeat(Math.ceil(open.length / columns), "minmax(0, 1fr)"),
      cells: open.map((panel, at) => ({
        panel,
        column: `${(at % columns) + 1}`,
        row: `${Math.floor(at / columns) + 1}`,
      })),
    }
  }
  const stack = open.filter((panel) => panel !== active)
  return {
    columns: `minmax(0, ${share}fr) minmax(0, ${100 - share}fr)`,
    rows: repeat(stack.length, "minmax(0, 1fr)"),
    cells: [
      { panel: active, column: "1", row: `1 / span ${stack.length}` },
      ...stack.map((panel, at) => ({ panel, column: "2", row: `${at + 1}` })),
    ],
  }
}
