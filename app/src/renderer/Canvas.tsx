import { useAtomSet, useAtomValue } from "@effect/atom-react"
import {
  type MouseEvent,
  type PointerEvent,
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useRef,
  useState,
  useSyncExternalStore,
} from "react"
import { createPortal } from "react-dom"
import type { Group, Workspace } from "../generated/mozaic_workspace.ts"
import { confirmed, savesFirst } from "./alerts.ts"
import { dockKey, type Release, releasedOver } from "./apps.ts"
import {
  aboutAtom,
  dockHoverAtom,
  dockingAtom,
  focusedPanelAtom,
  givenNamesAtom,
  groupColorsAtom,
  layoutAtom,
  offeredPanelsAtom,
  panelSizeAtom,
  placedItemsAtom,
  snapAtom,
  swatchesAtom,
  workspaceColorsAtom,
} from "./atoms.ts"
import { BranchChip } from "./BranchChip.tsx"
import { RightClickBox, Submenu } from "./ChoiceMenu.tsx"
import {
  arranged,
  between,
  type Camera,
  type Change,
  cycled,
  fitAll,
  folded,
  frameOf,
  type Guide,
  grabbed,
  grouped,
  isDirection,
  mostTouched,
  moved,
  nearby,
  nudged,
  OTHER_EDGES,
  type Point,
  panned,
  pulled,
  type Rect,
  readingOrder,
  reshaped,
  resized,
  restored,
  type Snapped,
  type Snapping,
  STARTING_CAMERA,
  sameRect,
  shown,
  shownWith,
  snapped,
  stored,
  stretched,
  TITLE_H,
  toFront,
  touched,
  toWorld,
  transformOf,
  wheelPan,
  wheelZoom,
  whole,
  zoomAround,
} from "./canvas.ts"
import type { Connection } from "./connection.ts"
import { drag, type Pressed } from "./drag.ts"
import { GroupFrame, GroupMenu } from "./GroupFrame.tsx"
import { useHeld } from "./held.ts"
import { SUGGESTIONS } from "./hosts.ts"
import { FitIcon } from "./icons.tsx"
import { PlacedBlocks } from "./KitBlocks.tsx"
import { panelArranged, panelSnapped, useCloses, useMenuCommands } from "./menu.ts"
import { NameField } from "./NameField.tsx"
import type { NewPanelFlow } from "./newPanel.tsx"
import { PanelDot } from "./PanelDot.tsx"
import { PanelMenu } from "./PanelMenu.tsx"
import { Problem } from "./Problem.tsx"
import { Zoom } from "./panel.ts"
import {
  closePanel,
  collapseGroup,
  collapsePanel,
  colorGroup,
  joinGroup,
  leaveGroup,
  makeGroup,
  moveCamera,
  place,
  placeAll,
  renameGroup,
  renamePanel,
  unlinkGroup,
  useLaying,
} from "./panels.ts"
import { Edited, panelTitle, panelType } from "./panelTypes.tsx"
import { itemsIn } from "./places.ts"
import { elsewhere } from "./pool.ts"
import { savedPanel } from "./saving.ts"
import { overAt } from "./sortable.ts"
import { TextSizeChip } from "./TextSizeChip.tsx"
import { ThreadChip } from "./Threads.tsx"
import { useHere } from "./useHere.ts"

const SETTLE_MS = 300
const ZOOM_BY = 1.25
const MIDDLE = 1
const PANEL_MENU_W = 180

type Menu =
  | { readonly kind: "canvas"; readonly at: Point; readonly world: Point }
  | { readonly kind: "group"; readonly at: Point; readonly group: Group }
  | { readonly kind: "panel"; readonly at: Point; readonly panel: string; readonly group: Group | undefined }
const pointer = (event: { readonly clientX: number; readonly clientY: number }) => ({
  x: event.clientX,
  y: event.clientY,
})

const dockingAt = (at: Point, panel: string) => releasedOver(overAt(at.x, at.y, dockKey(panel))).docks

const still = (by: Point) => by.x === 0 && by.y === 0

const HANDLES = "header, .tp-shield, .tp-resize"

const onBackground = (event: { target: EventTarget; currentTarget: EventTarget }) =>
  event.target === event.currentTarget || (event.target instanceof Element && event.target.classList.contains("world"))

type CameraStore = {
  readonly get: () => Camera | undefined
  readonly set: (camera: Camera) => void
  readonly subscribe: (listener: () => void) => () => void
}

const cameraStore = (): CameraStore => {
  let current: Camera | undefined
  const listeners = new Set<() => void>()
  return {
    get: () => current,
    set: (camera) => {
      current = camera
      for (const listener of listeners) listener()
    },
    subscribe: (listener) => {
      listeners.add(listener)
      return () => {
        listeners.delete(listener)
      }
    },
  }
}

export type Focusing = {
  readonly panel: string
  readonly fit?: readonly string[]
  readonly alongside?: readonly string[]
}

type Props = {
  connection: Connection
  workspace: Workspace
  workspaces: readonly Workspace[]
  tools: HTMLElement | null
  focusing: Focusing | undefined
  newPanel: NewPanelFlow
  onOpenTab: (panel: string) => void
}

export function Canvas({ connection, workspace, workspaces, tools, focusing, newPanel, onOpenTab }: Props) {
  const laying = useLaying(connection)
  const swatches = useAtomValue(swatchesAtom)
  const ownColor = useAtomValue(workspaceColorsAtom).get(workspace.workspace) ?? ""
  const groupColors = useAtomValue(groupColorsAtom(workspace.workspace))
  const id = workspace.workspace
  const layout = useHeld(useAtomValue(layoutAtom(id)))
  const arrangement = layout && "value" in layout ? layout.value : undefined
  const [store] = useState(cameraStore)
  const [settled, setSettled] = useState<Camera>()
  const [overrides, setOverrides] = useState<ReadonlyMap<string, Rect>>(new Map())
  const [focused, setFocused] = useState<string>()
  const [raised, setRaised] = useState<readonly string[]>([])
  const [menu, setMenu] = useState<Menu>()
  const [box, setBox] = useState<Rect>()
  const [renaming, setRenaming] = useState<string>()
  const [renamingPanel, setRenamingPanel] = useState<string>()
  const [guides, setGuides] = useState<readonly Guide[]>([])
  const givenNames = useAtomValue(givenNamesAtom)
  const [problem, setProblem] = useState<string>()
  const placedItems = useAtomValue(placedItemsAtom)
  const surface = useRef<HTMLDivElement>(null)
  const world = useRef<HTMLDivElement>(null)
  const frame = useRef(0)
  const settle = useRef<ReturnType<typeof setTimeout>>(undefined)
  const released = useRef(false)
  const only = workspace.panels.length === 1 ? workspace.panels[0]?.panel : undefined
  const kinds = new Map(workspace.panels.map((panel) => [panel.panel, panel.kind]))

  const placed = arranged(
    workspace.panels.map((panel) => panel.panel),
    arrangement?.panels ?? [],
  )
  const rects = new Map([...placed].map(([panel, rect]) => [panel, overrides.get(panel) ?? rect]))
  const collapsed = new Set(arrangement?.collapsed ?? [])
  const shut = new Set(arrangement?.collapsedPanels ?? [])
  const { frames, visible } = grouped(workspace.groups, collapsed, folded(rects, shut))
  const here = useHere(workspace)
  const zoom = settled?.zoom ?? 1

  useLayoutEffect(() => {
    const paint = () => {
      const camera = store.get()
      if (camera && world.current) world.current.style.transform = transformOf(camera)
    }
    paint()
    const stop = store.subscribe(() => {
      cancelAnimationFrame(frame.current)
      frame.current = requestAnimationFrame(paint)
    })
    return () => {
      stop()
      cancelAnimationFrame(frame.current)
    }
  }, [store])

  useLayoutEffect(() => {
    if (layout === undefined || store.get() !== undefined) return
    const start = restored(arrangement?.camera ?? null)
    store.set(start)
    setSettled(start)
  }, [layout, arrangement, store])

  useEffect(() => {
    if (!arrangement) return
    setOverrides((current) => {
      const done = (panel: string, rect: Rect) =>
        arrangement.panels.some((now) => now.panel === panel && sameRect(now, whole(rect)))
      const kept = new Map([...current].filter(([panel, rect]) => !done(panel, rect)))
      return kept.size === current.size ? current : kept
    })
  }, [arrangement])

  useEffect(() => () => clearTimeout(settle.current), [])

  useEffect(() => {
    if (only !== undefined && !released.current) setFocused(only)
  }, [only])

  const setFocusedPanel = useAtomSet(focusedPanelAtom)
  const announce = useEffectEvent((panel: string) => setFocusedPanel(panel))
  useEffect(() => {
    if (focused === undefined) return
    setRaised((order) => toFront(order, [focused]))
    announce(focused)
  }, [focused])

  const failed = (error: unknown) => setProblem(error instanceof Error ? error.message : String(error))

  const current = () => store.get() ?? STARTING_CAMERA

  const look = (next: Camera) => {
    store.set(next)
    clearTimeout(settle.current)
    settle.current = setTimeout(() => {
      setSettled(next)
      moveCamera(laying, id, stored(next)).catch(failed)
    }, SETTLE_MS)
  }

  const pointOf = (x: number, y: number): Point => {
    const box = surface.current?.getBoundingClientRect()
    return { x: x - (box?.left ?? 0), y: y - (box?.top ?? 0) }
  }

  const onScreen = (at: Point): Point => {
    const box = surface.current?.getBoundingClientRect()
    return { x: at.x + (box?.left ?? 0), y: at.y + (box?.top ?? 0) }
  }

  const viewport = () => {
    const box = surface.current?.getBoundingClientRect()
    return { w: box?.width ?? 0, h: box?.height ?? 0 }
  }

  const snappingFor = (panel: string): Snapping | undefined =>
    snap.edges ? { others: nearby(rects, panel, current(), viewport()), gap: snap.gap } : undefined

  const toolsClearance = () => {
    const bar = surface.current?.parentElement?.querySelector(".view-tools:not(.zoom-corner)")
    const top = surface.current?.getBoundingClientRect().top ?? 0
    return bar ? Math.max(0, bar.getBoundingClientRect().bottom - top) : 0
  }

  const show = (panel: string, alongside: readonly string[] = []) => {
    setFocused(panel)
    const folded = workspace.groups.find((group) => collapsed.has(group.group) && group.panels.includes(panel))
    if (folded) collapseGroup(laying, id, folded.group, false).catch(failed)
    const rect = rects.get(panel)
    const from = current()
    const companions = alongside.flatMap((each) => rects.get(each) ?? [])
    const to = rect && shownWith(from, rect, companions, viewport())
    if (to && to !== from) look(to)
  }

  const framing = (panels: readonly string[]) => {
    const frame = frameOf(panels.flatMap((panel) => rects.get(panel) ?? []))
    if (frame) look(fitAll([frame], viewport()))
  }

  const reveal = useEffectEvent((wanted: NonNullable<Props["focusing"]>) => {
    show(wanted.panel, wanted.alongside)
    if (wanted.fit) framing(wanted.fit)
  })
  const [revealing, setRevealing] = useState<Props["focusing"]>()
  const revealable =
    revealing !== undefined &&
    [revealing.panel, ...(revealing.fit ?? []), ...(revealing.alongside ?? [])].every((panel) => rects.has(panel))

  useEffect(() => {
    if (focusing !== undefined) setRevealing(focusing)
  }, [focusing])

  useEffect(() => {
    if (!revealable || revealing === undefined) return
    setRevealing(undefined)
    reveal(revealing)
  }, [revealable, revealing])

  const arrange = (panel: string, next: Rect) => {
    setOverrides((now) => new Map(now).set(panel, next))
    place(laying, id, panel, next).catch(failed)
    const from = current()
    const to = shown(from, next, viewport())
    if (to !== from) look(to)
  }

  useMenuCommands((command) => {
    if (command === "next-panel" || command === "previous-panel") {
      const next = cycled(readingOrder(visible), focused, command === "next-panel" ? 1 : -1)
      if (next !== undefined) show(next)
      return
    }
    const snapping = panelSnapped(command)
    if (snapping !== null && focused !== undefined)
      return arrange(focused, snapped(current(), viewport(), snapping, toolsClearance()))
    const arranging = panelArranged(command)
    const rect = focused === undefined ? undefined : rects.get(focused)
    if (!arranging || focused === undefined || !rect) return
    arrange(focused, (arranging.resize ? stretched : nudged)(rect, arranging.direction))
  })

  const pan = (pressed: Pressed) => {
    const view = surface.current
    if (!view) return
    const from = current()
    view.classList.add("panning")
    drag(
      view,
      pressed,
      (by) => store.set(panned(from, by)),
      (by) => {
        view.classList.remove("panning")
        if (!still(by)) look(panned(from, by))
      },
      {
        escape: false,
        cancel: () => {
          view.classList.remove("panning")
          store.set(from)
        },
      },
    )
  }

  const onWheel = useEffectEvent((event: WheelEvent) => {
    const zooming = event.ctrlKey || event.metaKey
    const over = event.target instanceof Element ? event.target.closest<HTMLElement>(".tp") : null
    if (!zooming && over?.dataset.panel !== undefined && over.dataset.panel === focused) return
    event.preventDefault()
    look(zooming ? wheelZoom(current(), event, pointOf(event.clientX, event.clientY)) : wheelPan(current(), event))
  })

  const onMiddle = useEffectEvent((event: globalThis.PointerEvent) => {
    if (event.button !== MIDDLE) return
    event.preventDefault()
    event.stopPropagation()
    setMenu(undefined)
    pan(event)
  })

  useEffect(() => {
    const view = surface.current
    if (!view) return
    const noAutoscroll = (event: globalThis.MouseEvent) => {
      if (event.button !== MIDDLE) return
      event.preventDefault()
      event.stopPropagation()
    }
    const pin = (event: Event) => {
      const held = event.target
      if (!(held instanceof HTMLElement) || !(held === view || held.matches(".world, .tp, .tp-body"))) return
      held.scrollTop = 0
      held.scrollLeft = 0
    }
    view.addEventListener("scroll", pin, true)
    view.addEventListener("wheel", onWheel, { passive: false })
    view.addEventListener("pointerdown", onMiddle, true)
    view.addEventListener("mousedown", noAutoscroll, true)
    view.addEventListener("auxclick", noAutoscroll, true)
    return () => {
      view.removeEventListener("scroll", pin, true)
      view.removeEventListener("wheel", onWheel)
      view.removeEventListener("pointerdown", onMiddle, true)
      view.removeEventListener("mousedown", noAutoscroll, true)
      view.removeEventListener("auxclick", noAutoscroll, true)
    }
  }, [])

  const gather = (area: Rect) => {
    const hit = touched(area, visible)
    if (hit.length === 0) return
    const into = mostTouched(area, frames)
    if (into) joinGroup(connection, id, into, hit).catch(failed)
    else makeGroup(connection, id, hit).then(setRenaming, failed)
  }

  const select = (pressed: Pressed) => {
    const view = surface.current
    if (!view) return
    const from = pointOf(pressed.clientX, pressed.clientY)
    const to = (by: Point) => ({ x: from.x + by.x, y: from.y + by.y })
    view.classList.add("selecting")
    drag(
      view,
      pressed,
      (by) => setBox(between(from, to(by))),
      (by) => {
        view.classList.remove("selecting")
        setBox(undefined)
        const camera = current()
        if (!still(by)) gather(between(toWorld(camera, from), toWorld(camera, to(by))))
      },
      {
        escape: false,
        cancel: () => {
          view.classList.remove("selecting")
          setBox(undefined)
        },
      },
    )
  }

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 || !onBackground(event)) return
    setMenu(undefined)
    setFocused(undefined)
    released.current = true
    if (event.metaKey) select(event)
    else pan(event)
  }

  const moveGroup = (group: Group, event: PointerEvent<HTMLElement>) => {
    if (event.button !== 0 || !grabbed(event.target, event.currentTarget)) return
    setMenu(undefined)
    setRaised((order) => toFront(order, group.panels))
    const members = new Map(
      group.panels.flatMap((panel) => {
        const rect = rects.get(panel)
        return rect ? [[panel, rect] as const] : []
      }),
    )
    const shifted = (by: Point) => new Map([...members].map(([panel, rect]) => [panel, moved(rect, by, zoom)]))
    drag(
      event.currentTarget,
      event,
      (by) => setOverrides((current) => new Map([...current, ...shifted(by)])),
      (by) => {
        if (!still(by)) placeAll(laying, id, shifted(by)).catch(failed)
      },
      {
        escape: false,
        cancel: () =>
          setOverrides((current) => {
            const rest = new Map(current)
            for (const panel of members.keys()) rest.delete(panel)
            return rest
          }),
      },
    )
  }

  const toggle = (group: Group) => {
    const folding = !collapsed.has(group.group)
    if (folding && focused !== undefined && group.panels.includes(focused)) setFocused(undefined)
    if (!folding) setRaised((order) => toFront(order, group.panels))
    collapseGroup(laying, id, group.group, folding).catch(failed)
  }

  const renamed = (group: Group, name: string | null) => {
    setRenaming(undefined)
    if (name !== null && name.trim() !== "" && name.trim() !== group.name) {
      renameGroup(connection, id, group.group, name).catch(failed)
    }
  }

  const onContextMenu = (event: MouseEvent<HTMLDivElement>) => {
    const at = pointOf(event.clientX, event.clientY)
    const target = event.target instanceof Element ? event.target : null
    const framed = target?.closest<HTMLElement>(".gframe")?.dataset.group
    const group = workspace.groups.find((each) => each.group === framed)
    const titled = target?.closest(".tp > header") ? target.closest<HTMLElement>(".tp")?.dataset.panel : undefined
    const holder = titled === undefined ? undefined : workspace.groups.find((each) => each.panels.includes(titled))
    if (group) setMenu({ kind: "group", at, group })
    else if (titled) setMenu({ kind: "panel", at, panel: titled, group: holder })
    else if (onBackground(event)) setMenu({ kind: "canvas", at, world: toWorld(current(), at) })
    else return
    event.preventDefault()
  }

  const setDocking = useAtomSet(dockingAtom)
  const chose = (action: () => void) => () => {
    setMenu(undefined)
    action()
  }

  const panelSize = useAtomValue(panelSizeAtom)
  const snap = useAtomValue(snapAtom)
  const placeAt = (world: Point) => ({ ...world, ...panelSize })

  const besideButton = (at: Point) => {
    const { w } = viewport()
    return { x: Math.max(8, Math.min(at.x - PANEL_MENU_W, w - PANEL_MENU_W - 8)), y: at.y }
  }

  const fit = () => {
    setMenu(undefined)
    look(
      fitAll(
        [...visible.values(), ...[...frames].filter(([group]) => collapsed.has(group)).map(([, chip]) => chip)],
        viewport(),
      ),
    )
  }

  const zoomBy = (factor: number) => {
    const { w, h } = viewport()
    look(zoomAround(current(), factor, { x: w / 2, y: h / 2 }))
  }

  return (
    <div
      ref={surface}
      className="canvas"
      role="application"
      aria-label={`${workspace.name} canvas`}
      onPointerDown={onPointerDown}
      onContextMenu={onContextMenu}
    >
      <Zoom value={zoom}>
        <div ref={world} className="world">
          {workspace.groups.map((group) => {
            const frame = frames.get(group.group)
            return (
              frame && (
                <GroupFrame
                  key={group.group}
                  group={group}
                  color={groupColors.get(group.group) ?? ""}
                  frame={frame}
                  count={group.panels.filter((panel) => rects.has(panel)).length}
                  collapsed={collapsed.has(group.group)}
                  renaming={renaming === group.group}
                  onToggle={() => toggle(group)}
                  onDrag={(event) => moveGroup(group, event)}
                  onRename={() => setRenaming(group.group)}
                  onRenamed={(name) => renamed(group, name)}
                />
              )
            )
          })}
          {guides.map((guide) => (
            <div
              key={`${guide.axis}${guide.at}`}
              className="snap-guide"
              data-axis={guide.axis}
              style={
                guide.axis === "x"
                  ? { left: guide.at, top: guide.from, height: guide.to - guide.from, width: 1 / zoom }
                  : { top: guide.at, left: guide.from, width: guide.to - guide.from, height: 1 / zoom }
              }
            />
          ))}
          {[...visible].map(([panel, seen]) => (
            <Panel
              key={panel}
              connection={connection}
              stream={panel}
              kind={kinds.get(panel) ?? ""}
              rect={rects.get(panel) ?? seen}
              collapsed={shut.has(panel)}
              layer={raised.indexOf(panel) + 1}
              zoom={zoom}
              focused={panel === focused}
              renaming={panel === renamingPanel}
              onRenamed={(name) => {
                setRenamingPanel(undefined)
                if (name !== undefined) renamePanel(connection, panel, name).catch(failed)
              }}
              onFocus={() => setFocused(panel)}
              snapping={() => snappingFor(panel)}
              onGuides={setGuides}
              onPlacing={(next) => setOverrides((current) => new Map(current).set(panel, next))}
              onAbandoned={() =>
                setOverrides((current) => {
                  if (!current.has(panel)) return current
                  const rest = new Map(current)
                  rest.delete(panel)
                  return rest
                })
              }
              onPlaced={(next) => place(laying, id, panel, next).catch(failed)}
              onDocked={({ side, before }) => {
                setOverrides((current) => {
                  const kept = new Map(current)
                  kept.delete(panel)
                  return kept
                })
                setDocking({ panel, kind: kinds.get(panel) ?? "", side, before })
              }}
              ending={!elsewhere(workspaces, id, panel)}
              onOpenTab={() => onOpenTab(panel)}
              onMenu={(at) => {
                const group = workspace.groups.find((each) => each.panels.includes(panel))
                setMenu({ kind: "panel", at: besideButton(pointOf(at.x, at.y)), panel, group })
              }}
              onClose={(end) => {
                if (panel === focused) setFocused(undefined)
                closePanel(connection, id, panel, end).catch(failed)
              }}
            />
          ))}
        </div>
      </Zoom>
      {itemsIn(placedItems, SUGGESTIONS).map((placed) => (
        <PlacedBlocks
          key={`${placed.pkg}/${placed.query}`}
          connection={connection}
          placed={placed}
          args={here}
          className="place-strip"
        />
      ))}
      {rects.size === 0 && <p className="canvas-hint">Right-click for a new panel</p>}
      {tools &&
        createPortal(
          <ZoomTools
            store={store}
            onOut={() => zoomBy(1 / ZOOM_BY)}
            onIn={() => zoomBy(ZOOM_BY)}
            onActual={() => zoomBy(1 / current().zoom)}
            onFit={fit}
          />,
          tools,
        )}
      {box && <div className="select-box" style={{ left: box.x, top: box.y, width: box.w, height: box.h }} />}
      {menu?.kind === "group" && (
        <GroupMenu
          at={onScreen(menu.at)}
          group={menu.group}
          collapsed={collapsed.has(menu.group.group)}
          color={groupColors.get(menu.group.group) ?? ""}
          swatches={swatches}
          avoiding={ownColor}
          onRename={chose(() => setRenaming(menu.group.group))}
          onToggle={chose(() => toggle(menu.group))}
          onColor={(color) => chose(() => colorGroup(connection, id, menu.group.group, color).catch(failed))()}
          onUnlink={chose(() => unlinkGroup(connection, id, menu.group.group).catch(failed))}
          onClose={() => setMenu(undefined)}
        />
      )}
      {menu?.kind === "panel" && (
        <PanelMenu
          connection={connection}
          panel={menu.panel}
          kind={kinds.get(menu.panel) ?? ""}
          at={onScreen(menu.at)}
          group={menu.group}
          collapsed={shut.has(menu.panel)}
          onOpenTab={chose(() => onOpenTab(menu.panel))}
          onToggle={chose(() => collapsePanel(laying, id, menu.panel, !shut.has(menu.panel)).catch(failed))}
          named={givenNames.has(menu.panel)}
          onRename={chose(() => setRenamingPanel(menu.panel))}
          onForget={chose(() => renamePanel(connection, menu.panel, null).catch(failed))}
          onUnlink={chose(() => leaveGroup(connection, id, menu.panel).catch(failed))}
          onDock={(side) =>
            chose(() => setDocking({ panel: menu.panel, kind: kinds.get(menu.panel) ?? "", side, before: null }))()
          }
          onClose={() => setMenu(undefined)}
        />
      )}
      {menu?.kind === "canvas" && (
        <RightClickBox
          label="Canvas"
          className="option-menu canvas-menu floating-menu"
          placed={{ at: onScreen(menu.at) }}
          onClose={() => setMenu(undefined)}
        >
          <Submenu
            label="New panel"
            choices={newPanel.entries(menu.at, placeAt(menu.world))}
            heading={null}
            onChosen={() => setMenu(undefined)}
          />
          <button
            type="button"
            role="menuitem"
            className="option-choice"
            onClick={() => {
              setMenu(undefined)
              newPanel.include(menu.at, placeAt(menu.world))
            }}
          >
            <span className="option-name">Include panel…</span>
          </button>
          <hr className="text-menu-line" />
          <button type="button" role="menuitem" className="option-choice" onClick={fit}>
            <span className="option-name">Fit all</span>
          </button>
        </RightClickBox>
      )}
      {problem && <Problem text={problem} className="canvas-problem" />}
    </div>
  )
}

type ZoomToolsProps = {
  store: CameraStore
  onOut: () => void
  onIn: () => void
  onActual: () => void
  onFit: () => void
}

function ZoomTools({ store, onOut, onIn, onActual, onFit }: ZoomToolsProps) {
  const camera = useSyncExternalStore(store.subscribe, store.get)
  const percent = Math.round((camera?.zoom ?? 1) * 100)
  return (
    <span className="zoom-tools">
      <button type="button" className="zoom-button" aria-label="Zoom out" title="Zoom out" onClick={onOut}>
        −
      </button>
      <button
        type="button"
        className="zoom-level"
        aria-label={`Zoom ${percent}%, back to 100%`}
        title="Back to 100%"
        onClick={onActual}
      >
        {percent}%
      </button>
      <button type="button" className="zoom-button" aria-label="Zoom in" title="Zoom in" onClick={onIn}>
        +
      </button>
      <button type="button" className="zoom-button" aria-label="Fit all panels" title="Fit all panels" onClick={onFit}>
        <FitIcon />
      </button>
    </span>
  )
}

type PanelProps = {
  connection: Connection
  stream: string
  kind: string
  rect: Rect
  collapsed: boolean
  layer: number
  zoom: number
  focused: boolean
  renaming: boolean
  onRenamed: (name: string | undefined) => void
  onFocus: () => void
  snapping: () => Snapping | undefined
  onGuides: (guides: readonly Guide[]) => void
  onPlacing: (rect: Rect) => void
  onAbandoned: () => void
  onPlaced: (rect: Rect) => void
  onDocked: (docks: NonNullable<Release["docks"]>) => void
  ending: boolean
  onClose: (end: (() => void) | undefined) => void
  onOpenTab: () => void
  onMenu: (at: Point) => void
}

function Panel({
  connection,
  stream,
  kind,
  rect,
  collapsed,
  layer,
  zoom,
  focused,
  renaming,
  onRenamed,
  onFocus,
  snapping,
  onGuides,
  onPlacing,
  onAbandoned,
  onPlaced,
  onDocked,
  ending,
  onClose,
  onOpenTab,
  onMenu,
}: PanelProps) {
  const type = panelType(kind)
  const title = panelTitle(kind, useAtomValue(aboutAtom).get(stream))
  const closing = type.useClosing(stream, kind)
  const frame = useRef<HTMLElement>(null)
  const openTab = useEffectEvent(onOpenTab)
  const offered = useAtomValue(offeredPanelsAtom).get(kind)
  const close = ending ? () => type.end(connection, stream, offered) : undefined
  const asked = async () => {
    if (!ending || closing === null) return onClose(close)
    if (closing === "running") {
      if (await confirmed(`Close ${title}?`, "What's running in it stops.", "Close")) onClose(close)
      return
    }
    const chosen = await savesFirst(title)
    if (chosen === "discard") onClose(close)
    if (chosen === "save" && (await savedPanel(stream))) onClose(close)
  }
  useCloses(() => {
    if (focused) asked()
    return focused
  })

  useEffect(() => {
    const held = frame.current
    if (!held) return
    const keepFocus = (event: globalThis.MouseEvent) => {
      if (event.target instanceof Element && event.target.closest(HANDLES) && !event.target.closest("input")) {
        event.preventDefault()
      }
    }
    const opensTab = (event: globalThis.MouseEvent) => {
      const under = document.elementFromPoint(event.clientX, event.clientY)
      if (under?.closest("header") && !under.closest("button")) openTab()
    }
    held.addEventListener("mousedown", keepFocus)
    held.addEventListener("dblclick", opensTab)
    return () => {
      held.removeEventListener("mousedown", keepFocus)
      held.removeEventListener("dblclick", opensTab)
    }
  }, [])

  const dragging = useRef<(() => void) | undefined>(undefined)

  useEffect(
    () => () => {
      dragging.current?.()
      dragging.current = undefined
    },
    [],
  )

  const setHover = useAtomSet(dockHoverAtom)

  const reshape = (
    event: PointerEvent<HTMLElement>,
    change: (rect: Rect, by: Point, zoom: number) => Rect,
    how: { readonly snaps?: Change; readonly docking?: boolean } = {},
  ) => {
    if (event.button !== 0 || !frame.current || !grabbed(event.target, event.currentTarget)) return
    dragging.current?.()
    const from = rect
    const snaps = how.snaps
    const near = snaps === undefined ? undefined : snapping()
    const shaped = (by: Point, held: { readonly altKey: boolean }): Snapped =>
      snaps === undefined
        ? { rect: change(from, by, zoom), guides: [] }
        : reshaped(from, by, zoom, snaps, held.altKey ? undefined : near)
    const finish = () => {
      dragging.current = undefined
      if (near !== undefined) onGuides([])
      if (how.docking) setHover(null)
    }
    const stop = drag(
      frame.current,
      event,
      (by, moving) => {
        const next = shaped(by, moving)
        onPlacing(next.rect)
        if (near !== undefined) onGuides(next.guides)
        if (how.docking) setHover(dockingAt(pointer(moving), stream)?.side ?? null)
      },
      (by, released) => {
        finish()
        onFocus()
        if (still(by)) return
        const docks = how.docking ? dockingAt(pointer(released), stream) : undefined
        if (docks) onDocked(docks)
        else onPlaced(shaped(by, released).rect)
      },
      {
        escape: near !== undefined || how.docking === true,
        cancel: () => {
          finish()
          onAbandoned()
        },
      },
    )
    dragging.current = () => {
      stop()
      finish()
    }
  }

  return (
    <>
      <section
        ref={frame}
        className={`tp${focused ? " focused" : ""}${collapsed ? " collapsed" : ""}`}
        aria-label={title}
        data-panel={stream}
        style={{ left: rect.x, top: rect.y, width: rect.w, height: collapsed ? TITLE_H : rect.h, zIndex: layer }}
      >
        <header onPointerDown={(event) => reshape(event, moved, { snaps: "move", docking: true })}>
          <span className="grow" title={title}>
            {renaming ? (
              <NameField
                initial={title}
                placeholder="Panel name"
                onDone={onRenamed}
                onCancel={() => onRenamed(undefined)}
              />
            ) : (
              <>
                <PanelDot panel={stream} kind={kind} />
                <type.Name panel={stream} kind={kind} />
                <Edited panel={stream} />
                <BranchChip connection={connection} panel={stream} kind={kind} />
                <ThreadChip panel={stream} />
                <TextSizeChip panel={stream} />
              </>
            )}
          </span>
          {focused && type.Hint && <type.Hint panel={stream} />}
          {type.Tools && !collapsed && <type.Tools connection={connection} panel={stream} kind={kind} />}
          <button
            type="button"
            className="tp-close"
            aria-label={`Actions for ${title}`}
            title="Panel actions"
            aria-haspopup="menu"
            onClick={(event) => {
              const button = event.currentTarget.getBoundingClientRect()
              onMenu({ x: button.right, y: button.bottom + 4 })
            }}
          >
            ⋮
          </button>
          <button
            type="button"
            className="tp-close hover-only"
            aria-label={`Open ${title} as a tab`}
            title="Open as a tab"
            onClick={onOpenTab}
          >
            ⤢
          </button>
          <button
            type="button"
            className="tp-close hover-only"
            aria-label={`Close ${title}`}
            title={ending ? "Close" : "Remove from this workspace"}
            onClick={asked}
          >
            ×
          </button>
        </header>
        {!collapsed && (
          <>
            <div className="tp-body">
              <type.Body connection={connection} panel={stream} kind={kind} focused={focused} />
              {!focused && (
                <div
                  className="tp-shield"
                  onPointerDown={(event) => reshape(event, moved, { snaps: "move", docking: true })}
                />
              )}
            </div>
            <button
              type="button"
              className="tp-resize"
              aria-label={`Resize ${title}`}
              title="Drag, or ⌥⌘⇧ and the arrow keys"
              onPointerDown={(event) => reshape(event, resized, { snaps: "resize" })}
              onKeyDown={(event) => {
                const direction = event.key.replace(/^Arrow/, "").toLowerCase()
                if (!event.key.startsWith("Arrow") || !isDirection(direction)) return
                event.preventDefault()
                onPlaced(stretched(rect, direction))
              }}
            />
          </>
        )}
      </section>
      <div
        className="tp-edges"
        style={{ left: rect.x, top: rect.y, width: rect.w, height: collapsed ? TITLE_H : rect.h, zIndex: layer }}
      >
        {OTHER_EDGES.map((edge) => (
          <div key={edge} className={`tp-edge ${edge}`} onPointerDown={(event) => reshape(event, pulled(edge))} />
        ))}
      </div>
    </>
  )
}
