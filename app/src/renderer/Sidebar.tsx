import { useAtomSet, useAtomValue } from "@effect/atom-react"
import {
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
  type RefObject,
  useEffect,
  useId,
  useRef,
  useState,
} from "react"
import type { Arrangement, Item } from "../generated/mozaic_ui.ts"
import type { OfferedSection } from "../generated/mozaic_window.ts"
import {
  appKey,
  CLOSES_ON_ESCAPE,
  closedApp,
  type DockingSide,
  dockKey,
  type Opens,
  PALETTE,
  type Side,
  storedApps,
  WELCOME,
  WELCOME_TITLE,
  WHATS_NEW,
  WHATS_NEW_TITLE,
} from "./apps.ts"
import {
  appWantedAtom,
  badgesAtom,
  chosenAtom,
  dockedPanelsAtom,
  dockHoverAtom,
  layoutAtom,
  listed,
  type OfferedAction,
  offeredSectionsAtom,
  openedAtom,
  POOL,
  railActionsAtom,
  scratchAtom,
  sectionContentAtom,
  sidebarLayoutAtom,
  sidebarStateAtom,
  sidebarWidthsAtom,
  statusesAtom,
  undockedAtom,
  workspacesAtom,
} from "./atoms.ts"
import type { Connection } from "./connection.ts"
import { useDockedItems } from "./docked.tsx"
import { focusFront } from "./focus.ts"
import { useHeld } from "./held.ts"
import { NamedIcon, PutBackIcon } from "./icons.tsx"
import { KitBlocks } from "./KitBlocks.tsx"
import { Problem } from "./Problem.tsx"
import { arrangeSections, dockPanels, useLaying } from "./panels.ts"
import { useForgetDock } from "./Rail.tsx"
import { requested, settingsSaved } from "./requests.ts"
import {
  draggedShare,
  type PaneSide,
  pairShown,
  SHARE_STEP,
  shared,
  splitEnded,
  tabClosed,
  tabPressed,
  tabStripShown,
  titleClicked,
} from "./sidebarLayout.ts"
import { clampedWidth, draggedWidth, SIDEBAR_MAX, SIDEBAR_MIN, SIDEBAR_STEP, withWidth } from "./sidebarWidth.ts"
import { useHere } from "./useHere.ts"
import { WelcomeApp } from "./Welcome.tsx"
import { MarkAllSeen, useNewFeatures, WhatsNewApp } from "./WhatsNew.tsx"

type Shown = {
  readonly title: string
  readonly word?: string
  readonly about?: string
  readonly icon: string
  readonly badge?: number
  readonly status?: Item
  readonly home?: Side
  readonly offRail?: boolean
}

export type RailItem =
  | (Shown & {
      readonly kind: "app"
      readonly draw: (connection: Connection) => ReactNode
      readonly actions?: ReactNode
      readonly opens?: Opens
      readonly docked?: string
    })
  | (Shown & {
      readonly kind: "action"
      readonly run: (connection: Connection) => Promise<string | undefined> | undefined
      readonly pressed?: boolean
    })

export function RailIcon({ item, worded = false }: { item: Shown; worded?: boolean }) {
  const status = item.status?.text ? item.status : undefined
  return (
    <>
      <NamedIcon name={item.icon} title={item.title} />
      {worded && !status && <span className="rail-word">{item.word ?? item.title}</span>}
      {status ? (
        <span className={`rail-status ${status.tone ?? "idle"}`}>{status.text}</span>
      ) : (
        item.badge !== undefined && item.badge > 0 && <span className="rail-badge">{item.badge}</span>
      )}
    </>
  )
}

const act = (connection: Connection, { pkg, action, pressed }: OfferedAction) =>
  action.toggles === null
    ? requested({ connection, stream: pkg }, `${pkg}/${action.request ?? ""}`, action.payload ?? "{}")
    : settingsSaved(connection, pkg, [{ key: [action.toggles], value: JSON.stringify(!pressed) }])

export const useCatalog = () => {
  const offered = useAtomValue(offeredSectionsAtom)
  const actions = useAtomValue(railActionsAtom)
  const setScratch = useAtomSet(scratchAtom)
  const badges = useAtomValue(badgesAtom)
  const statuses = useAtomValue(statusesAtom)
  const fresh = useNewFeatures()
  const docked = useDockedItems()
  return new Map<string, RailItem>([
    [
      WHATS_NEW,
      {
        kind: "app",
        title: WHATS_NEW_TITLE,
        icon: "sparkle",
        badge: fresh,
        draw: () => <WhatsNewApp />,
        actions: <MarkAllSeen />,
      },
    ],
    [
      WELCOME,
      {
        kind: "app",
        title: WELCOME_TITLE,
        icon: "explain",
        draw: (connection) => <WelcomeApp connection={connection} />,
        opens: "panel",
        offRail: true,
      },
    ],
    [
      PALETTE,
      {
        kind: "action",
        title: "Command palette (⌘P)",
        word: "Find ⌘P",
        icon: "bolt",
        run: () => void setScratch((now) => (now === null ? { stage: "picking" } : null)),
      },
    ],
    ...actions.map((offer): readonly [string, RailItem] => [
      `${offer.pkg}/${offer.action.id}`,
      {
        kind: "action",
        title: offer.action.title,
        about: offer.pkg,
        icon: offer.action.icon,
        pressed: offer.pressed,
        home: offer.action.rail ?? undefined,
        run: (connection) => act(connection, offer),
      },
    ]),
    ...offered.map((offer): readonly [string, RailItem] => {
      const count = badges.get(appKey(offer)) ?? 0
      return [
        appKey(offer),
        {
          kind: "app",
          title: offer.title,
          about: offer.pkg,
          badge: count,
          status: statuses.get(appKey(offer)) ?? undefined,
          offRail: statuses.get(appKey(offer)) === null,
          icon: offer.icon,
          draw: (connection) => <Offered connection={connection} offer={offer} />,
          opens: offer.opens,
          home: offer.rail ?? undefined,
        },
      ]
    }),
    ...docked,
  ])
}

export const windowPutBacks = new Set<string>()

export const useUndock = (connection: Connection) => {
  const laying = useLaying(connection)
  const docked = useAtomValue(dockedPanelsAtom)
  const stored = useStoredApps()
  const setUndocked = useAtomSet(undockedAtom)
  const forgetDock = useForgetDock(connection)
  return async (panel: string) => {
    const leaving = docked.find((each) => each.panel === panel)
    if (!leaving) return
    windowPutBacks.add(panel)
    setUndocked(leaving)
    await dockPanels(
      laying,
      docked.filter((each) => each.panel !== panel),
    )
    await arrangeSections(laying, POOL, closedApp(stored, dockKey(panel)))
    await forgetDock(panel)
  }
}

export const useStoredApps = () => {
  const layout = useHeld(useAtomValue(layoutAtom(POOL)))
  const arrangement: Arrangement | undefined = layout && "value" in layout ? layout.value : undefined
  return storedApps(arrangement?.sections)
}

const useHereArgs = (chosen: string | null) => {
  const workspaces = listed(useHeld(useAtomValue(workspacesAtom)))
  const opened = useHeld(useAtomValue(openedAtom))
  const current = opened && "value" in opened ? opened.value : null
  return useHere(
    workspaces.find((each) => each.workspace === current),
    chosen,
  )
}

function Offered({ connection, offer }: { connection: Connection; offer: OfferedSection }) {
  const app = appKey(offer)
  const chosen = useAtomValue(chosenAtom(app))
  const setChosen = useAtomSet(chosenAtom(app))
  const here = useHereArgs(chosen)
  const watched = useHeld(useAtomValue(sectionContentAtom(offer.strm, offer.query, offer.here ? here : "{}")))
  if (watched === undefined) return <p className="hint">Loading…</p>
  if ("unanswered" in watched) return <Problem text={watched.unanswered} />
  return (
    <KitBlocks
      connection={connection}
      stream={offer.strm}
      pkg={offer.pkg}
      blocks={watched.value}
      onChoose={setChosen}
    />
  )
}

type Head = "full" | "fold" | "bare" | "split"

type AppProps = {
  app: string
  head?: Head
  docked?: boolean
  folded?: boolean
  labelledBy?: string
  title: string
  about: string | undefined
  icon: ReactNode
  actions?: ReactNode
  grow?: number
  onClose: () => void
  onFold?: () => void
  children: ReactNode
}

function AppView({
  app,
  head = "full",
  docked = false,
  folded = false,
  labelledBy,
  title,
  about,
  icon,
  actions,
  grow,
  onClose,
  onFold,
  children,
}: AppProps) {
  const heading = useId()
  const body = docked ? children : <div className="app-body">{children}</div>
  return (
    <section
      className={docked ? "app docked" : "app"}
      data-app={app}
      data-about={about}
      data-head={head}
      data-folded={folded || undefined}
      role={head === "bare" ? "tabpanel" : undefined}
      aria-labelledby={labelledBy ?? heading}
      style={grow === undefined ? undefined : { flex: `${grow} 1 0` }}
    >
      {head === "bare" ? (
        actions && <header className="app-head">{actions}</header>
      ) : (
        <header className="app-head">
          <h2 id={heading} className="app-title">
            {head === "fold" ? (
              <button type="button" className="app-fold" aria-expanded={!folded} onClick={onFold}>
                <span className="app-fold-mark" aria-hidden="true" />
                <span className="app-icon" aria-hidden="true">
                  {icon}
                </span>
                <span className="app-name" title={title}>
                  {title}
                </span>
              </button>
            ) : (
              <>
                <span className="app-icon" aria-hidden="true">
                  {icon}
                </span>
                <span className="app-name" title={title}>
                  {title}
                </span>
              </>
            )}
          </h2>
          {actions}
          <button
            type="button"
            className="app-action"
            aria-label={head === "split" ? `End the split, keep ${title} open` : `Close ${title}`}
            onClick={onClose}
          >
            ×
          </button>
        </header>
      )}
      {!folded && body}
    </section>
  )
}

type PutBackProps = { title: string; className: string; onPutBack: () => void }

function PutBackButton({ title, className, onPutBack }: PutBackProps) {
  const label = `Put ${title} back on the canvas`
  return (
    <button type="button" className={`${className} hover-only`} aria-label={label} title={label} onClick={onPutBack}>
      <PutBackIcon />
    </button>
  )
}

type TabsProps = {
  apps: readonly string[]
  catalog: ReturnType<typeof useCatalog>
  upper: string | null
  lower: string | null
  base: string
  onSelect: (app: string, alt: boolean) => void
  onClose: (app: string) => void
  onPutBack: (panel: string) => void
}

const tabId = (base: string, app: string) => `${base}-${app}`

function SidebarTabs({ apps, catalog, upper, lower, base, onSelect, onClose, onPutBack }: TabsProps) {
  const step = (event: KeyboardEvent<HTMLDivElement>) => {
    const at = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0
    const edge = event.key === "Home" ? 0 : event.key === "End" ? apps.length - 1 : undefined
    const now = apps.indexOf(upper ?? "")
    const next = edge ?? (at === 0 ? undefined : (now + at + apps.length) % apps.length)
    const app = next === undefined ? undefined : apps[next]
    if (app === undefined) return
    event.preventDefault()
    onSelect(app, false)
    document.getElementById(tabId(base, app))?.focus()
  }
  return (
    <div className="tabs sidebar-tabs" role="tablist" aria-label="Open apps" onKeyDown={step}>
      {apps.map((app) => {
        const known = catalog.get(app)
        if (known?.kind !== "app") return null
        const selected = app === upper
        return (
          <span
            key={app}
            className="tab"
            data-tab={app}
            data-current={selected || undefined}
            data-selected={selected || app === lower || undefined}
          >
            <button
              type="button"
              id={tabId(base, app)}
              role="tab"
              aria-selected={selected}
              tabIndex={selected ? 0 : -1}
              className="tab-name"
              title={known.title}
              onClick={(event: MouseEvent) => onSelect(app, event.altKey)}
            >
              <span className="app-icon" aria-hidden="true">
                <RailIcon item={known} />
              </span>
              {known.title}
            </button>
            {known.docked !== undefined && (
              <PutBackButton
                title={known.title}
                className="tab-close"
                onPutBack={() => onPutBack(known.docked ?? "")}
              />
            )}
            <button
              type="button"
              className="tab-close"
              aria-label={`Close ${known.title}`}
              title="Close tab"
              onClick={() => onClose(app)}
            >
              ×
            </button>
          </span>
        )
      })}
    </div>
  )
}

type DividerProps = { holder: RefObject<HTMLDivElement | null>; share: number; onShare: (share: number) => void }

function SplitDivider({ holder, share, onShare }: DividerProps) {
  const [dragging, setDragging] = useState(false)
  return (
    // biome-ignore lint/a11y/useSemanticElements: a horizontal splitter has no native element
    <div
      className="sidebar-divider"
      role="separator"
      aria-orientation="horizontal"
      aria-label="Resize the split"
      aria-valuenow={Math.round(share * 100)}
      aria-valuemin={0}
      aria-valuemax={100}
      tabIndex={0}
      data-dragging={dragging || undefined}
      onPointerDown={(event) => {
        if (event.button !== 0) return
        event.preventDefault()
        const divider = event.currentTarget
        divider.setPointerCapture(event.pointerId)
        setDragging(true)
        const move = (moved: PointerEvent) => {
          const box = holder.current?.getBoundingClientRect()
          if (box) onShare(draggedShare(box.top, box.height, moved.clientY))
        }
        const end = () => {
          divider.removeEventListener("pointermove", move)
          divider.removeEventListener("pointerup", end)
          divider.removeEventListener("pointercancel", end)
          setDragging(false)
        }
        divider.addEventListener("pointermove", move)
        divider.addEventListener("pointerup", end)
        divider.addEventListener("pointercancel", end)
      }}
      onDoubleClick={() => onShare(0.5)}
      onKeyDown={(event) => {
        if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return
        event.preventDefault()
        onShare(share + (event.key === "ArrowDown" ? SHARE_STEP : -SHARE_STEP))
      }}
    />
  )
}

type SidebarProps = { connection: Connection; side: Side; apps: readonly string[] }

export function Sidebar({ connection, side, apps }: SidebarProps) {
  const laying = useLaying(connection)
  const catalog = useCatalog()
  const stored = useStoredApps()
  const wanted = useAtomValue(appWantedAtom)
  const hovered = useAtomValue(dockHoverAtom) === side
  const setWanted = useAtomSet(appWantedAtom)
  const layout = useAtomValue(sidebarLayoutAtom)
  const state = useAtomValue(sidebarStateAtom)
  const setState = useAtomSet(sidebarStateAtom)
  const pane: PaneSide = side === "left" ? "left" : "right"
  const { upper, lower } = pairShown(state[pane], apps)
  const holder = useRef<HTMLElement>(null)
  const panes = useRef<HTMLDivElement>(null)
  const base = useId()
  const [problem, setProblem] = useState<string>()
  const rendered = layout === "tabs" ? [upper, lower].filter((app) => app !== null) : apps
  const shown = rendered.join(" ")

  useEffect(() => {
    if (wanted === null || !shown.split(" ").includes(wanted)) return
    const app = [...(holder.current?.querySelectorAll<HTMLElement>("[data-app]") ?? [])].find(
      (each) => each.dataset.app === wanted,
    )
    app?.scrollIntoView({ block: "start", behavior: "smooth" })
    if (app) {
      app.tabIndex = -1
      app.focus({ preventScroll: true })
    }
    setWanted(null)
  }, [wanted, shown, setWanted])

  const undock = useUndock(connection)
  const fail = (error: unknown) => setProblem(error instanceof Error ? error.message : String(error))

  const putBack = (panel: string) => {
    setProblem(undefined)
    undock(panel).catch(fail)
  }

  const close = (app: string) => {
    setProblem(undefined)
    setState(tabClosed(state, pane, apps, app))
    arrangeSections(laying, POOL, closedApp(stored, app)).catch((error: unknown) =>
      setProblem(error instanceof Error ? error.message : String(error)),
    )
  }

  const draw = (app: string, head: Head, extra: Partial<AppProps> = {}) => {
    const known = catalog.get(app)
    if (known?.kind !== "app") return null
    const docked = known.docked
    return (
      <AppView
        key={app}
        app={app}
        head={head}
        docked={docked !== undefined}
        title={known.title}
        about={known.about}
        icon={<RailIcon item={known} />}
        actions={
          docked === undefined ? (
            known.actions
          ) : head === "bare" ? undefined : (
            <PutBackButton title={known.title} className="tp-close" onPutBack={() => putBack(docked)} />
          )
        }
        onClose={() => close(app)}
        {...extra}
      >
        {known.draw(connection)}
      </AppView>
    )
  }

  const share = state[pane].share
  const stripped = tabStripShown(layout, apps)
  const tabbed = (
    <>
      {stripped && (
        <SidebarTabs
          apps={apps}
          catalog={catalog}
          upper={upper}
          lower={lower}
          base={base}
          onSelect={(app, alt) => setState(tabPressed(state, pane, apps, app, alt))}
          onClose={close}
          onPutBack={putBack}
        />
      )}
      <div className="sidebar-panes" ref={panes}>
        {upper !== null &&
          draw(upper, stripped ? "bare" : "full", {
            labelledBy: stripped ? tabId(base, upper) : undefined,
            grow: lower === null ? 1 : share,
          })}
        {lower !== null && upper !== null && (
          <>
            <SplitDivider holder={panes} share={share} onShare={(next) => setState(shared(state, pane, next))} />
            {draw(lower, "split", { grow: 1 - share, onClose: () => setState(splitEnded(state, pane)) })}
          </>
        )}
      </div>
    </>
  )

  return (
    <div className={`sidebar-frame ${side}`} data-docking={hovered ? "" : undefined}>
      <aside
        ref={holder}
        className={`sidebar ${side}`}
        data-layout={layout}
        data-zone={side}
        data-axis="y"
        aria-label={side === "left" ? "Left sidebar" : "Right sidebar"}
        onKeyDown={(event) => {
          if (event.key !== "Escape" || event.defaultPrevented) return
          event.preventDefault()
          const held =
            event.target instanceof Element ? event.target.closest<HTMLElement>("[data-app]")?.dataset.app : null
          if (held && CLOSES_ON_ESCAPE.has(held)) close(held)
          focusFront()
        }}
      >
        {layout === "tabs"
          ? tabbed
          : apps.map((app) =>
              layout === "folding"
                ? draw(app, "fold", {
                    folded: state.folded.includes(app),
                    onFold: () => setState(titleClicked(state, app)),
                  })
                : draw(app, "full"),
            )}
        {problem && <Problem text={problem} />}
      </aside>
      {side !== "top" && <SidebarEdge side={side} holder={holder} />}
    </div>
  )
}

type EdgeProps = { side: DockingSide; holder: RefObject<HTMLElement | null> }

function SidebarEdge({ side, holder }: EdgeProps) {
  const widths = useAtomValue(sidebarWidthsAtom)
  const setWidths = useAtomSet(sidebarWidthsAtom)
  const [dragging, setDragging] = useState(false)
  const shown = () => holder.current?.getBoundingClientRect().width ?? SIDEBAR_MIN
  const resize = (width: number | undefined) =>
    setWidths(withWidth(widths, side, width === undefined ? undefined : clampedWidth(width, window.innerWidth)))
  const grow = side === "right" ? "ArrowLeft" : "ArrowRight"
  const shrink = side === "right" ? "ArrowRight" : "ArrowLeft"
  return (
    // biome-ignore lint/a11y/useSemanticElements: a vertical splitter has no native element
    <div
      className="sidebar-edge"
      role="separator"
      aria-orientation="vertical"
      aria-label={`Resize the ${side} sidebar`}
      aria-valuenow={widths[side] ?? Math.round(shown())}
      aria-valuemin={SIDEBAR_MIN}
      aria-valuemax={SIDEBAR_MAX}
      tabIndex={0}
      data-dragging={dragging || undefined}
      title="Drag to resize, double-click to reset"
      onPointerDown={(event) => {
        if (event.button !== 0) return
        event.preventDefault()
        const edge = event.currentTarget
        const start = shown()
        const from = event.clientX
        edge.setPointerCapture(event.pointerId)
        setDragging(true)
        const move = (moved: PointerEvent) => resize(draggedWidth(side, start, from, moved.clientX))
        const end = () => {
          edge.removeEventListener("pointermove", move)
          edge.removeEventListener("pointerup", end)
          edge.removeEventListener("pointercancel", end)
          setDragging(false)
        }
        edge.addEventListener("pointermove", move)
        edge.addEventListener("pointerup", end)
        edge.addEventListener("pointercancel", end)
      }}
      onDoubleClick={() => resize(undefined)}
      onKeyDown={(event) => {
        if (event.key !== grow && event.key !== shrink) return
        event.preventDefault()
        resize(shown() + (event.key === grow ? SIDEBAR_STEP : -SIDEBAR_STEP))
      }}
    />
  )
}
