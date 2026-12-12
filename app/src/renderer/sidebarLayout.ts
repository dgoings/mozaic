export const LAYOUTS = ["tabs", "folding", "stack"] as const

export type SidebarLayout = (typeof LAYOUTS)[number]

export const DEFAULT_LAYOUT: SidebarLayout = "tabs"

export type PaneSide = "left" | "right"

export type Pane = {
  readonly shown: string | null
  readonly split: string | null
  readonly share: number
  readonly hidden: boolean
}

export type SidebarState = {
  readonly left: Pane
  readonly right: Pane
  readonly folded: readonly string[]
}

export const SHARE_MIN = 0.15

export const SHARE_MAX = 0.85

export const SHARE_STEP = 0.05

export const FRESH_PANE: Pane = { shown: null, split: null, share: 0.5, hidden: false }

export const FRESH_STATE: SidebarState = { left: FRESH_PANE, right: FRESH_PANE, folded: [] }

export type Press = { readonly state: SidebarState; readonly change: "open" | "close" | "none" }

export const clampedShare = (share: number) => Math.min(SHARE_MAX, Math.max(SHARE_MIN, share))

export const draggedShare = (top: number, height: number, y: number) =>
  height <= 0 ? FRESH_PANE.share : clampedShare((y - top) / height)

export const pairShown = (pane: Pane, open: readonly string[]) => {
  const upper = pane.shown !== null && open.includes(pane.shown) ? pane.shown : (open[0] ?? null)
  const lower = pane.split !== null && pane.split !== upper && open.includes(pane.split) ? pane.split : null
  return { upper, lower }
}

const withPane = (state: SidebarState, side: PaneSide, pane: Pane): SidebarState => ({ ...state, [side]: pane })

const without = (apps: readonly string[], app: string) => apps.filter((each) => each !== app)

const isShowing = (pane: Pane, open: readonly string[], app: string) => {
  const { upper, lower } = pairShown(pane, open)
  return open.includes(app) && !pane.hidden && (app === upper || app === lower)
}

export const isShown = (
  layout: SidebarLayout,
  state: SidebarState,
  side: PaneSide,
  open: readonly string[],
  app: string,
) => {
  if (!open.includes(app) || state[side].hidden) return false
  if (layout === "tabs") return isShowing(state[side], open, app)
  if (layout === "folding") return !state.folded.includes(app)
  return true
}

const tabShown = (pane: Pane, open: readonly string[], app: string, alt: boolean): Pane => {
  const { upper, lower } = pairShown(pane, open)
  if (pane.hidden) {
    return app === upper || app === lower
      ? { ...pane, hidden: false }
      : { ...pane, shown: app, split: null, hidden: false }
  }
  if (alt && (app === upper || app === lower)) return pane
  if (alt && upper !== null) return { ...pane, shown: upper, split: app }
  return { ...pane, shown: app, split: null }
}

export const tabPressed = (
  state: SidebarState,
  side: PaneSide,
  open: readonly string[],
  app: string,
  alt: boolean,
): SidebarState => {
  const pane = tabShown(state[side], open, app, alt)
  return pane === state[side] ? state : withPane(state, side, pane)
}

const opened = (state: SidebarState, side: PaneSide, app: string): SidebarState =>
  state.folded.includes(app) || state[side].hidden
    ? withPane({ ...state, folded: without(state.folded, app) }, side, { ...state[side], hidden: false })
    : state

export const railPressed = (
  layout: SidebarLayout,
  state: SidebarState,
  side: PaneSide,
  open: readonly string[],
  app: string,
  alt: boolean,
): Press => {
  const pane = state[side]
  const isOpen = open.includes(app)
  if (layout === "tabs") {
    if (isShowing(pane, open, app)) {
      return alt
        ? { state, change: "none" }
        : { state: withPane(state, side, { ...pane, hidden: true }), change: "none" }
    }
    return { state: tabPressed(state, side, open, app, alt), change: isOpen ? "none" : "open" }
  }
  if (!isOpen) return { state: opened(state, side, app), change: "open" }
  if (pane.hidden) return { state: opened(state, side, app), change: "none" }
  if (layout === "stack") return { state, change: "close" }
  return { state: titleClicked(state, app), change: "none" }
}

export const revealed = (
  layout: SidebarLayout,
  state: SidebarState,
  side: PaneSide,
  open: readonly string[],
  app: string,
): Press => {
  const change = open.includes(app) ? "none" : "open"
  if (layout !== "tabs") return { state: opened(state, side, app), change }
  const pane = state[side]
  if (change === "none" && isShowing(pane, open, app)) return { state, change }
  return { state: tabPressed(state, side, open, app, false), change }
}

export const paneToggled = (state: SidebarState, side: PaneSide, open: readonly string[]): SidebarState =>
  open.length === 0 ? state : withPane(state, side, { ...state[side], hidden: !state[side].hidden })

export const tabClosed = (state: SidebarState, side: PaneSide, open: readonly string[], app: string): SidebarState => {
  const pane = state[side]
  const { upper } = pairShown(pane, open)
  const rest = without(open, app)
  const shown = app === upper ? (rest[Math.min(open.indexOf(app), rest.length - 1)] ?? null) : pane.shown
  const split = pane.split === app || pane.split === shown ? null : pane.split
  return withPane({ ...state, folded: without(state.folded, app) }, side, {
    ...pane,
    shown,
    split,
    hidden: rest.length === 0 ? false : pane.hidden,
  })
}

export const splitEnded = (state: SidebarState, side: PaneSide): SidebarState =>
  withPane(state, side, { ...state[side], split: null })

export const shared = (state: SidebarState, side: PaneSide, share: number): SidebarState =>
  withPane(state, side, { ...state[side], share: clampedShare(share) })

export const titleClicked = (state: SidebarState, app: string): SidebarState => ({
  ...state,
  folded: state.folded.includes(app) ? without(state.folded, app) : [...state.folded, app],
})

export const railButton = (left: readonly string[], right: readonly string[], number: number) =>
  [...left, ...right][number - 1]

export const railNumbered = (command: string) => {
  const number = /^show-rail-([1-9])$/.exec(command)?.[1]
  return number === undefined ? null : Number(number)
}

export const paneToggling = (command: string): PaneSide | null =>
  command === "toggle-left-sidebar" ? "left" : command === "toggle-right-sidebar" ? "right" : null

export const tabStripShown = (layout: SidebarLayout, open: readonly string[]) => layout === "tabs" && open.length > 1
