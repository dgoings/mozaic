import { useAtomSet, useAtomValue } from "@effect/atom-react"
import { Cause, Effect, Schema } from "effect"
import { AsyncResult } from "effect/reactivity"
import { type CSSProperties, type MouseEvent, type ReactNode, useEffect, useEffectEvent, useRef, useState } from "react"
import { TemplateAsked } from "../generated/mozaic_workspace.ts"
import { AlertHost } from "./AlertHost.tsx"
import { AppPopover, popoverAnchor } from "./AppPopover.tsx"
import {
  appKey,
  closedApp,
  dockedStillOnCanvases,
  dockKey,
  dueToDock,
  HOMES,
  leftTheDock,
  type Opens,
  openedApp,
  panelOfDock,
  railLabel,
  SIDES,
  type Side,
  sideOf,
  WORKSPACE_ZONE,
} from "./apps.ts"
import {
  appDialogAtom,
  appPanelAtom,
  appPopoverAtom,
  appWantedAtom,
  commandTablesAtom,
  connectionAtom,
  type Docking,
  dockedKindsAtom,
  dockedKnownAtom,
  dockedPanelsAtom,
  dockingAtom,
  featuresSinceAtom,
  featureTablesAtom,
  firstLaunchAtom,
  inputModeTablesAtom,
  keepComposersOfAtom,
  layoutTablesAtom,
  listed,
  lostAtom,
  markerTablesAtom,
  offeredPanelsAtom,
  offeredSectionsAtom,
  openedAtom,
  POOL,
  panelStateTablesAtom,
  panelTablesAtom,
  placedItemsAtom,
  presetTablesAtom,
  railActionTablesAtom,
  railKnownAtom,
  rememberedStream,
  scratchAtom,
  scratchTablesAtom,
  selectionActionTablesAtom,
  settingAlsoTablesAtom,
  settingChoicesTablesAtom,
  settingEditorTablesAtom,
  settingGroupTablesAtom,
  settingRowTablesAtom,
  settingsDialogAtom,
  settingsTabTablesAtom,
  settingValuesAtom,
  sidebarLayoutAtom,
  sidebarStateAtom,
  sidebarWidthsAtom,
  streamMenuTablesAtom,
  streamSourceTablesAtom,
  themesAtom,
  undockedAtom,
  viewerTablesAtom,
  welcomedAtom,
  windowHookTablesAtom,
  workspacesAtom,
} from "./atoms.ts"
import { notify, sendHelpItems, sendShortcuts } from "./bridge.ts"
import { type Choice, ChoiceMenu } from "./ChoiceMenu.tsx"
import { PANEL_SIZE, type Point } from "./canvas.ts"
import { commandKey, helpItems, isCommandKey, offeredCommands } from "./commands.ts"
import type { Connection } from "./connection.ts"
import { DialogFrame } from "./DialogFrame.tsx"
import { useHeld } from "./held.ts"
import { NEW_WORKSPACE, TEMPLATE_ASKED, WORKSPACES } from "./hosts.ts"
import { TERMINAL, WORKSPACE } from "./kinds.ts"
import { useMenuCommands, workspaceNumbered } from "./menu.ts"
import { steppedBy } from "./mouse.ts"
import { PanelSheetHost } from "./PanelCard.tsx"
import { Problem } from "./Problem.tsx"
import { Here } from "./panel.ts"
import {
  arrangeSections,
  closePanel,
  createWorkspace,
  dockPanels,
  include,
  type Laying,
  openTemplate,
  openWorkspace,
  place,
  skippedProblem,
  startedPanel,
  useLaying,
} from "./panels.ts"
import { kept, listKey } from "./panelsKept.ts"
import { type ArrangedRail, Rail, RailToggle, useArrangedRail } from "./Rail.tsx"
import { buttonMenu, RAIL_NAMES } from "./railMenu.ts"
import { requested } from "./requests.ts"
import { ScratchHost } from "./Scratch.tsx"
import { SelectionHost } from "./Selections.tsx"
import { SettingsHost } from "./SettingsHost.tsx"
import { RailIcon, Sidebar, useCatalog, useStoredApps, useUndock, windowPutBacks } from "./Sidebar.tsx"
import { Lost } from "./StreamView.tsx"
import { MOZAIC } from "./settingsPage.ts"
import { shortcutsIn } from "./shortcutKeys.ts"
import {
  isShown,
  type PaneSide,
  paneToggled,
  paneToggling,
  railButton,
  railNumbered,
  railPressed,
  revealed,
} from "./sidebarLayout.ts"
import { sidebarStyle } from "./sidebarWidth.ts"
import { useSortable } from "./sortable.ts"
import { TextMenuHost } from "./TextMenu.tsx"
import { ThreadsHost } from "./Threads.tsx"
import { useTextSizeCommands } from "./textSizing.ts"
import { useTheme } from "./theme.ts"
import { offeredThemes } from "./themes.ts"
import { WorkspaceView } from "./WorkspaceView.tsx"
import { letGoOfPagesOutside } from "./webPark.ts"
import { welcomeDue } from "./welcome.ts"

const decodeTemplateAsked = Schema.decodeUnknownSync(Schema.fromJsonString(TemplateAsked))

const FIRST_WORKSPACE = "Main"
const FIRST_PLACE = { x: 0, y: 0, ...PANEL_SIZE }

export function App() {
  const connection = useAtomValue(connectionAtom)
  useTheme()
  const lost = useAtomValue(lostAtom)
  return (
    <>
      {AsyncResult.match(connection, {
        onInitial: () => (
          <>
            <TitleBar />
            <Status>{lost ? <Lost /> : <p className="status">Connecting to mozaicd…</p>}</Status>
          </>
        ),
        onFailure: (failure) => (
          <>
            <TitleBar />
            <Status>
              <Problem text={Cause.pretty(failure.cause)} />
            </Status>
          </>
        ),
        onSuccess: ({ value }) => <Workbench connection={value} />,
      })}
    </>
  )
}

function TitleBar({ children }: { children?: ReactNode }) {
  return (
    <header className="titlebar">
      <span className="title">Mozaic</span>
      {children}
    </header>
  )
}

function Status({ children }: { children: ReactNode }) {
  return (
    <main className="stream">
      <div className="content">{children}</div>
    </main>
  )
}

const firstWorkspace = async (laying: Laying) => {
  const { connection } = laying
  const kept = rememberedStream()
  if (kept === null) {
    await requested({ connection, stream: POOL }, NEW_WORKSPACE, JSON.stringify({ name: FIRST_WORKSPACE, here: null }))
    return
  }
  const workspace = await createWorkspace(connection, FIRST_WORKSPACE)
  await place(laying, workspace, kept, FIRST_PLACE)
  await include(connection, workspace, kept, TERMINAL)
}

const LET_GO_AFTER_MS = 10_000

function Workbench({ connection }: { connection: Connection }) {
  const laying = useLaying(connection)
  const answered = useHeld(useAtomValue(workspacesAtom))
  const opened = useHeld(useAtomValue(openedAtom))
  const dockedPanels = useAtomValue(dockedPanelsAtom)
  const dockedLoaded = useAtomValue(dockedKnownAtom)
  const livePanels = [
    ...listed(answered).flatMap((workspace) => workspace.panels.map((panel) => panel.panel)),
    ...dockedPanels.map(({ panel }) => panel),
  ]
  const livePanelsKey = livePanels.join(" ")
  const liveWorkspacesKey = listed(answered)
    .map(({ workspace }) => listKey(workspace))
    .join(" ")
  useEffect(() => {
    if (!dockedLoaded || livePanelsKey === "") return
    const waiting = setTimeout(() => {
      letGoOfPagesOutside(new Set(livePanelsKey.split(" ")))
      kept.forgetOutside([...livePanelsKey.split(" "), ...liveWorkspacesKey.split(" ")])
    }, LET_GO_AFTER_MS)
    return () => clearTimeout(waiting)
  }, [dockedLoaded, livePanelsKey, liveWorkspacesKey])
  useTextSizeCommands()
  const lost = useAtomValue(lostAtom)
  const setOffered = useAtomSet(offeredSectionsAtom)
  const setThemes = useAtomSet(themesAtom)
  const setFeatureTables = useAtomSet(featureTablesAtom)
  const setPlacedItems = useAtomSet(placedItemsAtom)
  const setPresetTables = useAtomSet(presetTablesAtom)
  const setCommandTables = useAtomSet(commandTablesAtom)
  const setRailActionTables = useAtomSet(railActionTablesAtom)
  const setPanelTables = useAtomSet(panelTablesAtom)
  const [panelsLoaded, setPanelsLoaded] = useState(false)
  const [layoutsLoaded, setLayoutsLoaded] = useState(false)
  const [asked, setAsked] = useState<readonly TemplateAsked[]>([])
  const setInputModeTables = useAtomSet(inputModeTablesAtom)
  const setScratchTables = useAtomSet(scratchTablesAtom)
  const setWindowHookTables = useAtomSet(windowHookTablesAtom)
  const setMarkerTables = useAtomSet(markerTablesAtom)
  const setViewerTables = useAtomSet(viewerTablesAtom)
  const setStreamSourceTables = useAtomSet(streamSourceTablesAtom)
  const setPanelStateTables = useAtomSet(panelStateTablesAtom)
  const setStreamMenuTables = useAtomSet(streamMenuTablesAtom)
  const setSelectionActionTables = useAtomSet(selectionActionTablesAtom)
  const setLayoutTables = useAtomSet(layoutTablesAtom)
  const setSettingChoicesTables = useAtomSet(settingChoicesTablesAtom)
  const setSettingEditorTables = useAtomSet(settingEditorTablesAtom)
  const setSettingsTabTables = useAtomSet(settingsTabTablesAtom)
  const setSettingAlsoTables = useAtomSet(settingAlsoTablesAtom)
  const setSettingGroupTables = useAtomSet(settingGroupTablesAtom)
  const setSettingRowTables = useAtomSet(settingRowTablesAtom)
  const catalog = useCatalog()
  const stored = useStoredApps()
  const homes = new Map([
    ...HOMES,
    ...[...catalog].flatMap(([app, item]) => (item.home ? [[app, item.home] as const] : [])),
  ])
  const rail = useArrangedRail(
    connection,
    [...catalog].flatMap(([key, item]) => (item.offRail ? [] : [key])),
    homes,
  )
  const inSidebar = (app: string) => {
    const item = catalog.get(app)
    return item?.kind === "app" && rail.opening(app, item.opens ?? "sidebar") === "sidebar"
  }
  const apps = stored.filter(inSidebar)
  const openOn = (side: Side) => rail.rails[side].filter((app) => apps.includes(app))
  const left = openOn("left")
  const right = [...openOn("right"), ...openOn("top")]
  const layout = useAtomValue(sidebarLayoutAtom)
  const sidebarState = useAtomValue(sidebarStateAtom)
  const setSidebarState = useAtomSet(sidebarStateAtom)
  const paneOf = (app: string): PaneSide => (sideOf(rail.rails, app) === "left" ? "left" : "right")
  const openIn = (pane: PaneSide) => (pane === "left" ? left : right)
  const shownApp = (app: string) => isShown(layout, sidebarState, paneOf(app), openIn(paneOf(app)), app)
  const undock = useUndock(connection)
  const putBack = (panel: string) =>
    undock(panel).catch((error: unknown) => setProblem(error instanceof Error ? error.message : String(error)))
  const sorting = useSortable((app, zone, before) => {
    const docked = panelOfDock(app)
    if (docked !== undefined && zone === WORKSPACE_ZONE) return putBack(docked)
    const side = SIDES.find((each) => each === zone)
    if (side) rail.drop(app, side, before)
  })
  const railOn = (side: Side) => (
    <AppRail
      side={side}
      rail={rail}
      sorting={sorting}
      catalog={catalog}
      shown={shownApp}
      onPress={pressRail}
      onPutBack={putBack}
      onOpenAs={openAs}
    />
  )
  const wanted = useAtomValue(appWantedAtom)
  const setWanted = useAtomSet(appWantedAtom)
  const appDialog = useAtomValue(appDialogAtom)
  const setAppDialog = useAtomSet(appDialogAtom)
  const setAppPanel = useAtomSet(appPanelAtom)
  const setFirstLaunch = useAtomSet(firstLaunchAtom)
  const appPopover = useAtomValue(appPopoverAtom)
  const setAppPopover = useAtomSet(appPopoverAtom)
  const dialogItem = appDialog === null ? undefined : catalog.get(appDialog)
  const popoverItem = appPopover === null ? undefined : catalog.get(appPopover)
  const [problem, setProblem] = useState<string>()
  const starting = useRef(false)
  const workspaces = listed(answered)
  const current = opened && "value" in opened ? opened.value : null
  const ready = answered !== undefined && "value" in answered && opened !== undefined && "value" in opened
  const first = workspaces[0]?.workspace
  const known = workspaces.some((workspace) => workspace.workspace === current)
  const shownIn = useRef(current)
  const setScratch = useAtomSet(scratchAtom)
  const shortcuts = JSON.stringify(shortcutsIn(useAtomValue(settingValuesAtom(MOZAIC))))

  useEffect(() => sendShortcuts(JSON.parse(shortcuts)), [shortcuts])

  const helps = JSON.stringify(helpItems(offeredCommands(useAtomValue(commandTablesAtom))))

  useEffect(() => sendHelpItems(JSON.parse(helps)), [helps])

  const keepComposersOf = useAtomSet(keepComposersOfAtom)
  const dockedKnown = useAtomValue(dockedKnownAtom)
  const open =
    answered !== undefined && "value" in answered && layoutsLoaded && dockedKnown
      ? JSON.stringify(workspaces.flatMap(({ panels }) => panels.map(({ panel }) => panel)))
      : null

  useEffect(() => {
    if (open !== null) keepComposersOf(JSON.parse(open))
  }, [open, keepComposersOf])

  useMenuCommands((command) => {
    const number = railNumbered(command)
    if (number !== null) {
      const app = railButton(rail.shown("left"), rail.shown("right"), number)
      if (app !== undefined) pressRail(app, false)
      return
    }
    const toggling = paneToggling(command)
    if (toggling !== null) return setSidebarState(paneToggled(sidebarState, toggling, openIn(toggling)))
    if (isCommandKey(command)) return setScratch({ stage: "picking", start: command })
    if (command === "new-workspace")
      return setScratch({ stage: "picking", start: commandKey(WORKSPACE, "new-workspace") })
    const at = workspaceNumbered(command)
    const chosen = at === null ? undefined : workspaces[at]
    if (chosen)
      openWorkspace(connection, chosen.workspace).catch((error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
  })

  useEffect(() => {
    const step = (event: globalThis.MouseEvent) => {
      const control = steppedBy(event.target, event.button)
      if (control === null) return
      event.preventDefault()
      control.click()
    }
    window.addEventListener("mouseup", step)
    return () => window.removeEventListener("mouseup", step)
  }, [])

  useEffect(() => {
    const before = shownIn.current
    shownIn.current = current
    if (before === null || before === current) return
    setAppDialog(null)
    setAppPopover(null)
  }, [current, setAppDialog, setAppPopover])

  const since = useAtomValue(featuresSinceAtom)
  const welcomed = useAtomValue(welcomedAtom)
  const setWelcomed = useAtomSet(welcomedAtom)

  const settled = workspaces.some(({ workspace, panels }) => workspace === current && panels.length > 0)

  useEffect(() => {
    if (!settled || !welcomeDue(since, welcomed)) return
    setWelcomed(true)
    setFirstLaunch(true)
  }, [settled, since, welcomed, setWelcomed, setFirstLaunch])

  useEffect(() => {
    if (!ready || !layoutsLoaded || starting.current || known) return
    starting.current = true
    const started = first === undefined ? firstWorkspace(laying) : openWorkspace(laying.connection, first)
    started
      .catch((error: unknown) => setProblem(error instanceof Error ? error.message : String(error)))
      .finally(() => {
        starting.current = false
      })
  }, [ready, layoutsLoaded, known, first, laying])

  useEffect(() => {
    const offer = () => {
      Effect.runPromise(connection.listSections()).then(setOffered, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("theme")).then(
        (offered) => setThemes(offeredThemes(offered)),
        (error: unknown) => setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("feature")).then(setFeatureTables, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("item")).then(setPlacedItems, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("preset")).then(setPresetTables, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("command")).then(setCommandTables, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("rail-action")).then(setRailActionTables, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("panel")).then(
        (tables) => {
          setPanelTables(tables)
          setPanelsLoaded(true)
        },
        (error: unknown) => setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("input-mode")).then(setInputModeTables, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("scratch")).then(setScratchTables, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("window-hook")).then(setWindowHookTables, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("marker")).then(setMarkerTables, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("viewer")).then(setViewerTables, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("stream-source")).then(setStreamSourceTables, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("panel-state")).then(setPanelStateTables, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("layout")).then(
        (tables) => {
          setLayoutTables(tables)
          setLayoutsLoaded(true)
        },
        (error: unknown) => setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("selection-action")).then(
        setSelectionActionTables,
        (error: unknown) => setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("stream-menu")).then(setStreamMenuTables, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("setting-choices")).then(
        setSettingChoicesTables,
        (error: unknown) => setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("setting-editor")).then(setSettingEditorTables, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("settings-tab")).then(setSettingsTabTables, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("setting-also")).then(setSettingAlsoTables, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("setting-group")).then(setSettingGroupTables, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
      Effect.runPromise(connection.listContributions("setting-row")).then(setSettingRowTables, (error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
    }
    offer()
    return connection.listen((message) => {
      if (message._tag === "restarted" || message._tag === "extensionsChanged") offer()
    })
  }, [
    connection,
    setOffered,
    setThemes,
    setFeatureTables,
    setPlacedItems,
    setPresetTables,
    setCommandTables,
    setRailActionTables,
    setPanelTables,
    setInputModeTables,
    setScratchTables,
    setWindowHookTables,
    setMarkerTables,
    setViewerTables,
    setStreamSourceTables,
    setPanelStateTables,
    setStreamMenuTables,
    setSelectionActionTables,
    setLayoutTables,
    setSettingChoicesTables,
    setSettingEditorTables,
    setSettingsTabTables,
    setSettingAlsoTables,
    setSettingGroupTables,
    setSettingRowTables,
  ])

  const offeredPanels = useAtomValue(offeredPanelsAtom)
  const onTemplate = useEffectEvent((template: TemplateAsked) =>
    openTemplate(laying, template, offeredPanels).then(
      ({ skipped }) => setProblem(skippedProblem(skipped)),
      (error: unknown) => setProblem(error instanceof Error ? error.message : String(error)),
    ),
  )

  useEffect(
    () =>
      connection.listen((message) => {
        if (message._tag !== "live" || message.typ !== TEMPLATE_ASKED) return
        const template = decodeTemplateAsked(message.payload)
        setAsked((waiting) => [...waiting, template])
      }),
    [connection],
  )

  useEffect(() => {
    if (!panelsLoaded || !layoutsLoaded || asked.length === 0) return
    setAsked([])
    for (const template of asked) onTemplate(template)
  }, [panelsLoaded, layoutsLoaded, asked])

  useEffect(
    () =>
      connection.listen((message) => {
        if (message._tag === "notify") notify(message.title, message.body, message.bounce)
      }),
    [connection],
  )

  const arrange = (next: readonly string[]) => {
    arrangeSections(laying, POOL, next).catch((error: unknown) =>
      setProblem(error instanceof Error ? error.message : String(error)),
    )
  }

  const docking = useAtomValue(dockingAtom)
  const setDocking = useAtomSet(dockingAtom)
  const docked = useAtomValue(dockedPanelsAtom)
  const onDocking = useEffectEvent(async ({ panel, kind, side, before }: Docking) => {
    setDocking(null)
    setProblem(undefined)
    const key = dockKey(panel)
    try {
      await dockPanels(laying, [...docked.filter((each) => each.panel !== panel), { panel, kind }])
      rail.drop(key, side, before)
      arrange(openedApp(stored, key))
      setWanted(key)
    } catch (error) {
      setProblem(error instanceof Error ? error.message : String(error))
    }
  })

  useEffect(() => {
    if (docking !== null) onDocking(docking)
  }, [docking])

  const wasDocked = useRef<typeof docked>([])
  const setUndocked = useAtomSet(undockedAtom)
  const onDockChanged = useEffectEvent(async () => {
    for (const { workspace, panel } of dockedStillOnCanvases(docked, workspaces)) {
      await closePanel(connection, workspace.workspace, panel, undefined).catch((error: unknown) =>
        setProblem(error instanceof Error ? error.message : String(error)),
      )
    }
    for (const leaving of leftTheDock(wasDocked.current, docked, workspaces, windowPutBacks)) setUndocked(leaving)
    for (const { panel } of wasDocked.current) {
      if (!docked.some((each) => each.panel === panel)) windowPutBacks.delete(panel)
    }
    wasDocked.current = docked
  })

  const dockSignature = [
    docked.map(({ panel }) => panel).join(" "),
    workspaces.flatMap(({ panels }) => panels.map(({ panel }) => panel)).join(" "),
  ].join("|")
  useEffect(() => {
    if (panelsLoaded && layoutsLoaded && dockedKnown && dockSignature !== "|") onDockChanged()
  }, [dockSignature, panelsLoaded, layoutsLoaded, dockedKnown])

  const dockedKinds = useAtomValue(dockedKindsAtom)
  const setDockedKinds = useAtomSet(dockedKindsAtom)
  const railKnown = useAtomValue(railKnownAtom)
  const dockable = [...offeredPanels.values()].map((offered) => ({ ...offered, dock: offered.panel.dock }))
  const due = panelsLoaded && layoutsLoaded && dockedKnown && railKnown ? dueToDock(dockable, docked, dockedKinds) : []
  const dueKinds = due.map(({ kind }) => kind).join(" ")
  const onDefaultDocks = useEffectEvent(async () => {
    setDockedKinds([...dockedKinds, ...due.map(({ kind }) => kind)])
    let held = docked
    let open = stored
    try {
      for (const offered of due) {
        const panel = await startedPanel(connection, offered, "{}")
        held = [...held, { panel, kind: offered.kind }]
        await dockPanels(laying, held)
        const key = dockKey(panel)
        const replaced = offered.panel.replaces
        const old = replaced === null ? null : appKey({ pkg: offered.pkg, section: replaced })
        rail.takeOver(old, key, offered.dock ?? "left")
        open = openedApp(old === null ? open : closedApp(open, old), key)
      }
      arrange(open)
    } catch (error) {
      setProblem(error instanceof Error ? error.message : String(error))
    }
  })

  useEffect(() => {
    if (dueKinds !== "") onDefaultDocks()
  }, [dueKinds])

  const pressApp = (app: string, alt: boolean) => {
    const item = catalog.get(app)
    const where = item?.kind === "app" ? rail.opening(app, item.opens ?? "sidebar") : "sidebar"
    if (where === "dialog") {
      setAppDialog((open) => (open === app ? null : app))
      return
    }
    if (where === "panel") {
      setAppPanel(app)
      return
    }
    if (where === "popover") {
      setAppPopover((open) => (open === app ? null : app))
      return
    }
    const pane = paneOf(app)
    const pressed = railPressed(layout, sidebarState, pane, openIn(pane), app, alt)
    setSidebarState(pressed.state)
    if (pressed.change === "close") arrange(closedApp(stored, app))
    if (pressed.change === "open") {
      arrange(openedApp(stored, app))
      if (layout === "stack") setWanted(app)
    }
  }

  const pressRail = (app: string, alt: boolean) => {
    const item = catalog.get(app)
    if (item?.kind === "action") item.run(connection)?.then((problem) => problem && rail.fail(problem))
    else pressApp(app, alt)
  }

  const openAs = (app: string, where: Opens) => {
    rail.openIn(app, where)
    setAppDialog((open) => (where === "dialog" ? app : open === app ? null : open))
    setAppPopover((open) => (where === "popover" ? app : open === app ? null : open))
    if (where === "panel") setAppPanel(app)
    if (where === "sidebar") arrange(openedApp(stored, app))
    else if (stored.includes(app)) arrange(closedApp(stored, app))
  }

  const wantedOpen = wanted !== null && stored.includes(wanted)
  const showApp = (app: string) => setWanted(app)
  const wantedItem = wanted === null ? undefined : catalog.get(wanted)
  const wantedWhere =
    wanted !== null && wantedItem?.kind === "app" ? rail.opening(wanted, wantedItem.opens ?? "sidebar") : "sidebar"
  const onWanted = useEffectEvent(() => {
    const app = wanted
    if (app === null) return
    if (wantedWhere !== "sidebar") {
      if (wantedWhere === "dialog") setAppDialog(app)
      if (wantedWhere === "panel") setAppPanel(app)
      if (wantedWhere === "popover") setAppPopover(app)
      setWanted(null)
      return
    }
    const pane = paneOf(app)
    const revealing = revealed(layout, sidebarState, pane, openIn(pane), app)
    if (revealing.state !== sidebarState) setSidebarState(revealing.state)
    if (wantedOpen) return
    arrangeSections(laying, POOL, openedApp(stored, app)).catch((error: unknown) =>
      setProblem(error instanceof Error ? error.message : String(error)),
    )
  })
  const wantedSignature = [
    wanted,
    wanted === null ? "" : paneOf(wanted),
    wantedOpen,
    wantedWhere,
    layout,
    JSON.stringify(sidebarState),
    stored.join(" "),
  ].join("|")
  useEffect(() => {
    if (wantedSignature !== "") onWanted()
  }, [wantedSignature])

  const sidebarWidths = useAtomValue(sidebarWidthsAtom)
  const showsLeft = left.length > 0 && !sidebarState.left.hidden
  const showsRight = right.length > 0 && !sidebarState.right.hidden
  const workspace = workspaces.find((each) => each.workspace === current)
  const unanswered = answered && "unanswered" in answered ? answered.unanswered : undefined
  const trouble = unanswered ?? problem
  return (
    <>
      <TitleBar>{railOn("top")}</TitleBar>
      <div
        className={[
          "workbench",
          showsLeft && "with-left",
          showsLeft && left.some((app) => app !== WORKSPACES) && "wide-left",
          showsRight && "with-right",
        ]
          .filter(Boolean)
          .join(" ")}
        style={sidebarStyle(sidebarWidths) as CSSProperties}
      >
        {railOn("left")}
        {showsLeft && (
          <Here value={workspace ?? null}>
            <Sidebar connection={connection} side="left" apps={left} />
          </Here>
        )}
        {workspace ? (
          <WorkspaceView
            key={workspace.workspace}
            connection={connection}
            workspace={workspace}
            workspaces={workspaces}
          />
        ) : (
          <Status>
            {lost ? (
              <Lost />
            ) : (
              <p className={trouble ? "status bad" : "status"}>{trouble ?? "Opening your workspaces…"}</p>
            )}
          </Status>
        )}
        {showsRight && (
          <Here value={workspace ?? null}>
            <Sidebar connection={connection} side="right" apps={right} />
          </Here>
        )}
        {railOn("right")}
        <SettingsHost connection={connection} rail={rail} catalog={catalog} />
        <AlertHost />
        {appDialog !== null && dialogItem?.kind === "app" && (
          <DialogFrame title={dialogItem.title} hint="" wide onClose={() => setAppDialog(null)}>
            <div className="app-dialog" data-about={dialogItem.about}>
              {dialogItem.draw(connection)}
            </div>
          </DialogFrame>
        )}
        {appPopover !== null && popoverItem?.kind === "app" && (
          <AppPopover
            app={appPopover}
            title={popoverItem.title}
            about={popoverItem.about}
            side={sideOf(rail.rails, appPopover)}
            onClose={() => setAppPopover(null)}
          >
            {popoverItem.draw(connection)}
          </AppPopover>
        )}
        <Here value={workspace ?? null}>
          <ScratchHost connection={connection} onShowApp={showApp} />
          <PanelSheetHost connection={connection} />
        </Here>
        <SelectionHost connection={connection} />
        <ThreadsHost connection={connection} />
        <TextMenuHost connection={connection} workspace={workspace?.workspace ?? null} />
      </div>
    </>
  )
}

type Menu = { readonly at: Point; readonly label: string; readonly choices: readonly Choice[] }

type AppRailProps = {
  side: Side
  rail: ArrangedRail
  sorting: ReturnType<typeof useSortable>
  catalog: ReturnType<typeof useCatalog>
  shown: (app: string) => boolean
  onPress: (app: string, alt: boolean) => void
  onPutBack: (panel: string) => void
  onOpenAs: (app: string, where: Opens) => void
}

function AppRail({ side, rail, sorting, catalog, shown: appShown, onPress, onPutBack, onOpenAs }: AppRailProps) {
  const [menu, setMenu] = useState<Menu>()
  const dialog = useAtomValue(settingsDialogAtom)
  const setDialog = useAtomSet(settingsDialogAtom)
  const popover = useAtomValue(appPopoverAtom)
  const shown = rail.shown(side)
  const arrange: Choice = { label: "Rail buttons…", run: () => setDialog({ tab: WORKSPACE, query: "rail" }) }

  const offer = (event: MouseEvent, app?: string) => {
    event.preventDefault()
    event.stopPropagation()
    const at = { x: event.clientX, y: event.clientY }
    if (app === undefined) {
      setMenu({ at, label: RAIL_NAMES[side], choices: [arrange] })
      return
    }
    const item = catalog.get(app)
    const choices = buttonMenu({
      side,
      position: { index: shown.indexOf(app), count: shown.length },
      docked: item?.kind === "app" && item.docked !== undefined,
      opening: item?.kind === "app" ? rail.opening(app, item.opens ?? "sidebar") : null,
      move: (by) => rail.move(app, by),
      moveTo: (to) => rail.drop(app, to, null),
      hide: () => rail.hide(app, true),
      openAs: (where) => onOpenAs(app, where),
      putBack: () => item?.kind === "app" && item.docked !== undefined && onPutBack(item.docked),
      arrange,
    })
    setMenu({ at, label: catalog.get(app)?.title ?? app, choices })
  }

  return (
    <>
      <Rail
        side={side}
        label={RAIL_NAMES[side]}
        onContextMenu={(event) => offer(event)}
        {...sorting.zone(side, side === "top" ? "x" : "y")}
      >
        {shown.map((app) => {
          const known = catalog.get(app)
          if (!known) return null
          return (
            <RailToggle
              key={app}
              label={railLabel(known)}
              pressed={known.kind === "app" ? appShown(app) || popover === app : known.pressed}
              onToggle={(alt) => onPress(app, alt)}
              onContextMenu={(event) => offer(event, app)}
              data-about={known.about}
              {...sorting.item(app)}
              {...popoverAnchor(app)}
            >
              <RailIcon item={known} worded={side === "top"} />
            </RailToggle>
          )
        })}
        {rail.problem && dialog === null && side === "right" && (
          <Problem text={rail.problem} className="rail-problem" />
        )}
      </Rail>
      {menu && <ChoiceMenu {...menu} onClose={() => setMenu(undefined)} />}
    </>
  )
}
