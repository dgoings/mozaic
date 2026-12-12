import { useAtomValue } from "@effect/atom-react"
import { toJson } from "@mozaic/wit-json"
import { Option, Schema } from "effect"
import { useMemo } from "react"
import {
  type Arrangement,
  Camera,
  type DockedPanel,
  type Layout,
  type LayoutView,
  type Panel,
  Placed,
  TabSplit,
  Tabs,
} from "../generated/mozaic_ui.ts"
import type { PanelWanted } from "../generated/mozaic_window.ts"
import {
  AddFolder,
  AddPanel,
  ColorGroup,
  CreateWorkspace,
  DismissSuggestion,
  JoinGroup,
  LeaveGroup,
  type Link,
  LinkPanel,
  MakeGroup,
  OpenWorkspace,
  RemoveFolder,
  RemovePanel,
  RenameGroup,
  RenamePanel,
  type TemplateAsked,
  UnlinkGroup,
  type Workspace,
} from "../generated/mozaic_workspace.ts"
import { confirmed } from "./alerts.ts"
import { appPanel } from "./apps.ts"
import { layoutProviderAtom, type OfferedLayout, type OfferedPanel, POOL } from "./atoms.ts"
import {
  arranged,
  besideOf,
  freshSpread,
  nextPlace,
  ownerOf,
  type PanelSize,
  type Rect,
  type Spread,
  type Stored,
  sameRect,
  spreadSpot,
  whole,
} from "./canvas.ts"
import type { Connection } from "./connection.ts"
import {
  ADD_FOLDER,
  ADD_PANEL,
  CLOSE_WORKSPACE,
  COLOR_GROUP,
  CREATE_WORKSPACE,
  DISMISS_SUGGESTION,
  JOIN_GROUP,
  LEAVE_GROUP,
  LINK_PANEL,
  MAKE_GROUP,
  NOTE_OPENED,
  OPEN_WORKSPACE,
  REMOVE_FOLDER,
  REMOVE_PANEL,
  RENAME_GROUP,
  RENAME_PANEL,
  UNLINK_GROUP,
} from "./hosts.ts"
import { APP, SKETCH, TERMINAL } from "./kinds.ts"
import { ownPanels } from "./pool.ts"
import { answered } from "./requests.ts"
import { members, opened, preferred, type TabState } from "./tabs.ts"

const pool = (connection: Connection) => ({ connection, stream: POOL })

const NO_LAYOUT = "No installed extension lays out workspaces"
const NO_DOCKING = "The installed layout can't dock panels in sidebars"
const NO_SPLIT = "The installed layout can't split tabs"
const encodePlaced = Schema.encodeSync(Placed)

export type Laying = { readonly connection: Connection; readonly layout: OfferedLayout | null }

export const useLaying = (connection: Connection): Laying => {
  const layout = useAtomValue(layoutProviderAtom)
  return useMemo(() => ({ connection, layout }), [connection, layout])
}

const laid = (
  { connection, layout }: Laying,
  stream: string,
  request: keyof Layout,
  payload: string,
  missing = NO_DOCKING,
) => {
  const named = layout?.value[request] ?? null
  if (layout === null) return Promise.reject(new Error(NO_LAYOUT))
  if (named === null) return Promise.reject(new Error(missing))
  return answered({ connection, stream }, `${layout.pkg}/${named}`, payload)
}

export const place = (laying: Laying, workspace: string, panel: string, rect: Rect) =>
  laid(laying, workspace, "place", toJson(encodePlaced({ panel, ...whole(rect) })))

export const placeAll = (laying: Laying, workspace: string, rects: ReadonlyMap<string, Rect>) =>
  laid(
    laying,
    workspace,
    "placeAll",
    toJson({ panels: [...rects].map(([panel, rect]) => encodePlaced({ panel, ...whole(rect) })) }),
  )

export const showAs = (laying: Laying, workspace: string, view: LayoutView) =>
  laid(laying, workspace, "view", toJson({ view }))

export const collapseGroup = (laying: Laying, workspace: string, group: string, collapsed: boolean) =>
  laid(laying, workspace, "collapseGroup", toJson({ group, collapsed }))

export const collapsePanel = (laying: Laying, workspace: string, panel: string, collapsed: boolean) =>
  laid(laying, workspace, "collapsePanel", toJson({ panel, collapsed }))

export const arrangeSections = (laying: Laying, stream: string, sections: readonly string[] | null) =>
  laid(laying, stream, "sections", toJson({ sections }))

export const dockPanels = (laying: Laying, panels: readonly DockedPanel[]) =>
  laid(laying, POOL, "dock", toJson({ panels }))

export const moveCamera = (laying: Laying, workspace: string, camera: Stored) =>
  laid(laying, workspace, "camera", toJson(Schema.encodeSync(Camera)(camera)))

export const setTabs = (laying: Laying, workspace: string, tabs: Tabs) =>
  laid(laying, workspace, "tabs", toJson(Schema.encodeSync(Tabs)(tabs)))

export const canSplit = ({ layout }: Laying) => (layout?.value.split ?? null) !== null

export const setSplit = (laying: Laying, workspace: string, split: TabSplit) =>
  laid(laying, workspace, "split", toJson({ split: Schema.encodeSync(TabSplit)(split) }), NO_SPLIT)

export const include = (connection: Connection, workspace: string, panel: string, kind: string) =>
  answered(pool(connection), ADD_PANEL, toJson(Schema.encodeSync(AddPanel)({ workspace, panel, kind })))

export const includeAt = async (laying: Laying, workspace: string, panel: string, kind: string, rect: Rect) => {
  await place(laying, workspace, panel, rect)
  await include(laying.connection, workspace, panel, kind)
}

export const addFolder = (connection: Connection, workspace: string, folder: string) =>
  answered(pool(connection), ADD_FOLDER, toJson(Schema.encodeSync(AddFolder)({ workspace, folder })))

export const removeFolder = (connection: Connection, workspace: string, folder: string) =>
  answered(pool(connection), REMOVE_FOLDER, toJson(Schema.encodeSync(RemoveFolder)({ workspace, folder })))

export const closePanel = async (
  connection: Connection,
  workspace: string,
  panel: string,
  end: (() => void) | undefined,
) => {
  await answered(pool(connection), REMOVE_PANEL, toJson(Schema.encodeSync(RemovePanel)({ workspace, panel })))
  end?.()
}

export const closeWorkspace = async (
  connection: Connection,
  workspace: Workspace,
  workspaces: readonly Workspace[],
  end: (panel: string, kind: string) => void,
) => {
  const own = ownPanels(workspaces, workspace.workspace)
  const closing =
    own.length === 1
      ? "Its one panel closes too, and anything running in it stops."
      : `Its ${own.length} panels close too, and anything running in them stops.`
  if (own.length > 0 && !(await confirmed(`Close ${workspace.name}?`, closing, "Close"))) return
  await answered(pool(connection), CLOSE_WORKSPACE, toJson({ workspace: workspace.workspace }))
  for (const { panel, kind } of own) end(panel, kind)
}

export const makeGroup = async (connection: Connection, workspace: string, panels: readonly string[]) =>
  String(
    await answered(
      pool(connection),
      MAKE_GROUP,
      toJson(Schema.encodeSync(MakeGroup)({ workspace, panels, name: null })),
    ),
  )

export const joinGroup = (connection: Connection, workspace: string, group: string, panels: readonly string[]) =>
  answered(pool(connection), JOIN_GROUP, toJson(Schema.encodeSync(JoinGroup)({ workspace, group, panels })))

export const leaveGroup = (connection: Connection, workspace: string, panel: string) =>
  answered(pool(connection), LEAVE_GROUP, toJson(Schema.encodeSync(LeaveGroup)({ workspace, panel })))

export const renameGroup = (connection: Connection, workspace: string, group: string, name: string) =>
  answered(pool(connection), RENAME_GROUP, toJson(Schema.encodeSync(RenameGroup)({ workspace, group, name })))

export const renamePanel = (connection: Connection, panel: string, name: string | null) =>
  answered(pool(connection), RENAME_PANEL, toJson(Schema.encodeSync(RenamePanel)({ panel, name })))

export const colorGroup = (connection: Connection, workspace: string, group: string, color: string) =>
  answered(pool(connection), COLOR_GROUP, toJson(Schema.encodeSync(ColorGroup)({ workspace, group, color })))

export const linkPanel = (connection: Connection, panel: string, terminal: string) =>
  answered(pool(connection), LINK_PANEL, toJson(Schema.encodeSync(LinkPanel)({ panel, terminal })))

export const standAlone = (connection: Connection, workspace: string, panel: string) =>
  answered(
    pool(connection),
    DISMISS_SUGGESTION,
    toJson(Schema.encodeSync(DismissSuggestion)({ workspace, key: panel })),
  )

export const unlinkGroup = (connection: Connection, workspace: string, group: string) =>
  answered(pool(connection), UNLINK_GROUP, toJson(Schema.encodeSync(UnlinkGroup)({ workspace, group })))

export const openWorkspace = (connection: Connection, workspace: string) =>
  answered(pool(connection), OPEN_WORKSPACE, toJson(Schema.encodeSync(OpenWorkspace)({ workspace })))

type Look = { readonly glyph: string | null; readonly color: string | null }

export const createWorkspace = async (
  connection: Connection,
  name: string,
  look: Look = { glyph: null, color: null },
) => {
  const workspace = String(
    await answered(pool(connection), CREATE_WORKSPACE, toJson(Schema.encodeSync(CreateWorkspace)({ name, ...look }))),
  )
  await openWorkspace(connection, workspace)
  return workspace
}

export const skippedProblem = (skipped: readonly string[]) =>
  skipped.length === 0 ? undefined : `Opened, but skipped ${skipped.join(", ")}: no installed extension opens that type`

export const openTemplate = async (
  laying: Laying,
  { template, folders }: TemplateAsked,
  offered: ReadonlyMap<string, OfferedPanel>,
) => {
  const { connection } = laying
  const workspace = await createWorkspace(connection, template.name, { glyph: template.glyph, color: template.color })
  for (const folder of folders) await addFolder(connection, workspace, folder)
  const places = new Map(template.places.map(({ panel, x, y, w, h }) => [panel, { x, y, w, h }]))
  const opened = new Map<string, string>()
  const skipped: string[] = []
  for (const panel of template.panels) {
    const kept = offered.get(panel.kind)
    const rect = places.get(panel.id) ?? nextPlace([...places.values()])
    places.set(panel.id, rect)
    if (panel.kind === APP && panel.path) {
      const shown = appPanel(panel.path)
      await includeAt(laying, workspace, shown, APP, rect)
      opened.set(panel.id, shown)
    } else if (kept && (kept.panel.ask === null || panel.path)) {
      const given = Object.entries({ view: panel.view, cwd: panel.cwd, run: panel.run }).filter(([, value]) => value)
      const payload = openPayload(kept, panel.path, Object.fromEntries(given))
      opened.set(panel.id, await newOfferedPanel(laying, workspace, kept, payload, rect))
    } else {
      skipped.push(panel.id)
    }
  }
  const members = (ids: readonly string[]) => ids.flatMap((id) => opened.get(id) ?? [])
  for (const group of template.groups) {
    const panels = members(group.panels)
    if (panels.length === 0) continue
    const made = await makeGroup(connection, workspace, panels)
    await renameGroup(connection, workspace, made, group.name)
    if (group.color) await colorGroup(connection, workspace, made, group.color)
    if (template.collapsedGroups.includes(group.name)) await collapseGroup(laying, workspace, made, true)
  }
  for (const panel of members(template.collapsed)) await collapsePanel(laying, workspace, panel, true)
  if (template.view === "list") await showAs(laying, workspace, "lst")
  return { workspace, skipped }
}

export const newPanelLabel = ({ title, label, ask }: Panel) => label ?? `New ${title}${ask === null ? "" : "…"}`

export const hereFor = ({ panel }: OfferedPanel, args: string): Readonly<Record<string, unknown>> =>
  panel.here === true ? JSON.parse(args) : {}

export const openPayload = (
  { panel }: OfferedPanel,
  answer: string | null,
  more: Readonly<Record<string, unknown>> = {},
) => JSON.stringify({ ...(panel.ask === null || answer === null ? {} : { [panel.ask.field]: answer }), ...more })

export const startedPanel = async (connection: Connection, { pkg, panel: offered }: OfferedPanel, payload: string) => {
  const panel = `panel:${crypto.randomUUID()}`
  if (offered.open !== null) await answered({ connection, stream: panel }, `${pkg}/${offered.open}`, payload)
  return panel
}

export const newOfferedPanel = async (
  laying: Laying,
  workspace: string,
  offered: OfferedPanel,
  payload: string,
  rect?: Rect,
) => {
  const { connection } = laying
  const panel = await startedPanel(connection, offered, payload)
  if (rect) await includeAt(laying, workspace, panel, offered.kind, rect)
  else await include(connection, workspace, panel, offered.kind)
  return panel
}

export type WantedPanel = PanelWanted & { readonly second: boolean; readonly claude: boolean }

export type Batch = Spread & { readonly group: Promise<string | undefined>; readonly preview?: boolean }

export type Spreads = Map<string, Batch>

export type Placing = {
  readonly laying: Laying
  readonly offered: ReadonlyMap<string, OfferedPanel>
  readonly keys: ReadonlyMap<string, string>
  readonly links: readonly Link[]
  readonly size: PanelSize
  readonly spreads: Spreads
  readonly now: () => number
  readonly titleOf: (panel: string) => string
  readonly previewing: ReadonlySet<string>
}

export type Into = { readonly workspace: Workspace; readonly placed: readonly Placed[]; readonly tabs: TabState }

const decodePreview = Schema.decodeUnknownOption(
  Schema.fromJsonString(Schema.Struct({ preview: Schema.Literal(true) })),
)

const asksPreview = (args: string) => Option.isSome(decodePreview(args))

const previewable = ({ panel }: OfferedPanel) => panel.preview !== null && panel.open !== null

const keptArgs = (args: string) => (asksPreview(args) ? JSON.stringify({ ...JSON.parse(args), preview: false }) : args)

const continued = (batch: Batch | undefined, present: readonly Rect[], now: number) => {
  if (batch === undefined || freshSpread(batch, now)) return batch
  const rects = batch.rects.filter((rect) => present.some((each) => sameRect(each, rect)))
  return rects.length === 0 ? undefined : { ...batch, rects }
}

export const keepPreview = (connection: Connection, { pkg, panel }: OfferedPanel, preview: string) =>
  panel.keep === null ? Promise.resolve() : answered({ connection, stream: preview }, `${pkg}/${panel.keep}`, "{}")

const reopenPreview = (connection: Connection, { pkg, panel }: OfferedPanel, preview: string, args: string) =>
  answered({ connection, stream: preview }, `${pkg}/${panel.open}`, args)

const noteOpened = (connection: Connection, terminal: string, panel: string) =>
  answered({ connection, stream: terminal }, NOTE_OPENED, JSON.stringify({ panel })).catch(() => undefined)

type Joining = {
  readonly ready: Promise<string | undefined>
  readonly settle: (group: string | undefined) => void
  readonly fresh: boolean
}

const joining = (batch: Batch | undefined, group: string | undefined): Joining => {
  let settle: (group: string | undefined) => void = () => undefined
  const ready =
    batch?.group ??
    (group === undefined
      ? new Promise<string | undefined>((resolve) => {
          settle = resolve
        })
      : Promise.resolve(group))
  return { ready, settle, fresh: batch === undefined && group === undefined }
}

const groupFor = async (
  { laying, titleOf }: Placing,
  workspace: string,
  owner: string,
  panel: string,
  { ready, settle, fresh }: Joining,
) => {
  const { connection } = laying
  if (!fresh) {
    const found = await ready
    return found === undefined ? undefined : joinGroup(connection, workspace, found, [panel])
  }
  try {
    const made = await makeGroup(connection, workspace, [owner, panel])
    settle(made)
    await renameGroup(connection, workspace, made, titleOf(owner))
  } finally {
    settle(undefined)
  }
}

export const placeWanted = async (
  placing: Placing,
  { workspace, placed, tabs }: Into,
  kept: OfferedPanel,
  wanted: WantedPanel,
) => {
  const { key, beside, second, claude } = wanted
  const { laying, keys, links, size, spreads, now, previewing } = placing
  const showing = workspace.panels.filter(
    (panel) => panel.kind === kept.kind && key !== null && keys.get(panel.panel) === key,
  )
  const kinds = new Map(workspace.panels.map(({ panel, kind }) => [panel, kind]))
  const owns = (panel: string) => kinds.get(panel) === TERMINAL
  const terminal = ownerOf(beside, owns, links)
  const sketch = beside !== null && kinds.get(beside) === SKETCH ? beside : undefined
  const owner = sketch ?? (claude ? terminal : undefined)
  const args = sketch === undefined ? wanted.args : keptArgs(wanted.args)
  const sharing = previewable(kept)
  const wantsPreview = sharing && asksPreview(args)
  const continuing =
    wantsPreview && claude && terminal !== undefined && freshSpread(spreads.get(terminal), now())?.preview === true
  const existing = second || continuing ? undefined : preferred(tabs, showing)
  if (existing) {
    if (sharing && !wantsPreview && previewing.has(existing.panel))
      await keepPreview(laying.connection, kept, existing.panel)
    if (claude && terminal && sketch === undefined) await noteOpened(laying.connection, terminal, existing.panel)
    return existing.panel
  }
  const rects = arranged([...kinds.keys()], placed)
  const [replaced, ...extras] =
    wantsPreview && !continuing
      ? workspace.panels.filter(({ panel, kind }) => kind === kept.kind && previewing.has(panel))
      : []
  if (replaced) {
    await reopenPreview(laying.connection, kept, replaced.panel, args)
    for (const extra of extras) await closePanel(laying.connection, workspace.workspace, extra.panel, undefined)
    const rect = rects.get(replaced.panel)
    if (claude && terminal) {
      if (rect)
        spreads.set(terminal, {
          origin: rect,
          rects: [rect],
          at: now(),
          group: Promise.resolve(workspace.groups.find((each) => each.panels.includes(replaced.panel))?.group),
          preview: true,
        })
      await noteOpened(laying.connection, terminal, replaced.panel)
    }
    return replaced.panel
  }
  const near = beside === null ? undefined : rects.get(beside)
  if (owner === undefined) {
    const place = besideOf(near, [...rects.values()], size)
    const panel = await newOfferedPanel(laying, workspace.workspace, kept, args, place)
    if (terminal) await linkPanel(laying.connection, panel, terminal)
    return panel
  }
  const ownerRect = rects.get(owner)
  const group = workspace.groups.find((each) => each.panels.includes(owner))
  const joined = new Set(group?.panels ?? [owner])
  const earlier = spreads.get(owner)
  const batch = sketch === undefined ? freshSpread(earlier, now()) : continued(earlier, [...rects.values()], now())
  const reserved = batch?.rects ?? []
  const members = [...[...joined].flatMap((panel) => rects.get(panel) ?? []), ...reserved]
  const others = [...rects]
    .filter(([panel, rect]) => !joined.has(panel) && !reserved.some((each) => sameRect(each, rect)))
    .map(([, rect]) => rect)
  const place = ownerRect
    ? spreadSpot(ownerRect, size, members, others, batch)
    : besideOf(near, [...rects.values()], size)
  const joins = joining(freshSpread(batch, now()), group?.group)
  spreads.set(owner, {
    origin: batch?.origin ?? place,
    rects: [...reserved, place],
    at: now(),
    group: joins.ready,
    preview: wantsPreview,
  })
  const panel = await newOfferedPanel(laying, workspace.workspace, kept, args, place)
  if (terminal) await linkPanel(laying.connection, panel, terminal)
  await groupFor(placing, workspace.workspace, owner, panel, joins)
  if (sketch === undefined) await noteOpened(laying.connection, owner, panel)
  return panel
}

export const placeBehind = async (
  placing: Placing,
  workspace: Workspace,
  laid: Arrangement,
  kept: OfferedPanel,
  wanted: WantedPanel,
) => {
  const held = workspace.panels.map(({ panel }) => panel)
  const tabs = members(laid.tabs, held)
  const panel = await placeWanted(placing, { workspace, placed: laid.panels, tabs }, kept, wanted)
  if (tabs.active !== null && !wanted.claude) await setTabs(placing.laying, workspace.workspace, opened(tabs, panel))
  return panel
}
