import type { Item } from "../generated/mozaic_ui.ts"
import { FINISHED_WHILE_AWAY, WORKSPACES } from "./hosts.ts"
import { placedBefore } from "./sortable.ts"

export const PALETTE = "palette"

export const WHATS_NEW = "whats-new"

export const WHATS_NEW_TITLE = "What's new"

export const CLOSES_ON_ESCAPE: ReadonlySet<string> = new Set([WHATS_NEW])

export const WELCOME = "welcome"

export const WELCOME_TITLE = "Welcome"

const OWN_TITLES = new Map([
  [WHATS_NEW, WHATS_NEW_TITLE],
  [WELCOME, WELCOME_TITLE],
])

export const ownAppTitle = (app: string) => OWN_TITLES.get(app) ?? null

export type Labelled = { readonly title: string; readonly badge?: number; readonly status?: Item }

export const railLabel = ({ title, badge, status }: Labelled) =>
  status?.detail ?? (badge ? `${title}, ${badge}` : title)

const RETIRED = new Set(["claude", "ask", "question", "updates", FINISHED_WHILE_AWAY])

const MERGED = new Map([
  ["scratch", PALETTE],
  ["scratches", PALETTE],
  ["workspaces", WORKSPACES],
])

export const currentApp = (app: string) => MERGED.get(app) ?? app

export const storedApps = (stored: readonly string[] | null | undefined): readonly string[] => [
  ...new Set((stored ?? [WORKSPACES]).filter((app) => !RETIRED.has(app)).map(currentApp)),
]

export const openedApp = (apps: readonly string[], app: string) => (apps.includes(app) ? apps : [...apps, app])

export const closedApp = (apps: readonly string[], app: string) => apps.filter((each) => each !== app)

export const SIDES = ["left", "top", "right"] as const

export type Side = (typeof SIDES)[number]

export type Rails = { readonly [side in Side]: readonly string[] }

export const HOMES: ReadonlyMap<string, Side> = new Map([
  [WORKSPACES, "left"],
  [PALETTE, "top"],
])

const sideMap = (pick: (side: Side) => readonly string[]) =>
  Object.fromEntries(SIDES.map((side) => [side, pick(side)])) as Rails

export const railsOf = (apps: readonly string[], placed: Rails, homes: ReadonlyMap<string, Side> = HOMES): Rails => {
  const taken = new Set<string>()
  const kept = sideMap((side) => {
    const here = [...new Set(placed[side])].filter((app) => apps.includes(app) && !taken.has(app))
    for (const app of here) taken.add(app)
    return here
  })
  return sideMap((side) => [
    ...kept[side],
    ...apps.filter((app) => !taken.has(app) && (homes.get(app) ?? "right") === side),
  ])
}

export const sideOf = (rails: Rails, app: string): Side => SIDES.find((side) => rails[side].includes(app)) ?? "right"

export const awayFrom = (apps: readonly string[], placed: Rails): Rails =>
  sideMap((side) => placed[side].filter((app) => !apps.includes(app)))

const keeping = (apps: readonly string[], placed: Rails, rails: Rails): Rails => {
  const away = awayFrom(apps, placed)
  return sideMap((side) => [...rails[side], ...away[side]])
}

export const droppedApp = (
  apps: readonly string[],
  placed: Rails,
  app: string,
  side: Side,
  before: string | null,
  homes: ReadonlyMap<string, Side> = HOMES,
): Rails => {
  const rails = railsOf(apps, placed, homes)
  const without = sideMap((each) => rails[each].filter((other) => other !== app))
  return keeping([...apps, app], placed, { ...without, [side]: placedBefore(without[side], app, before) })
}

const withoutKeys = (placed: Rails, stale: (app: string) => boolean): Rails => {
  const kept = sideMap((side) => placed[side].filter((app) => !stale(app)))
  return SIDES.every((side) => kept[side].length === placed[side].length) ? placed : kept
}

export const withoutDock = (placed: Rails, panel: string): Rails => withoutKeys(placed, (app) => app === dockKey(panel))

export const withoutStaleDocks = (placed: Rails, docked: readonly string[]): Rails =>
  withoutKeys(placed, (app) => {
    const panel = panelOfDock(app)
    return panel !== undefined && !docked.includes(panel)
  })

export const movedApp = (
  apps: readonly string[],
  placed: Rails,
  hidden: readonly string[],
  app: string,
  by: 1 | -1,
  homes: ReadonlyMap<string, Side> = HOMES,
): Rails => {
  const rails = railsOf(apps, placed, homes)
  const side = sideOf(rails, app)
  const shown = rails[side].filter((each) => !hidden.includes(each))
  const neighbor = shown[shown.indexOf(app) + by]
  if (neighbor === undefined) return placed
  const moved = rails[side].map((each) => (each === app ? neighbor : each === neighbor ? app : each))
  return keeping(apps, placed, { ...rails, [side]: moved })
}

export const hiddenApp = (hidden: readonly string[], app: string, hide: boolean) =>
  hide ? (hidden.includes(app) ? hidden : [...hidden, app]) : hidden.filter((each) => each !== app)

export const OPENINGS = ["sidebar", "dialog", "panel", "popover"] as const

export type Opens = (typeof OPENINGS)[number]

export type Openings = { readonly [where in Opens]: readonly string[] }

export const openingOf = (app: string, standard: Opens, chosen: Openings): Opens =>
  OPENINGS.find((where) => chosen[where].includes(app)) ?? standard

export const chosenOpening = (chosen: Openings, app: string, where: Opens): Openings => {
  const listed = (each: Opens) => [...chosen[each].filter((other) => other !== app), ...(each === where ? [app] : [])]
  return { sidebar: listed("sidebar"), dialog: listed("dialog"), panel: listed("panel"), popover: listed("popover") }
}

export const appKey = ({ pkg, section }: { readonly pkg: string; readonly section: string }) => `${pkg}/${section}`

const DOCK = "dock:"

export const DOCKING_SIDES = ["left", "right"] as const

export type DockingSide = (typeof DOCKING_SIDES)[number]

export const dockingSide = (zone: string): DockingSide | undefined => DOCKING_SIDES.find((side) => side === zone)

export const dockHoverOf = (zone: string | null): DockingSide | null =>
  (zone === null ? undefined : dockingSide(zone)) ?? null

export type Release = { readonly docks: { readonly side: DockingSide; readonly before: string | null } | undefined }

export const releasedOver = (over: { readonly zone: string; readonly before: string | null } | null): Release => {
  const side = over ? dockingSide(over.zone) : undefined
  return { docks: over && side ? { side, before: over.before } : undefined }
}

export const WORKSPACE_ZONE = "workspace"

export const dockKey = (panel: string) => `${DOCK}${panel}`

export const panelOfDock = (key: string) => (key.startsWith(DOCK) ? key.slice(DOCK.length) : undefined)

const APP_PANEL = "app:"

export const appPanel = (app: string) => `${APP_PANEL}${app}`

export const appOfPanel = (panel: string) => (panel.startsWith(APP_PANEL) ? panel.slice(APP_PANEL.length) : undefined)

export type Dockable = { readonly kind: string; readonly dock: DockingSide | null }

export const dueToDock = <A extends Dockable>(
  kinds: readonly A[],
  docked: readonly { readonly kind: string }[],
  done: readonly string[],
): readonly A[] =>
  kinds.filter(({ kind, dock }) => dock !== null && !done.includes(kind) && !docked.some((each) => each.kind === kind))

export const takenOver = (
  apps: readonly string[],
  placed: Rails,
  old: string | null,
  key: string,
  side: Side,
  homes: ReadonlyMap<string, Side> = HOMES,
): Rails => {
  const held = old === null ? undefined : SIDES.find((each) => placed[each].includes(old))
  if (held === undefined) return droppedApp(apps, placed, key, side, null, homes)
  return sideMap((each) => (each === held ? placed[each].map((app) => (app === old ? key : app)) : placed[each]))
}

type Held = { readonly panel: string }

export const dockedStillOnCanvases = <W extends { readonly panels: readonly Held[] }>(
  docked: readonly Held[],
  workspaces: readonly W[],
) =>
  workspaces.flatMap((workspace) =>
    workspace.panels
      .filter(({ panel }) => docked.some((each) => each.panel === panel))
      .map(({ panel }) => ({ workspace, panel })),
  )

export const leftTheDock = <D extends Held>(
  before: readonly D[],
  now: readonly Held[],
  workspaces: readonly { readonly panels: readonly Held[] }[],
  putBack: ReadonlySet<string>,
) =>
  before.filter(
    ({ panel }) =>
      !putBack.has(panel) &&
      !now.some((each) => each.panel === panel) &&
      !workspaces.some((workspace) => workspace.panels.some((each) => each.panel === panel)),
  )
