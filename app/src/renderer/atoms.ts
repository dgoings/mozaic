import { fieldKey, toJson, U32 } from "@mozaic/wit-json"
import { Effect, Option, Schema, Stream } from "effect"
import { AsyncResult, Atom, AtomRegistry } from "effect/reactivity"
import { Settings as CanvasSettings, type FilterStyle } from "../generated/mozaic_canvas.ts"
import { Repo } from "../generated/mozaic_git.ts"
import type { Density, OutputLine } from "../generated/mozaic_terminal.ts"
import { Thread } from "../generated/mozaic_threads.ts"
import {
  Arrangement,
  BarItem,
  Content,
  Docked,
  type DockedPanel,
  type Entry,
  FieldAttachment,
  InputMode,
  Item,
  Layout,
  type LayoutView,
  Mark,
  Marker,
  NewPanel,
  Panel,
  PanelState,
  Progress,
  RailAction,
  ScratchKind,
  SelectionAction,
  type Sheet,
  Step,
  StreamItem,
  StreamMenu,
  StreamSource,
  type TextView,
  type Theme,
  Viewer,
  WindowHook,
} from "../generated/mozaic_ui.ts"
import type { OfferedContribution, OfferedSection } from "../generated/mozaic_window.ts"
import {
  Links,
  LinksReply,
  Opened,
  OpenedReply,
  PanelNames,
  PanelNamesReply,
  Settings as WorkspaceSettings,
  Workspaces,
  WorkspacesReply,
} from "../generated/mozaic_workspace.ts"
import { appKey, appOfPanel, currentApp, type DockingSide, ownAppTitle } from "./apps.ts"
import { PANEL_SIZE, snapDefaulted } from "./canvas.ts"
import { Connection, type Watched } from "./connection.ts"
import { decodedTables } from "./contributions.ts"
import { FEATURES, type Feature, offeredFeatures } from "./features.ts"
import { fileType } from "./files.ts"
import { type Folding, NOTHING_FOLDED } from "./fileTree.ts"
import type { Anchor } from "./fitted.ts"
import { nameOf } from "./home.ts"
import { FILES_PANEL, GIT_CURRENT_REPO, LINKS, OPENED, PANEL_NAMES, THREADS, WORKSPACES_QUERY } from "./hosts.ts"
import { type Kept, keptOf, withKept } from "./kept.ts"
import { numbered } from "./naming.ts"
import { readPage } from "./output.ts"
import { fallbackPalette } from "./palette.ts"
import type { Opening } from "./panel.ts"
import type { Placed } from "./places.ts"
import type { About } from "./pool.ts"
import { offeredPresets } from "./presets.ts"
import { worstOf } from "./progress.ts"
import { answered, entriesAnswered } from "./requests.ts"
import { heldWithSheet } from "./scratch.ts"
import { type ActionRan, type AskBox, type Copied, type PanelNote, type Picked, shownActions } from "./selections.ts"
import { at, decodeValues } from "./settingRows.ts"
import { DEFAULT_LAYOUT, FRESH_STATE, type SidebarLayout, type SidebarState } from "./sidebarLayout.ts"
import type { SidebarWidths } from "./sidebarWidth.ts"
import { assigned, SWATCHES } from "./swatches.ts"
import { inFront, NO_TABS } from "./tabs.ts"
import type { MenuChoice, TextMenu } from "./textMenu.ts"
import type { ThemeChoice } from "./themes.ts"
import { panelSubject, subjectStream } from "./threads.ts"

const STREAM_KEY = "mozaic-stream"
const SEEN_FEATURES_KEY = "mozaic-seen-features"
const NOTICED_FEATURES_KEY = "mozaic-noticed-features"
const HIDDEN_FEATURES_KEY = "mozaic-hidden-features"
const RECENT_PANEL_KINDS_KEY = "mozaic-recent-panel-kinds"
const SIDEBAR_WIDTHS_KEY = "mozaic-sidebar-widths"
const SIDEBAR_STATE_KEY = "mozaic-sidebar-state"
const SETTINGS_FOLDS_KEY = "mozaic-settings-folds"

const FEATURES_SINCE_KEY = "mozaic-features-since"
const WELCOMED_KEY = "mozaic-welcomed"
const UNSENT_KEY = "mozaic-unsent"
const DRAFTS_KEY = "mozaic-drafts"
const NOTE_DRAFT_KEY = "mozaic-note-draft"
const NOTE_OPEN_KEY = "mozaic-note-open"
const COMPOSERS_KEY = "mozaic-composers"
const FOLDING_KEY = "mozaic-folding"
const DOCKED_KINDS_KEY = "mozaic-docked-kinds"
export const PAGE_OF_ENTRIES = 100

export type Answered<A> = { readonly value: A } | { readonly unanswered: string }

export const listed = <A>(answered: Answered<readonly A[]> | undefined): readonly A[] =>
  answered && "value" in answered ? answered.value : []

const port = new Promise<MessagePort>((resolve) => {
  addEventListener("message", (event) => {
    const [received] = event.ports
    if (event.data === "daemon" && received) resolve(received)
  })
})

export const rememberedStream = () => {
  try {
    return localStorage.getItem(STREAM_KEY)
  } catch {
    return null
  }
}

export type Size = { columns: number; rows: number }

export type Losing = false | "restarting" | "stopped"

export const lostAtom = Atom.make<Losing>((get) => {
  const lost = (event: MessageEvent) => {
    if (event.data === "daemon-restarting") get.setSelf("restarting")
    if (event.data === "daemon-lost") get.setSelf("stopped")
  }
  addEventListener("message", lost)
  get.addFinalizer(() => removeEventListener("message", lost))
  return false
}).pipe(Atom.keepAlive)

export const sizeAtom = Atom.family((_stream: string) => Atom.make(Option.none<Size>()))

export const connectionAtom = Atom.make(
  Effect.promise(() => port).pipe(Effect.map((open) => new Connection(open))),
).pipe(Atom.keepAlive)

const watchingAny = <A>(decode: (answer: string) => A) => {
  const answered = (watched: Watched): Answered<A> =>
    watched._tag === "answer" ? { value: decode(watched.answer) } : { unanswered: watched.reason }
  const family = Atom.family((key: string) => {
    const [query = "", stream = "", args = ""] = key.split("\n")
    return Atom.make((get) =>
      Stream.unwrap(
        get
          .result(connectionAtom)
          .pipe(Effect.map((connection) => connection.watch(stream, query, args).pipe(Stream.map(answered)))),
      ),
    )
  })
  return (query: string, stream: string, args: string) => family(`${query}\n${stream}\n${args}`)
}

const watching = <A>(query: string, decode: (answer: string) => A) => {
  const any = watchingAny(decode)
  return (stream: string, args: string) => any(query, stream, args)
}

export const itemAtom = watchingAny(
  Schema.decodeUnknownSync(Schema.fromJsonString(Schema.Union([Schema.NullOr(Item), Schema.Array(Item)]))),
)

const panelNameAtom = watchingAny(Schema.decodeUnknownSync(Schema.fromJsonString(Schema.String)))

const panelKeyAtom = watchingAny(Schema.decodeUnknownSync(Schema.fromJsonString(Schema.NullOr(Schema.String))))

const panelBusy = watchingAny(Schema.decodeUnknownSync(Schema.fromJsonString(Schema.Boolean)))

const panelProgress = watchingAny(Schema.decodeUnknownSync(Schema.fromJsonString(Schema.NullOr(Progress))))

export type Standing = { readonly pkg: string; readonly progress: Progress }

const panelStanding = Atom.family((key: string) => {
  const [kind = "", panel = ""] = key.split("\n")
  return Atom.make((get): Standing | null => {
    const standings = get(panelStatesAtom)
      .filter(({ value }) => value.kinds.includes(kind))
      .flatMap(({ pkg, value }) => {
        const progress = answer(get(panelProgress(`${pkg}/${value.query}`, panel, "{}")))
        return progress ? [{ pkg, progress }] : []
      })
    return worstOf(standings)
  })
})

export const panelStandingAtom = (kind: string, panel: string) => panelStanding(`${kind}\n${panel}`)

export const panelTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const inputModeTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const markerTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const viewerTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const streamSourceTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const streamMenuTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

const decodeStreamSource = Schema.decodeUnknownSync(StreamSource)

const decodeStreamMenu = Schema.decodeUnknownSync(StreamMenu)

export const streamSourcesAtom = Atom.make((get) => decodedTables(get(streamSourceTablesAtom), decodeStreamSource))

export const panelStateTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

const decodePanelState = Schema.decodeUnknownSync(PanelState)

export const panelStatesAtom = Atom.make((get) => decodedTables(get(panelStateTablesAtom), decodePanelState))

export const streamMenusAtom = Atom.make((get) => decodedTables(get(streamMenuTablesAtom), decodeStreamMenu))

export const scratchTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const noteKindsAtom = Atom.make((get) =>
  decodedTables(get(scratchTablesAtom), Schema.decodeUnknownSync(ScratchKind)).filter(
    ({ value }) => value.mode === "note" && value.save !== null,
  ),
)

export const windowHookTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const windowHooksAtom = Atom.make((get) =>
  decodedTables(get(windowHookTablesAtom), Schema.decodeUnknownSync(WindowHook)),
)

export type PathWanted = { readonly path: string; readonly beside?: string | null; readonly opening?: Opening }

export const pathWantedAtom = Atom.make<PathWanted | null>(null).pipe(Atom.keepAlive)

export const streamItemsAtom = watchingAny(Schema.decodeUnknownSync(Schema.fromJsonString(Schema.Array(StreamItem))))

export const barItemsAtom = watchingAny(Schema.decodeUnknownSync(Schema.fromJsonString(Schema.Array(BarItem))))

export const runStepsAtom = watchingAny(Schema.decodeUnknownSync(Schema.fromJsonString(Schema.Array(Step))))

export const searchHitsAtom = Atom.family((_stream: string) => Atom.make({ found: 0, of: 0 }).pipe(Atom.keepAlive))

export const formDraftAtom = Atom.family((_form: string) =>
  Atom.make<Readonly<Record<string, string>> | null>(null).pipe(Atom.keepAlive),
)

const decodeViewer = Schema.decodeUnknownSync(Viewer)

export type OfferedViewer = { readonly pkg: string; readonly viewer: Viewer }

export const viewerAtom = Atom.family((path: string) =>
  Atom.make((get): OfferedViewer | null => {
    const type = fileType(path)
    const found = decodedTables(get(viewerTablesAtom), decodeViewer).find(({ value }) => value.types.includes(type))
    return found ? { pkg: found.pkg, viewer: found.value } : null
  }),
)

const decodeMarker = Schema.decodeUnknownSync(Marker)

export const markerChipsAtom = Atom.make((get): readonly Placed[] =>
  decodedTables(get(markerTablesAtom), decodeMarker).flatMap(({ pkg, value }) =>
    value.chip === null ? [] : [{ pkg, query: value.chip, order: 0, stream: pkg, shownWhile: null }],
  ),
)

const marksOfAtom = watchingAny(Schema.decodeUnknownSync(Schema.fromJsonString(Schema.Array(Mark))))

export const marksAtom = Atom.family((path: string) =>
  Atom.make((get): readonly Mark[] =>
    decodedTables(get(markerTablesAtom), decodeMarker).flatMap(
      ({ pkg, value }) => answer(get(marksOfAtom(`${pkg}/${value.query}`, pkg, toJson({ path })))) ?? [],
    ),
  ),
)

const decodeInputMode = Schema.decodeUnknownSync(InputMode)

export const inputModesAtom = Atom.make((get) => decodedTables(get(inputModeTablesAtom), decodeInputMode))

export const selectionActionTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

const decodeSelectionAction = Schema.decodeUnknownSync(SelectionAction)

export const selectionActionsAtom = Atom.make((get) =>
  shownActions(
    decodedTables(get(selectionActionTablesAtom), decodeSelectionAction),
    answer(get(canvasSettingsAtom))?.hiddenActions ?? [],
  ),
)

export const attachedAtom = watchingAny(Schema.decodeUnknownSync(Schema.fromJsonString(Schema.Array(FieldAttachment))))

const fieldHistoryAtom = watchingAny(Schema.decodeUnknownSync(Schema.fromJsonString(Schema.Array(Schema.String))))

export const historyAtom = (query: string, stream: string) => fieldHistoryAtom(query, stream, "{}")

const decodePanel = Schema.decodeUnknownSync(Panel)

export type OfferedPanel = { readonly pkg: string; readonly kind: string; readonly panel: Panel }

export const offeredPanelsAtom = Atom.make(
  (get): ReadonlyMap<string, OfferedPanel> =>
    new Map(
      decodedTables(get(panelTablesAtom), decodePanel).map(({ pkg, value }) => {
        const kind = value.id === null ? pkg : `${pkg}/${value.id}`
        return [kind, { pkg, kind, panel: value }] as const
      }),
    ),
)

const panelRunning = Atom.family((key: string) => {
  const [kind = "", panel = ""] = key.split("\n")
  return Atom.make((get): boolean => {
    const own = get(offeredPanelsAtom).get(kind)
    const queries = [
      ...(own?.panel.busy ? [`${own.pkg}/${own.panel.busy}`] : []),
      ...get(streamSourcesAtom).flatMap(({ pkg, value }) => (value.busy ? [`${pkg}/${value.busy}`] : [])),
    ]
    return queries.map((query) => answer(get(panelBusy(query, panel, "{}")))).some((busy) => busy === true)
  })
})

export const panelRunningAtom = (kind: string, panel: string) => panelRunning(`${kind}\n${panel}`)

export const placedItemsAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const presetTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const commandTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const railActionTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const settingChoicesTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const settingEditorTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const settingsTabTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const settingAlsoTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const settingGroupTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const settingRowTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const presetsAtom = Atom.make((get) => offeredPresets(get(presetTablesAtom)))

export const POOL = "mozaic:workspace"

const workspaces = watching(WORKSPACES_QUERY, Schema.decodeUnknownSync(Schema.fromJsonString(WorkspacesReply)))

export const workspacesAtom = workspaces(POOL, toJson(Schema.encodeSync(Workspaces)({})))

const opened = watching(OPENED, Schema.decodeUnknownSync(Schema.fromJsonString(OpenedReply)))

export const openedAtom = opened(POOL, toJson(Schema.encodeSync(Opened)({})))

const links = watching(LINKS, Schema.decodeUnknownSync(Schema.fromJsonString(LinksReply)))

export const linksAtom = links(POOL, toJson(Schema.encodeSync(Links)({})))

const terminalRepos = watching(GIT_CURRENT_REPO, Schema.decodeUnknownSync(Schema.fromJsonString(Schema.NullOr(Repo))))

export const linkedTerminalAtom = Atom.family((panel: string) =>
  Atom.make((get) => (answer(get(linksAtom)) ?? []).find((link) => link.panel === panel)?.terminal ?? null),
)

export const terminalRepoAtom = Atom.family((terminal: string) =>
  Atom.make((get) => answer(get(terminalRepos(terminal, "{}"))) ?? null),
)

const panelNames = watching(PANEL_NAMES, Schema.decodeUnknownSync(Schema.fromJsonString(PanelNamesReply)))

export const panelNamesAtom = panelNames(POOL, toJson(Schema.encodeSync(PanelNames)({})))

export const copiedAtom = Atom.make<Copied | null>(null).pipe(Atom.keepAlive)

export const lastAskedAtom = Atom.make<string | undefined>(undefined).pipe(Atom.keepAlive)

export const pickedAtom = Atom.make<Picked | null>(null).pipe(Atom.keepAlive)

export const askBoxAtom = Atom.make<AskBox | null>(null).pipe(Atom.keepAlive)

export const ranAtom = Atom.make<ActionRan | null>(null).pipe(Atom.keepAlive)

export const panelNoteAtom = Atom.make<PanelNote | null>(null).pipe(Atom.keepAlive)

export const revealAtom = Atom.make<{ readonly panel: string; readonly tab: boolean } | null>(null).pipe(Atom.keepAlive)

export type Keeper = (panel: string, kind: string) => Promise<void>

export const keeperAtom = Atom.make<Keeper | null>(null).pipe(Atom.keepAlive)

export const revealAllAtom = Atom.make<{ readonly panels: readonly string[]; readonly canvas: boolean } | null>(
  null,
).pipe(Atom.keepAlive)

export const textMenuAtom = Atom.make<TextMenu | null>(null).pipe(Atom.keepAlive)

export const rightClickedAtom = Atom.make<readonly MenuChoice[]>([]).pipe(Atom.keepAlive)

export const layoutTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

const decodeLayout = Schema.decodeUnknownSync(Layout)

export type OfferedLayout = { readonly pkg: string; readonly value: Layout }

export const layoutProviderAtom = Atom.make(
  (get): OfferedLayout | null => decodedTables(get(layoutTablesAtom), decodeLayout)[0] ?? null,
)

const arrangements = watchingAny(Schema.decodeUnknownSync(Schema.fromJsonString(Arrangement)))

const UNLAID = AsyncResult.success<Answered<Arrangement>>({ unanswered: "No installed extension lays out workspaces" })

export const layoutAtom = Atom.family((workspace: string) =>
  Atom.make((get) => {
    const provider = get(layoutProviderAtom)
    return provider === null
      ? UNLAID
      : get(arrangements(`${provider.pkg}/${provider.value.arrangement}`, workspace, "{}"))
  }),
)

export const arrangementOf = async (registry: AtomRegistry.AtomRegistry, workspace: string) => {
  const laid = await Effect.runPromise(AtomRegistry.getResult(registry, layoutAtom(workspace)))
  if ("unanswered" in laid) throw new Error(laid.unanswered)
  return laid.value
}

const dockings = watchingAny(Schema.decodeUnknownSync(Schema.fromJsonString(Docked)))

const UNDOCKABLE = AsyncResult.success<Answered<Docked>>({ value: { panels: [] } })

export const dockedAtom = Atom.make((get) => {
  const provider = get(layoutProviderAtom)
  const query = provider?.value.docked ?? null
  return provider === null || query === null ? UNDOCKABLE : get(dockings(`${provider.pkg}/${query}`, POOL, "{}"))
})

export const dockedPanelsAtom = Atom.make((get): readonly DockedPanel[] => answer(get(dockedAtom))?.panels ?? [])

export const filesPanelAtom = Atom.make(
  (get): string | null => get(dockedPanelsAtom).find(({ kind }) => kind === FILES_PANEL)?.panel ?? null,
)

export const dockedKnownAtom = Atom.make((get) => answer(get(dockedAtom)) !== undefined)

export type Docking = {
  readonly panel: string
  readonly kind: string
  readonly side: DockingSide
  readonly before: string | null
}

export const dockingAtom = Atom.make<Docking | null>(null).pipe(Atom.keepAlive)

export const dockHoverAtom = Atom.make<DockingSide | null>(null).pipe(Atom.keepAlive)

export const undockedAtom = Atom.make<DockedPanel | null>(null).pipe(Atom.keepAlive)

export type EditorText = { readonly text: string; readonly base: string }

export const viewAtom = Atom.family((_panel: string) => Atom.make<TextView | undefined>(undefined).pipe(Atom.keepAlive))

export const editorTextAtom = Atom.family((_panel: string) =>
  Atom.make<EditorText | undefined>(undefined).pipe(Atom.keepAlive),
)

export const lineAtom = Atom.family((_panel: string) => Atom.make<number | null>(null).pipe(Atom.keepAlive))

export type Excerpting = { readonly path: string; readonly line: number; readonly whole: boolean }

export const excerptAtom = Atom.family((_panel: string) => Atom.make<Excerpting | null>(null).pipe(Atom.keepAlive))

export const excerptedAtom = Atom.family((panels: string) =>
  Atom.make(
    (get) =>
      new Map(
        panels.split("\n").flatMap((panel) => {
          const excerpt = get(excerptAtom(panel))
          return excerpt === null ? [] : [[panel, excerpt.line] as const]
        }),
      ),
  ),
)

const answer = <A>(result: AsyncResult.AsyncResult<Answered<A>, unknown>) => {
  const answered = Option.getOrUndefined(AsyncResult.value(result))
  return answered && "value" in answered ? answered.value : undefined
}

export const givenNamesAtom = Atom.make(
  (get): ReadonlySet<string> => new Set((answer(get(panelNamesAtom)) ?? []).map(({ panel }) => panel)),
)

export const panelKindsAtom = Atom.make(
  (get): ReadonlyMap<string, string> =>
    new Map(
      heldWithSheet(
        [...(answer(get(workspacesAtom)) ?? []).flatMap(({ panels }) => panels), ...get(dockedPanelsAtom)],
        get(scratchAtom),
      ).map(({ panel, kind }) => [panel, kind] as const),
    ),
)

export const aboutAtom = Atom.make((get): ReadonlyMap<string, About> => {
  const offered = get(offeredPanelsAtom)
  const asked = (panel: string, kind: string, query: (offered: Panel) => string | null): string | null => {
    const kept = offered.get(kind)
    const named = kept === undefined ? null : query(kept.panel)
    if (kept === undefined || named === null) return null
    return answer(get(panelKeyAtom(`${kept.pkg}/${named}`, panel, "{}"))) ?? null
  }
  const apps = get(offeredSectionsAtom)
  const appTitle = (app: string) => apps.find((section) => appKey(section) === app)?.title ?? ownAppTitle(app)
  const named = (panel: string, kind: string, cwd: string | null): string | null => {
    const app = appOfPanel(panel)
    if (app !== undefined) return appTitle(app)
    const kept = offered.get(kind)
    if (kept === undefined) return null
    const { name, folder, title } = kept.panel
    if (name !== null) return answer(get(panelNameAtom(`${kept.pkg}/${name}`, panel, "{}"))) ?? title
    return folder !== null && cwd !== null ? nameOf(cwd) : title
  }
  const given = new Map((answer(get(panelNamesAtom)) ?? []).map(({ panel, name }) => [panel, name] as const))
  const pooled = get(panelKindsAtom)
  const found = [...pooled].map(([panel, kind]) => {
    const cwd = asked(panel, kind, ({ folder }) => folder)
    return { panel, cwd, key: asked(panel, kind, ({ key }) => key), name: given.get(panel) ?? named(panel, kind, cwd) }
  })
  const names = numbered(found.map(({ panel, name }) => [panel, name] as const))
  return new Map(found.map(({ panel, cwd, key }) => [panel, { cwd, key, name: names.get(panel) ?? null }] as const))
})

const threadsOn = watching(THREADS, Schema.decodeUnknownSync(Schema.fromJsonString(Schema.Array(Thread))))

export const threadsAtom = (subject: string) => threadsOn(subjectStream(subject), "{}")

const NO_THREADS: readonly Thread[] = []

export const threadsOfAtom = Atom.family((subject: string) =>
  Atom.make((get): readonly Thread[] => answer(get(threadsAtom(subject))) ?? NO_THREADS),
)

export type OpenThreads = {
  readonly panel: string
  readonly subject: string
  readonly threads: readonly string[]
  readonly anchor: Anchor
  readonly anchorOf?: () => Anchor | undefined
  readonly inline?: boolean
}

export type ThreadBlockSlot = { readonly element: HTMLElement; readonly threads: readonly string[] }

export const threadBlocksAtom = Atom.family((_panel: string) =>
  Atom.make<readonly ThreadBlockSlot[]>([]).pipe(Atom.keepAlive),
)

export const openThreadsAtom = Atom.make<OpenThreads | null>(null).pipe(Atom.keepAlive)

export const resolvedShownAtom = Atom.family((_panel: string) => Atom.make(false).pipe(Atom.keepAlive))

export const panelSubjectsAtom = Atom.make(
  (get): ReadonlyMap<string, string> =>
    new Map(
      [...get(aboutAtom)].flatMap(([panel, { key }]) => {
        const kind = get(panelKindsAtom).get(panel)
        return kind === undefined || key === null ? [] : [[panel, panelSubject(kind, key)] as const]
      }),
    ),
)

export const previewingAtom = Atom.make((get): ReadonlySet<string> => {
  const offered = get(offeredPanelsAtom)
  const held = [...(answer(get(workspacesAtom)) ?? []).flatMap(({ panels }) => panels), ...get(dockedPanelsAtom)]
  return new Set(
    held.flatMap(({ panel, kind }) => {
      const own = offered.get(kind)
      if (own === undefined || own.panel.preview === null) return []
      return answer(get(panelBusy(`${own.pkg}/${own.panel.preview}`, panel, "{}"))) === true ? [panel] : []
    }),
  )
})

export const focusedPanelAtom = Atom.make<string | null>(null).pipe(Atom.keepAlive)

export const keysAtom = Atom.make(
  (get): ReadonlyMap<string, string> =>
    new Map([...get(aboutAtom)].flatMap(([panel, { key }]) => (key === null ? [] : [[panel, key] as const]))),
)

const settingsOf = <A>(pkg: string, decode: (answer: string) => A) =>
  Atom.make((get) =>
    Stream.unwrap(
      get
        .result(connectionAtom)
        .pipe(
          Effect.map((connection) =>
            connection
              .watchSettings(pkg)
              .pipe(
                Stream.map(
                  (watched): Answered<A> =>
                    watched._tag === "answer" ? { value: decode(watched.answer) } : { unanswered: watched.reason },
                ),
              ),
          ),
        ),
    ),
  )

export const extensionSettingsAtom = Atom.family((pkg: string) => settingsOf(pkg, decodeValues))

export const settingValuesAtom = Atom.family((pkg: string) =>
  Atom.make((get): unknown => answer(get(extensionSettingsAtom(pkg)))),
)

export const settingOnAtom = Atom.family((pkg: string) =>
  Atom.make((get) => {
    const values = get(settingValuesAtom(pkg))
    return (setting: string, otherwise: boolean) => {
      const value = at(values, fieldKey(setting))
      return typeof value === "boolean" ? value : otherwise
    }
  }),
)

export type RowItem = { readonly pkg: string; readonly item: Item }

export type RowSource = { readonly pkg: string; readonly query: string; readonly shownWhile: string | null }

const itemsOf = (answered: Item | readonly Item[] | null | undefined): readonly Item[] =>
  answered == null ? [] : "text" in answered ? [answered] : answered

export const rowItemsAtom = Atom.family((key: string) => {
  const { stream, sources }: { stream: string; sources: readonly RowSource[] } = JSON.parse(key)
  return Atom.make((get): readonly RowItem[] =>
    sources.flatMap(({ pkg, query, shownWhile }) =>
      get(shownWhileAtom(pkg))(shownWhile)
        ? itemsOf(answer(get(itemAtom(`${pkg}/${query}`, stream, "{}")))).map((item) => ({ pkg, item }))
        : [],
    ),
  )
})

export const rowKey = (stream: string, sources: readonly RowSource[]) => JSON.stringify({ stream, sources })

export const shownWhileAtom = Atom.family((pkg: string) =>
  Atom.make((get) => {
    const on = get(settingOnAtom(pkg))
    return (setting: string | null) => setting === null || on(setting, false)
  }),
)

const decodeRailAction = Schema.decodeUnknownSync(RailAction)

export type OfferedAction = { readonly pkg: string; readonly action: RailAction; readonly pressed?: boolean }

export const railActionsAtom = Atom.make((get): readonly OfferedAction[] =>
  decodedTables(get(railActionTablesAtom), decodeRailAction).map(({ pkg, value: action }) =>
    action.toggles === null
      ? { pkg, action }
      : { pkg, action, pressed: at(answer(get(extensionSettingsAtom(pkg))), fieldKey(action.toggles)) === true },
  ),
)

const canvasSettingsAtom = settingsOf("mozaic:canvas", (text) =>
  Schema.decodeUnknownSync(CanvasSettings)(snapDefaulted(JSON.parse(text))),
)

export const lookAtom = Atom.make((get) => {
  const tuned = answer(get(canvasSettingsAtom))
  return {
    codeColors: tuned?.codeColors ?? "quiet",
    bracketsByDepth: tuned?.bracketColors === "byDepth",
    diffView: tuned?.diffView ?? "unified",
    openFiles: tuned?.openFiles ?? { markdownLinks: true, codePaths: true, several: "menu" },
  } as const
})

export const selectingAtom = Atom.make((get) => {
  const tuned = answer(get(canvasSettingsAtom))?.selection
  return { bar: tuned?.bar ?? false, askBox: tuned?.askBox ?? "floating" } as const
})

export const workspaceViewAtom = Atom.make(
  (get): LayoutView => (answer(get(canvasSettingsAtom))?.workspaceView === "listView" ? "lst" : "canvas"),
)

export const sidebarLayoutAtom = Atom.make(
  (get): SidebarLayout => answer(get(canvasSettingsAtom))?.sidebarLayout ?? DEFAULT_LAYOUT,
)

export const filterStyleAtom = Atom.make(
  (get): FilterStyle => answer(get(canvasSettingsAtom))?.filterStyle ?? "dropdown",
)

export const panelSizeAtom = Atom.make((get) => {
  const tuned = answer(get(canvasSettingsAtom))
  return { w: tuned?.panelWidth ?? PANEL_SIZE.w, h: tuned?.panelHeight ?? PANEL_SIZE.h }
})

const workspaceSettingsAtom = settingsOf(
  "mozaic:workspace",
  Schema.decodeUnknownSync(Schema.fromJsonString(WorkspaceSettings)),
)

export const workspaceTuningAtom = Atom.make((get) => ({
  startsWith: answer(get(workspaceSettingsAtom))?.startsWith ?? "terminal",
}))

export const themesAtom = Atom.make<readonly Theme[]>([]).pipe(Atom.keepAlive)

export const featureTablesAtom = Atom.make<readonly OfferedContribution[]>([]).pipe(Atom.keepAlive)

export const featuresAtom = Atom.make((get): readonly Feature[] => [
  ...FEATURES,
  ...offeredFeatures(get(featureTablesAtom), get(offeredSectionsAtom)),
])

export const themeChoiceAtom = Atom.make((get): ThemeChoice => {
  const tuned = answer(get(canvasSettingsAtom))
  return { theme: tuned?.theme ?? "frappe", light: tuned?.lightTheme ?? "latte", dark: tuned?.darkTheme ?? "frappe" }
})

export const shownThemeAtom = Atom.make<Theme | undefined>(undefined).pipe(Atom.keepAlive)

export const paletteAtom = Atom.make((get) => get(shownThemeAtom)?.terminal ?? fallbackPalette)

export const swatchesAtom = Atom.make((get): readonly string[] => get(shownThemeAtom)?.swatches ?? SWATCHES)

export const workspaceColorsAtom = Atom.make((get) =>
  assigned(
    (answer(get(workspacesAtom)) ?? []).map(({ workspace, color }) => ({ key: workspace, color })),
    get(swatchesAtom),
  ),
)

export const groupColorsAtom = Atom.family((workspace: string) =>
  Atom.make((get) => {
    const found = answer(get(workspacesAtom))?.find((each) => each.workspace === workspace)
    return assigned(
      (found?.groups ?? []).map(({ group, color }) => ({ key: group, color })),
      get(swatchesAtom),
      get(workspaceColorsAtom).get(workspace) ?? null,
    )
  }),
)

export const tilingAtom = Atom.make((get) => {
  const tuned = answer(get(canvasSettingsAtom))
  return { gap: tuned?.tileGap ?? 10, share: tuned?.mainShare ?? 60 }
})

export const snapAtom = Atom.make((get) => {
  const tuned = answer(get(canvasSettingsAtom))
  return { edges: tuned?.canvasSnap === "edges", gap: tuned?.tileGap ?? 10 }
})

export const railAtom = Atom.make((get) => {
  const tuned = answer(get(canvasSettingsAtom))
  return {
    hidden: (tuned?.hiddenApps ?? []).map(currentApp),
    placed: {
      left: (tuned?.leftRail ?? []).map(currentApp),
      top: (tuned?.topRail ?? []).map(currentApp),
      right: (tuned?.rightRail ?? []).map(currentApp),
    },
    chosen: {
      sidebar: tuned?.sidebarApps ?? [],
      dialog: tuned?.dialogApps ?? [],
      panel: tuned?.panelApps ?? [],
      popover: tuned?.popoverApps ?? [],
    },
  }
})

export const railKnownAtom = Atom.make((get) => answer(get(canvasSettingsAtom)) !== undefined)

export const appDialogAtom = Atom.make<string | null>(null).pipe(Atom.keepAlive)

export const appPopoverAtom = Atom.make<string | null>(null).pipe(Atom.keepAlive)

export const appPanelAtom = Atom.make<string | null>(null).pipe(Atom.keepAlive)

export const firstLaunchAtom = Atom.make(false).pipe(Atom.keepAlive)

const decodeNewPanel = Schema.decodeUnknownOption(NewPanel)

export const newPanelAtom = Atom.make((get): ReadonlyMap<string, NewPanel> => {
  const reused = [...get(offeredPanelsAtom).values()].flatMap(({ pkg, kind, panel }) => {
    if (panel.reuse === null) return []
    const chosen = decodeNewPanel(at(answer(get(extensionSettingsAtom(pkg))), fieldKey(panel.reuse)))
    return [[kind, Option.getOrElse(chosen, () => "alwaysNew" as const)] as const]
  })
  return new Map(reused)
})

export const textAtom = Atom.family((hash: string) =>
  Atom.make(
    Effect.fnUntraced(function* (get) {
      const connection = yield* get.result(connectionAtom)
      return yield* connection.read(hash)
    }),
  ),
)

const persisted = <A>(
  key: string,
  read: (stored: string | null) => A,
  write: (value: A) => string,
  storage: () => Storage = () => localStorage,
) =>
  Atom.writable(
    () => {
      try {
        return read(storage().getItem(key))
      } catch {
        return read(null)
      }
    },
    (ctx, value: A) => {
      try {
        storage().setItem(key, write(value))
      } catch {}
      ctx.setSelf(value)
    },
  ).pipe(Atom.keepAlive)

const decodeSeen = Schema.decodeUnknownSync(Schema.fromJsonString(Schema.Array(Schema.String)))

const decodeWidths = Schema.decodeUnknownSync(
  Schema.fromJsonString(Schema.Struct({ left: Schema.optional(Schema.Number), right: Schema.optional(Schema.Number) })),
)

export const sidebarWidthsAtom = persisted<SidebarWidths>(
  SIDEBAR_WIDTHS_KEY,
  (stored) => (stored === null ? {} : decodeWidths(stored)),
  (widths) => JSON.stringify(widths),
)

const PaneRecord = Schema.Struct({
  shown: Schema.NullOr(Schema.String),
  split: Schema.NullOr(Schema.String),
  share: Schema.Number,
  hidden: Schema.Boolean,
})

const decodeSidebarState = Schema.decodeUnknownSync(
  Schema.fromJsonString(Schema.Struct({ left: PaneRecord, right: PaneRecord, folded: Schema.Array(Schema.String) })),
)

export const sidebarStateAtom = persisted<SidebarState>(
  SIDEBAR_STATE_KEY,
  (stored) => {
    try {
      return stored === null ? FRESH_STATE : decodeSidebarState(stored)
    } catch {
      return FRESH_STATE
    }
  },
  (state) => JSON.stringify(state),
)

export const settingsFoldsAtom = persisted<readonly string[]>(
  SETTINGS_FOLDS_KEY,
  (stored) => (stored === null ? [] : decodeSeen(stored)),
  (open) => JSON.stringify(open),
)

export const seenFeaturesAtom = persisted<readonly string[]>(
  SEEN_FEATURES_KEY,
  (stored) => (stored === null ? [] : decodeSeen(stored)),
  (seen) => JSON.stringify(seen),
)

export const recentPanelKindsAtom = persisted<readonly string[]>(
  RECENT_PANEL_KINDS_KEY,
  (stored) => (stored === null ? [] : decodeSeen(stored)),
  (recent) => JSON.stringify(recent),
)

export const noticedFeaturesAtom = persisted<readonly string[]>(
  NOTICED_FEATURES_KEY,
  (stored) => (stored === null ? [] : decodeSeen(stored)),
  (noticed) => JSON.stringify(noticed),
)

export const hiddenFeaturesAtom = persisted<readonly string[]>(
  HIDDEN_FEATURES_KEY,
  (stored) => (stored === null ? [] : decodeSeen(stored)),
  (hidden) => JSON.stringify(hidden),
)

export const welcomedAtom = persisted<boolean>(
  WELCOMED_KEY,
  (stored) => stored !== null,
  () => "true",
)

export const featuresSinceAtom = Atom.make(() => {
  try {
    const since = localStorage.getItem(FEATURES_SINCE_KEY)
    if (since !== null) return since
    const first = localStorage.getItem(SEEN_FEATURES_KEY) === null ? new Date().toISOString().slice(0, 10) : ""
    localStorage.setItem(FEATURES_SINCE_KEY, first)
    return first
  } catch {
    return ""
  }
}).pipe(Atom.keepAlive)

export const appWantedAtom = Atom.make<string | null>(null).pipe(Atom.keepAlive)

export const revealWantedAtom = Atom.make<string | null>(null).pipe(Atom.keepAlive)

export type SettingsPlace = { readonly tab?: string; readonly query?: string }

export const settingsDialogAtom = Atom.make<SettingsPlace | null>(null).pipe(Atom.keepAlive)

export const pageAtom = Atom.family((hash: string) =>
  Atom.make(
    Effect.fnUntraced(function* (get) {
      const connection = yield* get.result(connectionAtom)
      const text = yield* connection.read(hash)
      return text === null ? null : readPage(text)
    }),
  ),
)

export const outputPagesAtom = Atom.family((key: string) =>
  Atom.make(
    Effect.fnUntraced(function* (get) {
      const pages: (readonly OutputLine[] | null)[] = []
      for (const hash of key.split(" ").filter((each) => each !== "")) pages.push(yield* get.result(pageAtom(hash)))
      return pages
    }),
  ),
)

export type InFolder = { readonly panel: string; readonly cwd: string | null }

export const inFoldersAtom = Atom.family((workspace: string) =>
  Atom.make((get): readonly InFolder[] => {
    const listed = answer(get(workspacesAtom))?.find((each) => each.workspace === workspace)
    const offered = get(offeredPanelsAtom)
    const abouts = get(aboutAtom)
    return (listed?.panels ?? [])
      .filter(({ kind }) => offered.get(kind)?.panel.folder != null)
      .map(({ panel }) => ({ panel, cwd: abouts.get(panel)?.cwd ?? null }))
  }),
)

export const offeredSectionsAtom = Atom.make<readonly OfferedSection[]>([]).pipe(Atom.keepAlive)

const counted = watchingAny(Schema.decodeUnknownSync(Schema.fromJsonString(U32)))

export const badgesAtom = Atom.make(
  (get): ReadonlyMap<string, number> =>
    new Map(
      get(offeredSectionsAtom).flatMap((offer) =>
        offer.badge === null
          ? []
          : [[appKey(offer), answer(get(counted(offer.badge, offer.strm, "{}"))) ?? 0] as const],
      ),
    ),
)

const statused = watchingAny(Schema.decodeUnknownSync(Schema.fromJsonString(Schema.NullOr(Item))))

export const statusesAtom = Atom.make(
  (get): ReadonlyMap<string, Item | null> =>
    new Map(
      get(offeredSectionsAtom).flatMap((offer) => {
        const status = offer.status === null ? undefined : answer(get(statused(offer.status, offer.strm, "{}")))
        return status === undefined ? [] : [[appKey(offer), status] as const]
      }),
    ),
)

export const frontAtom = Atom.make((get): readonly string[] => {
  const current = answer(get(openedAtom))
  const workspace = answer(get(workspacesAtom))?.find((each) => each.workspace === current)
  if (!workspace) return []
  const arrangement = answer(get(layoutAtom(workspace.workspace)))
  return inFront(
    arrangement?.tabs ?? NO_TABS,
    workspace.panels.map(({ panel }) => panel),
    arrangement?.split ?? null,
  )
})

const answerAtom = Atom.family((key: string) => {
  const [stream = "", type = "", payload = ""] = key.split("\n")
  return Atom.make(
    Effect.fnUntraced(function* (get) {
      const connection = yield* get.result(connectionAtom)
      return yield* Effect.tryPromise(() => answered({ connection, stream }, type, payload))
    }),
  )
})

export const answerOf = (stream: string, type: string, payload: string, asOf = "") =>
  answerAtom([stream, type, payload, asOf].join("\n"))

export const choicesAtom = Atom.family((asking: string) =>
  Atom.make(
    Effect.fnUntraced(function* (get) {
      const connection = yield* get.result(connectionAtom)
      const lists: readonly (readonly [string, string])[] = JSON.parse(asking)
      return yield* Effect.promise(() =>
        Promise.all(
          lists.map(([stream, request]) =>
            entriesAnswered({ connection, stream }, request).catch((): readonly Entry[] => []),
          ),
        ),
      )
    }),
  ),
)

export type ScratchState =
  | { readonly stage: "picking"; readonly start?: string; readonly query?: string }
  | {
      readonly stage: "sheet"
      readonly pkg: string
      readonly sheet: Sheet
      readonly panel: string | null
      readonly problem?: string
    }
  | { readonly stage: "note"; readonly title: string }

const inSession = () => sessionStorage

export const scratchAtom = persisted<ScratchState | null>(
  NOTE_OPEN_KEY,
  (stored) => (stored ? { stage: "note", title: stored } : null),
  (state) => (state?.stage === "note" ? state.title : ""),
  inSession,
)

export const noteDraftAtom = persisted<string>(
  NOTE_DRAFT_KEY,
  (stored) => stored ?? "",
  (text) => text,
  inSession,
)

const Ran = Schema.Struct({ name: Schema.String, command: Schema.String, example: Schema.NullOr(Schema.String) })

export type Ran = typeof Ran.Type

const ComposerState = Schema.Union([
  Schema.Struct({ mode: Schema.Literals(["shell", "search"]) }),
  Schema.Struct({ mode: Schema.Literal("field"), prefix: Schema.String }),
  Schema.Struct({ mode: Schema.Literal("command"), ran: Ran }),
])

export type ComposerState = typeof ComposerState.Type

export const densityAtom = Atom.family((_stream: string) => Atom.make<Density | null>(null).pipe(Atom.keepAlive))

export const searchAtom = Atom.family((_stream: string) => Atom.make("").pipe(Atom.keepAlive))

const keptPerTerminal = <A>(key: string, value: Schema.Codec<A, unknown>, storage?: () => Storage) => {
  const decode = Schema.decodeUnknownSync(Schema.fromJsonString(Schema.Record(Schema.String, value)))
  return persisted<Kept<A>>(
    key,
    (stored) => (stored === null ? {} : decode(stored)),
    (kept) => JSON.stringify(kept),
    storage,
  )
}

const keptComposersAtom = keptPerTerminal(COMPOSERS_KEY, ComposerState)

const keptUnsentAtom = keptPerTerminal(UNSENT_KEY, Schema.String)

const Drafted = Schema.Struct({ text: Schema.String, base: Schema.String })

const keptDraftsAtom = keptPerTerminal(DRAFTS_KEY, Drafted, inSession)

export const draftAtom = Atom.family((panel: string) =>
  Atom.writable(
    (get) => get(keptDraftsAtom)[panel]?.text,
    (ctx, text: string | undefined) => {
      const kept = ctx.get(keptDraftsAtom)
      const base = kept[panel]?.base ?? ctx.get(editorTextAtom(panel))?.base ?? ""
      ctx.set(keptDraftsAtom, withKept(kept, panel, text === undefined ? undefined : { text, base }))
    },
  ),
)

export const draftBaseAtom = Atom.family((panel: string) => Atom.make((get) => get(keptDraftsAtom)[panel]?.base))

export const composerAtom = Atom.family((stream: string) =>
  Atom.writable(
    (get): ComposerState => get(keptComposersAtom)[stream] ?? { mode: "shell" },
    (ctx, composer: ComposerState) =>
      ctx.set(
        keptComposersAtom,
        withKept(ctx.get(keptComposersAtom), stream, composer.mode === "shell" ? undefined : composer),
      ),
  ),
)

const Folded = Schema.Struct({ opened: Schema.Array(Schema.String), closed: Schema.Array(Schema.String) })

const keptFoldingAtom = keptPerTerminal(FOLDING_KEY, Folded)

export const foldingAtom = Atom.family((workspace: string) =>
  Atom.writable(
    (get): Folding => get(keptFoldingAtom)[workspace] ?? NOTHING_FOLDED,
    (ctx, folding: Folding) => ctx.set(keptFoldingAtom, withKept(ctx.get(keptFoldingAtom), workspace, folding)),
  ),
)

export const dockedKindsAtom = persisted<readonly string[]>(
  DOCKED_KINDS_KEY,
  (stored) => (stored === null ? [] : decodeSeen(stored)),
  (kinds) => JSON.stringify(kinds),
)

export const unsentAtom = Atom.family((stream: string) =>
  Atom.writable(
    (get) => get(keptUnsentAtom)[stream] ?? "",
    (ctx, text: string) =>
      ctx.set(keptUnsentAtom, withKept(ctx.get(keptUnsentAtom), stream, text === "" ? undefined : text)),
  ),
)

export const keepComposersOfAtom = Atom.writable(
  () => null,
  (ctx, open: readonly string[]) => {
    const scratch = ctx.get(scratchAtom)
    const kept = [
      ...open,
      ...ctx.get(dockedPanelsAtom).map(({ panel }) => panel),
      ...(scratch?.stage === "sheet" && scratch.panel !== null ? [scratch.panel] : []),
    ]
    ctx.set(keptComposersAtom, keptOf(ctx.get(keptComposersAtom), kept))
    ctx.set(keptUnsentAtom, keptOf(ctx.get(keptUnsentAtom), kept))
    ctx.set(keptDraftsAtom, keptOf(ctx.get(keptDraftsAtom), kept))
  },
)

const decodeContent = Schema.decodeUnknownSync(Schema.fromJsonString(Content))

const shownContent = (watched: Watched): Answered<Content> => {
  if (watched._tag !== "answer") return { unanswered: watched.reason }
  try {
    return { value: decodeContent(watched.answer) }
  } catch (error) {
    return { unanswered: `It isn't section content Mozaic can draw: ${error instanceof Error ? error.message : error}` }
  }
}

export const contentAtom = Atom.family((key: string) => {
  const [stream = "", query = "", ...rest] = key.split("\n")
  const args = rest.join("\n")
  return Atom.make((get) =>
    Stream.unwrap(
      get
        .result(connectionAtom)
        .pipe(Effect.map((connection) => connection.watch(stream, query, args).pipe(Stream.map(shownContent)))),
    ),
  )
})

export const sectionContentAtom = (stream: string, query: string, args = "{}") =>
  contentAtom(`${stream}\n${query}\n${args}`)

export const chosenAtom = Atom.family((_app: string) => Atom.make<string | null>(null).pipe(Atom.keepAlive))
