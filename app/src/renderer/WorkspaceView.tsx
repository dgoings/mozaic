import { RegistryContext, useAtomSet, useAtomValue } from "@effect/atom-react"
import { Option } from "effect"
import { AsyncResult } from "effect/reactivity"
import { type CSSProperties, type ReactNode, useContext, useEffect, useEffectEvent, useRef, useState } from "react"
import type { LayoutView as Shown, TabSplit } from "../generated/mozaic_ui.ts"
import type { Workspace } from "../generated/mozaic_workspace.ts"
import { appPanel, dockHoverOf, dockingSide, WELCOME, WORKSPACE_ZONE } from "./apps.ts"
import {
  aboutAtom,
  appPanelAtom,
  arrangementOf,
  composerAtom,
  dockHoverAtom,
  dockingAtom,
  excerptAtom,
  firstLaunchAtom,
  focusedPanelAtom,
  groupColorsAtom,
  keeperAtom,
  keysAtom,
  layoutAtom,
  lineAtom,
  linksAtom,
  listed,
  type OfferedPanel,
  offeredPanelsAtom,
  type PathWanted,
  panelSizeAtom,
  pathWantedAtom,
  previewingAtom,
  revealAllAtom,
  revealAtom,
  settingsDialogAtom,
  settingValuesAtom,
  tilingAtom,
  undockedAtom,
  workspaceViewAtom,
} from "./atoms.ts"
import { BranchChip } from "./BranchChip.tsx"
import { Canvas, type Focusing } from "./Canvas.tsx"
import { ChoiceMenu } from "./ChoiceMenu.tsx"
import { arranged, besideOf, nearestFree, type Point, restored, viewCenter } from "./canvas.ts"
import type { Connection } from "./connection.ts"
import { focusFront } from "./focus.ts"
import { heldElsewhere } from "./grouping.ts"
import { useHeld } from "./held.ts"
import { APP, SKETCH, TERMINAL, WORKSPACE } from "./kinds.ts"
import { ListView } from "./ListView.tsx"
import { MenuBox } from "./MenuBox.tsx"
import { type SplitCommand, splitCommand, useCloses, useMenuCommands } from "./menu.ts"
import { NewPanelButton } from "./NewPanelButton.tsx"
import { useNewPanel } from "./newPanel.tsx"
import { PanelDot } from "./PanelDot.tsx"
import { type Kinds, PanelBody, PanelTools, PaneMenu, TabName } from "./PaneParts.tsx"
import { Problem } from "./Problem.tsx"
import { Here, KeepPreview, OpenBeside, type Opening } from "./panel.ts"
import {
  canSplit,
  hereFor,
  includeAt,
  keepPreview,
  newOfferedPanel,
  openPayload,
  type Placing,
  place,
  placeBehind,
  placeWanted,
  type Spreads,
  setSplit,
  setTabs,
  showAs,
  standAlone,
  useLaying,
  type WantedPanel,
} from "./panels.ts"
import { Edited, panelTitle } from "./panelTypes.tsx"
import { type PaneChoices, SplitTiles } from "./SplitTiles.tsx"
import { MOZAIC } from "./settingsPage.ts"
import { openPanelSheet } from "./sheets.ts"
import { shortcutsIn, splitKeysIn } from "./shortcutKeys.ts"
import { placedBefore, useSortable } from "./sortable.ts"
import {
  closedIn,
  stepped as dividerStepped,
  fillPane,
  focused,
  fromTiling,
  inPanes,
  neighbour,
  openedIn,
  paneAfter,
  returned,
  showing,
  splitPane,
  synced,
} from "./split.ts"
import { TextSizeChip } from "./TextSizeChip.tsx"
import { ThreadChip } from "./Threads.tsx"
import { closed, members, NO_TABS, only, opened, stepped, type TabState, TILINGS, tiled } from "./tabs.ts"
import { RULE } from "./textMenu.ts"
import { useHere } from "./useHere.ts"
import { firstPlaces } from "./welcome.ts"

type Props = { connection: Connection; workspace: Workspace; workspaces: readonly Workspace[] }

export function WorkspaceView({ connection, workspace, workspaces }: Props) {
  const laying = useLaying(connection)
  const id = workspace.workspace
  const layout = useHeld(useAtomValue(layoutAtom(id)))
  const arrangement = layout && "value" in layout ? layout.value : undefined
  const stored = arrangement?.tabs ?? NO_TABS
  const [chosen, setChosen] = useState<TabState>()
  const [problem, setProblem] = useState<string>()
  const [tools, setTools] = useState<HTMLElement | null>(null)
  const [choosing, setChoosing] = useState(false)
  const body = useRef<HTMLDivElement>(null)
  const shell = useRef<HTMLDivElement>(null)
  const [focusing, setFocusing] = useState<Focusing>()
  const spreads = useRef<Spreads>(new Map())
  const previewOpening = useRef<{ readonly path: string; readonly panel: Promise<string | undefined> }>(undefined)
  const [shownAs, setShownAs] = useState<Shown>()
  const startingView = useAtomValue(workspaceViewAtom)
  const registry = useContext(RegistryContext)
  const keys = useAtomValue(keysAtom)
  const abouts = useAtomValue(aboutAtom)
  const previewing = useAtomValue(previewingAtom)
  const groupColors = useAtomValue(groupColorsAtom(id))
  const offeredPanels = useAtomValue(offeredPanelsAtom)
  const links = listed(Option.getOrUndefined(AsyncResult.value(useAtomValue(linksAtom))))
  const panels = workspace.panels.map((panel) => panel.panel)
  const kinds = new Map(workspace.panels.map((panel) => [panel.panel, panel.kind]))
  const tabs = members(chosen ?? stored, panels)
  const view = shownAs ?? arrangement?.view ?? startingView
  const panelSize = useAtomValue(panelSizeAtom)
  const { gap, share } = useAtomValue(tilingAtom)
  const [chosenSplit, setChosenSplit] = useState<TabSplit>()
  const kept = chosenSplit ?? arrangement?.split ?? null
  const split = kept && showing(kept, tabs.open)
  const splitShown = split?.shown === true && tabs.active !== null
  const filling = useRef<number>(undefined)

  const splitKeys = splitKeysIn(shortcutsIn(useAtomValue(settingValuesAtom(MOZAIC))))

  const failed = (error: unknown) => setProblem(error instanceof Error ? error.message : String(error))

  const change = (next: TabState) => {
    if (tabs.active !== null && next.active === null) setFocusing({ panel: tabs.active })
    setChosen(next)
    setProblem(undefined)
    setTabs(laying, id, next).catch(failed)
  }

  const changeSplit = (next: TabSplit) => {
    setChosenSplit(next)
    setProblem(undefined)
    setSplit(laying, id, next).catch((error) => {
      setChosenSplit(undefined)
      failed(error)
    })
  }

  const arrange = (next: { readonly tabs: TabState; readonly split: TabSplit }) => {
    if (tabs.active !== null && next.tabs.active === null) setFocusing({ panel: tabs.active })
    setChosen(next.tabs)
    setChosenSplit(next.split)
    setProblem(undefined)
    const sent = next.tabs === tabs ? Promise.resolve() : setTabs(laying, id, next.tabs)
    sent
      .then(() => (next.split === split ? undefined : setSplit(laying, id, next.split)))
      .catch((error) => {
        setChosen(undefined)
        setChosenSplit(undefined)
        failed(error)
      })
  }

  const together = split?.shown === true

  const openTab = (panel: string) => {
    if (split?.shown) arrange(openedIn(tabs, split, panel))
    else change(opened(tabs, panel))
  }

  const closeTab = (panel: string) => {
    if (split?.shown) arrange(closedIn(tabs, split, panel))
    else change(closed(tabs, panel))
  }

  const stepTab = (by: 1 | -1) => {
    const next = stepped(tabs, by)
    if (together && next.active !== null) openTab(next.active)
    else change(next)
  }

  const splitChosen = (shown: boolean) => {
    if (!shown) return split && changeSplit({ ...split, shown: false })
    const start = { ...(split ?? fromTiling(tabs, share)), shown: true }
    const next = tabs.active === null ? { ...tabs, active: tabs.open[0] ?? null } : tabs
    arrange({ tabs: synced(next, start), split: start })
  }

  const backToSplit = () => {
    if (split === null) return
    const back = returned(split, tabs.active)
    arrange({ tabs: synced(tabs, back), split: back })
  }

  const paneFocused = (at: number) => {
    if (split === null) return
    const next = focused(split, at)
    arrange({ tabs: synced(tabs, next), split: at === split.focus ? split : next })
  }

  const paneClosed = (next: TabSplit) => arrange({ tabs: synced(tabs, next), split: next })

  const paneFilled = (at: number, panel: string) => {
    if (split === null) return
    const next = fillPane(split, at, panel)
    arrange({ tabs: synced(opened(tabs, panel), next), split: next })
  }

  const splitKeyed = (action: SplitCommand) => {
    if (!canSplit(laying) || tabs.active === null) return
    const live = splitShown ? split : null
    if (action.kind === "split") {
      const base = live ?? { ...(split ?? fromTiling(tabs, share)), shown: true }
      const next = splitPane(base, base.focus, action.axis)
      return next && arrange({ tabs: synced(tabs, next), split: next })
    }
    if (action.kind === "alone") {
      const panel = live?.panes[live.focus]?.panel
      if (panel) return alone(panel)
      return split !== null && !split.shown ? backToSplit() : undefined
    }
    if (live === null) return
    const at =
      action.kind === "cycle"
        ? paneAfter(live, action.by)
        : action.kind === "focus"
          ? neighbour(live, live.focus, action.direction)
          : undefined
    if (action.kind === "step") {
      const next = dividerStepped(live, live.focus, action.direction)
      return next && paneClosed(next)
    }
    if (at !== undefined && at !== live.focus) paneFocused(at)
  }

  const madeInPane = useEffectEvent((at: number, panel: string) => paneFilled(at, panel))

  const alone = (panel: string) => {
    splitChosen(false)
    change(only(tabs, panel))
  }

  useCloses(() => {
    if (tabs.active === null) return false
    closeTab(tabs.active)
    return true
  })

  const announce = useEffectEvent((panel: string) => registry.set(focusedPanelAtom, panel))
  useEffect(() => {
    if (tabs.active !== null) announce(tabs.active)
  }, [tabs.active])

  const where = useHere(workspace)

  const nextPlace = () => besideOf(undefined, [...arranged(panels, arrangement?.panels ?? []).values()], panelSize)

  const newTerminal = () => {
    const offered = offeredPanels.get(TERMINAL)
    if (!offered) return setProblem(`No installed extension draws ${TERMINAL} panels`)
    newOfferedPanel(laying, id, offered, openPayload(offered, null, hereFor(offered, where)), nextPlace())
      .then((panel) => show(panel))
      .catch(failed)
  }

  useMenuCommands((command) => {
    if (command === "next-tab") stepTab(1)
    if (command === "previous-tab") stepTab(-1)
    if (command === "new-terminal") newTerminal()
    if (command === "new-panel") chooseNewPanel()
    const keyed = splitCommand(command, splitShown)
    if (keyed) splitKeyed(keyed)
  })

  const show = (panel: string, alongside?: readonly string[]) => {
    if (tabs.active === null && view === "canvas") setFocusing({ panel, alongside })
    else openTab(panel)
  }

  const keepAnswer = async (panel: string, kind: string) => {
    const laid = await arrangementOf(registry, id)
    const box = (body.current ?? shell.current)?.getBoundingClientRect()
    const middle = viewCenter(restored(laid.camera), { w: box?.width ?? 0, h: box?.height ?? 0 })
    const place = nearestFree(middle, panelSize, [...arranged(panels, laid.panels).values()])
    await standAlone(laying.connection, id, panel)
    await includeAt(laying, id, panel, kind, place)
    if (view === "lst") shownAsChanged("canvas")
    if (tabs.active !== null) change({ ...tabs, active: null })
    setFocusing({ panel })
  }

  useEffect(() => {
    registry.set(keeperAtom, keepAnswer)
  })
  useEffect(() => () => registry.set(keeperAtom, null), [registry])

  const newPanel = useNewPanel({
    connection,
    workspace,
    workspaces,
    bounds: () => {
      const box = body.current?.getBoundingClientRect()
      return { w: box?.width ?? 0, h: box?.height ?? 0 }
    },
    onMade: (panel) => {
      const at = filling.current
      filling.current = undefined
      if (at === undefined) show(panel)
      else madeInPane(at, panel)
    },
    onProblem: setProblem,
    onCancel: () => {
      filling.current = undefined
    },
  })

  const chooseNewPanel = () => {
    filling.current = undefined
    if (tabs.active !== null) change({ ...tabs, active: null })
    setChoosing(true)
  }

  const openTabs = (opening: readonly string[]) => {
    const first = opening[0]
    if (first === undefined) return
    if (split?.shown) {
      const placed = opening.reduce<{ readonly tabs: TabState; readonly split: TabSplit }>(
        (held, panel) => openedIn(held.tabs, held.split, panel),
        { tabs, split },
      )
      return arrange(placed)
    }
    const next = opening.reduce(opened, tabs)
    const alone = opening.length > 1 && next.open.every((panel) => opening.includes(panel))
    change({ ...next, active: first, tiling: alone ? "sideBySide" : next.tiling })
  }

  const shownAsChanged = (next: Shown) => {
    setShownAs(next)
    showAs(laying, id, next).catch(failed)
  }

  const titleOf = (panel: string) => {
    const kind = workspaces.flatMap((each) => each.panels).find((held) => held.panel === panel)?.kind
    return panelTitle(kind ?? "", abouts.get(panel))
  }

  const placing: Placing = {
    laying,
    offered: offeredPanels,
    keys,
    links,
    size: panelSize,
    spreads: spreads.current,
    now: Date.now,
    titleOf,
    previewing,
  }

  const pointAt = (panel: string, { key, line }: WantedPanel, wasThere: boolean) => {
    if (line === null) return
    registry.set(lineAtom(panel), line)
    if (key === null) return
    const excerpt = registry.get(excerptAtom(panel))
    if (!wasThere || previewing.has(panel) || excerpt?.path === key)
      registry.set(excerptAtom(panel), { path: key, line, whole: false })
  }

  const placedBehind = async (behind: Workspace, offered: OfferedPanel, wanted: WantedPanel) => {
    const laid = await arrangementOf(registry, behind.workspace)
    const panel = await placeBehind(placing, behind, laid, offered, wanted)
    pointAt(
      panel,
      wanted,
      behind.panels.some((held) => held.panel === panel),
    )
  }

  const showWanted = async (wanted: WantedPanel): Promise<string | undefined> => {
    const { kind, args, beside } = wanted
    const offered = offeredPanels.get(kind)
    if (!offered) return void setProblem(`No installed extension draws ${kind} panels`)
    if (offered.panel.sheet === true) return void openPanelSheet(connection, registry, offered, args, beside)
    const behind = heldElsewhere(workspaces, id, beside, beside)
    try {
      if (behind) return void (await placedBehind(behind, offered, wanted))
      const panel = await placeWanted(placing, { workspace, placed: arrangement?.panels ?? [], tabs }, offered, wanted)
      pointAt(
        panel,
        wanted,
        workspace.panels.some((held) => held.panel === panel),
      )
      if (beside != null && kinds.get(beside) === SKETCH) show(panel, [beside])
      else if (!(wanted.claude && beside != null)) show(panel)
      return panel
    } catch (error) {
      failed(error)
    }
  }

  const opener = [...offeredPanels.values()].find(({ panel }) => panel.ask?.pick === "file")

  const openBeside = (
    path: string,
    beside: string | null,
    { line = null, second = false, preview: asked = false }: Opening = {},
  ) => {
    const preview = asked || (line !== null && !second)
    if (!opener) return setProblem("No installed extension opens files")
    const settling = previewOpening.current
    if (settling?.path === path && !preview) {
      settling.panel.then((panel) => panel && keepPreview(connection, opener, panel)).catch(failed)
      return
    }
    const args = openPayload(opener, path, preview ? { preview } : {})
    const panel = showWanted({ kind: opener.kind, args, key: path, beside, line, second, claude: false })
    if (!preview) return
    previewOpening.current = { path, panel }
    panel.finally(() => {
      if (previewOpening.current?.panel === panel) previewOpening.current = undefined
    })
  }

  const keepPanel = (panel: string) => {
    const own = offeredPanels.get(kinds.get(panel) ?? "")
    if (own && previewing.has(panel)) keepPreview(connection, own, panel).catch(failed)
  }

  const onWanted = useEffectEvent((wanted: WantedPanel) => showWanted(wanted))

  const wantedApp = useAtomValue(appPanelAtom)
  const onWantedApp = useEffectEvent((app: string) => {
    registry.set(appPanelAtom, null)
    const panel = appPanel(app)
    if (panels.includes(panel)) {
      show(panel)
      return
    }
    includeAt(laying, id, panel, APP, nextPlace())
      .then(() => show(panel))
      .catch(failed)
  })

  useEffect(() => {
    if (wantedApp) onWantedApp(wantedApp)
  }, [wantedApp])

  const firstLaunch = useAtomValue(firstLaunchAtom)
  const onFirstLaunch = useEffectEvent(() => {
    registry.set(firstLaunchAtom, false)
    const terminal = workspace.panels.find((panel) => panel.kind === TERMINAL)?.panel
    if (terminal === undefined) return registry.set(appPanelAtom, WELCOME)
    const places = firstPlaces()
    const welcome = appPanel(WELCOME)
    place(laying, id, terminal, places.terminal)
      .then(() => includeAt(laying, id, welcome, APP, places.welcome))
      .then(() => {
        setFocusing({ panel: terminal, fit: [terminal, welcome] })
        registry.set(composerAtom(terminal), { mode: "shell" })
        setTimeout(focusFront, 50)
      })
      .catch(failed)
  })

  useEffect(() => {
    if (firstLaunch) onFirstLaunch()
  }, [firstLaunch])

  const undocked = useAtomValue(undockedAtom)
  const onUndocked = useEffectEvent(({ panel, kind }: { panel: string; kind: string }) => {
    registry.set(undockedAtom, null)
    includeAt(laying, id, panel, kind, nextPlace())
      .then(() => show(panel))
      .catch(failed)
  })

  useEffect(() => {
    if (undocked) onUndocked(undocked)
  }, [undocked])

  const setDocking = useAtomSet(dockingAtom)
  const sorting = useSortable((panel, zone, before) => {
    if (zone === TABS) return change({ ...tabs, open: placedBefore(tabs.open, panel, before) })
    const side = dockingSide(zone)
    const kind = kinds.get(panel)
    if (side && kind) setDocking({ panel, kind, side, before })
  })

  const setDockHover = useAtomSet(dockHoverAtom)
  const hoveredSide = dockHoverOf(sorting.hovering)
  useEffect(() => {
    setDockHover(hoveredSide)
    return () => setDockHover(null)
  }, [hoveredSide, setDockHover])

  const wantedPath = useAtomValue(pathWantedAtom)
  const onWantedPath = useEffectEvent(({ path, beside = null, opening }: PathWanted) => {
    registry.set(pathWantedAtom, null)
    openBeside(path, beside, opening)
  })

  useEffect(() => {
    if (wantedPath) onWantedPath(wantedPath)
  }, [wantedPath])

  const reveal = useAtomValue(revealAtom)
  const onReveal = useEffectEvent((panel: string, tab: boolean) => {
    registry.set(revealAtom, null)
    if (!panels.includes(panel)) return
    if (tab) openTab(panel)
    else show(panel)
  })

  useEffect(() => {
    if (reveal) onReveal(reveal.panel, reveal.tab)
  }, [reveal])

  const revealAll = useAtomValue(revealAllAtom)
  const onRevealAll = useEffectEvent((wanted: readonly string[], canvas: boolean) => {
    registry.set(revealAllAtom, null)
    const here = wanted.filter((panel) => panels.includes(panel))
    const first = here[0]
    if (first === undefined) return
    if (!canvas && (tabs.active !== null || view === "lst")) return openTabs(here)
    if (view === "lst") shownAsChanged("canvas")
    if (tabs.active !== null) change({ ...tabs, active: null })
    setFocusing({ panel: first, fit: here })
  })

  useEffect(() => {
    if (revealAll) onRevealAll(revealAll.panels, revealAll.canvas)
  }, [revealAll])

  useEffect(
    () =>
      connection.listen((message) => {
        if (message._tag === "panelWanted") onWanted({ ...message, second: false, claude: true })
      }),
    [connection],
  )

  const paneChoices: PaneChoices = (at, from) => {
    const placed = split === null ? new Set<string>() : inPanes(split)
    const fill = (panel: string) => ({ label: titleOf(panel), run: () => paneFilled(at, panel) })
    const loose = tabs.open.filter((panel) => !placed.has(panel)).map(fill)
    const others = panels.filter((panel) => !tabs.open.includes(panel)).map(fill)
    const made = newPanel.entries(from, nextPlace()).map((entry) =>
      "run" in entry
        ? {
            ...entry,
            run: () => {
              filling.current = at
              entry.run()
            },
          }
        : entry,
    )
    return [loose, others, made]
      .filter((group) => group.length > 0)
      .flatMap((group, each) => (each === 0 ? group : [RULE, ...group]))
  }

  const stripes = new Map(
    workspace.groups.flatMap((group) =>
      group.panels.map((panel) => [panel, groupColors.get(group.group) ?? ""] as const),
    ),
  )

  return (
    <Here value={workspace}>
      <OpenBeside value={openBeside}>
        <KeepPreview value={keepPanel}>
          <div ref={shell} className="workspace" data-zone={WORKSPACE_ZONE} data-axis="x">
            <TabStrip
              connection={connection}
              tabs={tabs}
              kinds={kinds}
              stripes={stripes}
              sorting={sorting}
              together={splitShown && split ? inPanes(split) : null}
              splittable={canSplit(laying)}
              onChange={change}
              onOpen={openTab}
              onClose={closeTab}
              onSplit={splitChosen}
              onBack={split !== null && !split.shown && tabs.active !== null && canSplit(laying) ? backToSplit : null}
            />
            {problem && <Problem text={problem} />}
            {tabs.active === null ? (
              <div ref={body} className="workspace-body">
                {view === "lst" ? (
                  <ListView
                    connection={connection}
                    workspace={workspace}
                    rects={arranged(panels, arrangement?.panels ?? [])}
                    collapsed={new Set(arrangement?.collapsed ?? [])}
                    onOpenTabs={openTabs}
                  />
                ) : (
                  <Canvas
                    connection={connection}
                    workspace={workspace}
                    workspaces={workspaces}
                    tools={tools}
                    focusing={focusing}
                    newPanel={newPanel}
                    onOpenTab={openTab}
                  />
                )}
                <div className="view-tools">
                  <ViewSwitch view={view} onView={shownAsChanged} />
                  <NewPanelButton
                    open={choosing}
                    entries={(at) => newPanel.entries(at, nextPlace())}
                    onOpen={() => setChoosing(true)}
                    onClose={() => setChoosing(false)}
                  />
                </div>
                {newPanel.overlay}
                {view === "canvas" && <div ref={setTools} className="view-tools zoom-corner" />}
              </div>
            ) : splitShown && split ? (
              <div ref={body} className="workspace-body">
                <SplitTiles
                  connection={connection}
                  split={split}
                  kinds={kinds}
                  gap={gap}
                  choices={paneChoices}
                  overlay={newPanel.overlay}
                  onSplit={paneClosed}
                  keys={splitKeys}
                  onFocus={paneFocused}
                  onAlone={alone}
                />
              </div>
            ) : (
              <Tiles connection={connection} tabs={tabs} kinds={kinds} onChange={change} />
            )}
          </div>
        </KeepPreview>
      </OpenBeside>
    </Here>
  )
}

const TABS = "tabs"

type TabStripProps = {
  connection: Connection
  tabs: TabState
  kinds: Kinds
  stripes: ReadonlyMap<string, string>
  sorting: ReturnType<typeof useSortable>
  together: ReadonlySet<string> | null
  splittable: boolean
  onChange: (tabs: TabState) => void
  onOpen: (panel: string) => void
  onClose: (panel: string) => void
  onSplit: (shown: boolean) => void
  onBack: (() => void) | null
}

function TabStrip({
  connection,
  tabs,
  kinds,
  stripes,
  sorting,
  together,
  splittable,
  onChange,
  onOpen,
  onClose,
  onSplit,
  onBack,
}: TabStripProps) {
  const abouts = useAtomValue(aboutAtom)
  const viewing = together === null && tabs.active !== null && tiled(tabs).cells.length === 1 ? tabs.active : null
  const selected = (panel: string) =>
    together === null ? tabs.active === panel || (tabs.active !== null && tabs.tiling !== "one") : together.has(panel)
  return (
    <div className="tabs">
      <div className="tab-list" role="tablist" aria-label="Workspace tabs" {...sorting.zone(TABS, "x")}>
        <Tab selected={tabs.active === null} onSelect={() => onChange({ ...tabs, active: null })}>
          Overview
        </Tab>
        {tabs.open.map((panel) => (
          <Tab
            key={panel}
            selected={selected(panel)}
            current={tabs.active === panel}
            onSelect={() => onOpen(panel)}
            onClose={() => onClose(panel)}
            panel={panel}
            stripe={stripes.get(panel)}
            name={panelTitle(kinds.get(panel) ?? "", abouts.get(panel))}
            sort={sorting.item(panel)}
          >
            <PanelDot panel={panel} kind={kinds.get(panel) ?? ""} />
            <TabName kinds={kinds} panel={panel} />
            <Edited panel={panel} />
            <BranchChip connection={connection} panel={panel} kind={kinds.get(panel) ?? ""} />
            <ThreadChip panel={panel} />
          </Tab>
        ))}
      </div>
      {viewing && <PanelTools kinds={kinds} connection={connection} panel={viewing} />}
      {onBack && (
        <button type="button" className="btn sm ghost back-to-split" onClick={onBack}>
          Back to split
        </button>
      )}
      {(tabs.open.length > 1 || together !== null) && (
        <TilingMenu
          tabs={tabs}
          splitShown={together !== null}
          splittable={splittable}
          onChange={onChange}
          onSplit={onSplit}
        />
      )}
    </div>
  )
}

function ViewSwitch({ view, onView }: { view: Shown; onView: (view: Shown) => void }) {
  return (
    <fieldset className="view-switch" aria-label="Show as">
      <button
        type="button"
        aria-pressed={view === "canvas"}
        title="⌘-drag empty canvas to group panels"
        onClick={() => onView("canvas")}
      >
        Canvas
      </button>
      <button type="button" aria-pressed={view === "lst"} onClick={() => onView("lst")}>
        List
      </button>
    </fieldset>
  )
}

type TabProps = {
  selected: boolean
  current?: boolean
  onSelect: () => void
  onClose?: () => void
  panel?: string
  stripe?: string
  name?: string
  sort?: ReturnType<ReturnType<typeof useSortable>["item"]>
  children: ReactNode
}

function Tab({ selected, current = selected, onSelect, onClose, panel, stripe, name, sort, children }: TabProps) {
  return (
    <span
      className="tab"
      data-tab={panel}
      data-selected={selected || undefined}
      data-current={current || undefined}
      data-grouped={stripe === undefined ? undefined : true}
      style={stripe ? ({ "--gc": `var(--${stripe})` } as CSSProperties) : undefined}
    >
      <button type="button" role="tab" aria-selected={current} className="tab-name" onClick={onSelect} {...sort}>
        {children}
      </button>
      {onClose && (
        <button
          type="button"
          className="tab-close"
          aria-label={name === undefined ? "Close tab" : `Close ${name}'s tab`}
          title="Close tab"
          onClick={onClose}
        >
          ×
        </button>
      )}
    </span>
  )
}

type TilingMenuProps = {
  tabs: TabState
  splitShown: boolean
  splittable: boolean
  onChange: (tabs: TabState) => void
  onSplit: (shown: boolean) => void
}

function TilingMenu({ tabs, splitShown, splittable, onChange, onSplit }: TilingMenuProps) {
  const [open, setOpen] = useState(false)
  const setDialog = useAtomSet(settingsDialogAtom)

  const pick = (tiling: TabState["tiling"]) => {
    setOpen(false)
    if (splitShown) onSplit(false)
    onChange({ ...tabs, tiling, active: tabs.active ?? tabs.open[0] ?? null })
  }

  return (
    <span className="option tiling">
      <button
        type="button"
        className="btn ghost sm"
        data-menu-trigger="tiling"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        Tile tabs <span aria-hidden="true">▾</span>
      </button>
      {open && (
        <MenuBox
          label="Tile tabs"
          className="option-menu below"
          placed={{ inline: {} }}
          keeps='[data-menu-trigger="tiling"]'
          onClose={() => setOpen(false)}
        >
          {TILINGS.map(({ tiling, name }) => (
            <button
              key={tiling}
              type="button"
              role="menuitemradio"
              aria-checked={!splitShown && tabs.tiling === tiling}
              className="option-choice"
              onClick={() => pick(tiling)}
            >
              <span className="option-name">{name}</span>
            </button>
          ))}
          {splittable && (
            <button
              type="button"
              role="menuitemradio"
              aria-checked={splitShown}
              className="option-choice"
              onClick={() => {
                setOpen(false)
                onSplit(true)
              }}
            >
              <span className="option-name">Split</span>
            </button>
          )}
          <hr className="text-menu-line" />
          <button
            type="button"
            role="menuitem"
            className="option-choice"
            onClick={() => {
              setOpen(false)
              setDialog({ tab: WORKSPACE })
            }}
          >
            <span className="option-name">Tab layout…</span>
          </button>
        </MenuBox>
      )}
    </span>
  )
}

type TilesProps = {
  connection: Connection
  tabs: TabState
  kinds: Kinds
  onChange: (tabs: TabState) => void
}

function Tiles({ connection, tabs, kinds, onChange }: TilesProps) {
  const { gap, share } = useAtomValue(tilingAtom)
  const grid = tiled(tabs, share)
  const holder = useRef<HTMLDivElement>(null)
  const several = grid.cells.length > 1
  const abouts = useAtomValue(aboutAtom)
  const [menu, setMenu] = useState<{ readonly panel: string; readonly at: Point }>()

  const focus = useEffectEvent((event: PointerEvent) => {
    const pane = event.target instanceof Element ? event.target.closest<HTMLElement>(".pane") : null
    const panel = pane?.dataset.panel
    if (panel && panel !== tabs.active) onChange({ ...tabs, active: panel })
  })

  const titled = useEffectEvent((event: MouseEvent) => {
    const pane = event.target instanceof Element ? event.target.closest(".pane > header")?.parentElement : null
    const panel = pane?.dataset.panel
    if (!panel) return
    event.preventDefault()
    setMenu({ panel, at: { x: event.clientX, y: event.clientY } })
  })

  useEffect(() => {
    const held = holder.current
    if (!held) return
    held.addEventListener("pointerdown", focus, true)
    held.addEventListener("contextmenu", titled)
    return () => {
      held.removeEventListener("pointerdown", focus, true)
      held.removeEventListener("contextmenu", titled)
    }
  }, [])

  return (
    <div
      ref={holder}
      className={several ? "tiles" : "tiles one"}
      style={{
        gridTemplateColumns: grid.columns,
        gridTemplateRows: grid.rows,
        ...(several ? { gap, padding: gap } : {}),
      }}
    >
      {grid.cells.map((cell) => {
        const focused = cell.panel === tabs.active
        const title = panelTitle(kinds.get(cell.panel) ?? "", abouts.get(cell.panel))
        return (
          <section
            key={cell.panel}
            className={several && focused ? "pane focused" : "pane"}
            aria-label={title}
            data-panel={cell.panel}
            style={{ gridColumn: cell.column, gridRow: cell.row }}
          >
            {several && (
              <header>
                <span className="grow">
                  <PanelDot panel={cell.panel} kind={kinds.get(cell.panel) ?? ""} />
                  <TabName kinds={kinds} panel={cell.panel} />
                  <BranchChip connection={connection} panel={cell.panel} kind={kinds.get(cell.panel) ?? ""} />
                  <ThreadChip panel={cell.panel} />
                  <TextSizeChip panel={cell.panel} />
                </span>
                <PanelTools kinds={kinds} connection={connection} panel={cell.panel} />
                <button
                  type="button"
                  className="btn sm ghost hover-only"
                  aria-label={`Show ${title} alone`}
                  onClick={() => onChange(only(tabs, cell.panel))}
                >
                  Show alone
                </button>
                <button
                  type="button"
                  className="tp-close hover-only"
                  aria-label={`Close ${title}'s tab`}
                  title="Close tab"
                  onClick={() => onChange(closed(tabs, cell.panel))}
                >
                  ×
                </button>
              </header>
            )}
            <div className="pane-body">
              <PanelBody kinds={kinds} connection={connection} panel={cell.panel} focused={focused} />
            </div>
          </section>
        )
      })}
      {menu && (
        <PaneMenu
          connection={connection}
          panel={menu.panel}
          kind={kinds.get(menu.panel) ?? ""}
          at={menu.at}
          before={[]}
          onClose={() => setMenu(undefined)}
        />
      )}
    </div>
  )
}
