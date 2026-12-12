import { useAtomValue } from "@effect/atom-react"
import { type ReactNode, type RefObject, useEffect, useEffectEvent, useRef, useState } from "react"
import type { TabSplit } from "../generated/mozaic_ui.ts"
import { aboutAtom } from "./atoms.ts"
import { BranchChip } from "./BranchChip.tsx"
import { MenuChoices } from "./ChoiceMenu.tsx"
import type { Point } from "./canvas.ts"
import type { Connection } from "./connection.ts"
import type { Anchor } from "./fitted.ts"
import { NamedIcon } from "./icons.tsx"
import { MenuBox } from "./MenuBox.tsx"
import { PanelDot } from "./PanelDot.tsx"
import { type Kinds, PanelBody, PanelTools, PaneMenu, TabName } from "./PaneParts.tsx"
import { panelTitle } from "./panelTypes.tsx"
import { type Preview, SplitDividers } from "./SplitDividers.tsx"
import { withKeys } from "./shortcutKeys.ts"
import { type Axis, cells, closePane, placed, splitPane, TRACKS } from "./split.ts"
import { TextSizeChip } from "./TextSizeChip.tsx"
import { ThreadChip } from "./Threads.tsx"
import type { MenuAction, MenuRule } from "./textMenu.ts"

export type PaneChoices = (at: number, from: Point) => readonly (MenuAction | MenuRule)[]

type Props = {
  connection: Connection
  split: TabSplit
  kinds: Kinds
  gap: number
  choices: PaneChoices
  overlay: ReactNode
  keys: Readonly<Record<string, string>>
  onSplit: (split: TabSplit) => void
  onFocus: (at: number) => void
  onAlone: (panel: string) => void
}

const AXES: readonly {
  readonly axis: Axis
  readonly name: string
  readonly icon: string
  readonly command: string
}[] = [
  { axis: "right", name: "Split right", icon: "split-right", command: "split-right" },
  { axis: "down", name: "Split down", icon: "split-down", command: "split-down" },
]

export function SplitTiles({
  connection,
  split,
  kinds,
  gap,
  choices,
  overlay,
  keys,
  onSplit,
  onFocus,
  onAlone,
}: Props) {
  const holder = useRef<HTMLDivElement>(null)
  const abouts = useAtomValue(aboutAtom)
  const [menu, setMenu] = useState<{ readonly panel: string; readonly at: Point }>()
  const [preview, setPreview] = useState<Preview>()
  const several = split.panes.length > 1
  const shown = preview?.split ?? split

  const focus = useEffectEvent((event: PointerEvent) => {
    const pane = event.target instanceof Element ? event.target.closest<HTMLElement>(".pane") : null
    const at = Number(pane?.dataset.pane ?? Number.NaN)
    if (Number.isInteger(at)) onFocus(at)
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

  const close = (at: number) => {
    const next = closePane(split, at)
    if (next) onSplit(next)
  }

  const splitChoices = (panel: string): readonly MenuAction[] => {
    const at = placed(split, panel)
    if (at === undefined) return []
    return AXES.flatMap(({ axis, name, command }) => {
      const next = splitPane(split, at, axis)
      return next ? [{ label: withKeys(name, keys[command]), run: () => onSplit(next) }] : []
    })
  }

  return (
    <div
      ref={holder}
      className="tiles split-tiles"
      style={{ gridTemplateColumns: TRACKS, gridTemplateRows: TRACKS, gap, padding: gap }}
    >
      {cells(shown).map(({ pane, at, column, row }) => {
        const focused = at === split.focus
        const style = { gridColumn: column, gridRow: row }
        const className = focused ? "pane focused" : "pane"
        if (pane.panel === null)
          return (
            <section key={`empty:${at}`} className={`${className} empty-pane`} data-pane={at} style={style}>
              <AddToPane from={holder} choices={(from) => choices(at, from)} />
              {several && (
                <button
                  type="button"
                  className="tp-close empty-pane-close"
                  aria-label="Close this empty pane"
                  title="Close pane"
                  onClick={() => close(at)}
                >
                  ×
                </button>
              )}
            </section>
          )
        const panel = pane.panel
        const title = panelTitle(kinds.get(panel) ?? "", abouts.get(panel))
        return (
          <section key={panel} className={className} aria-label={title} data-pane={at} data-panel={panel} style={style}>
            <header>
              <span className="grow">
                <PanelDot panel={panel} kind={kinds.get(panel) ?? ""} />
                <TabName kinds={kinds} panel={panel} />
                <BranchChip connection={connection} panel={panel} kind={kinds.get(panel) ?? ""} />
                <ThreadChip panel={panel} />
                <TextSizeChip panel={panel} />
              </span>
              <PanelTools kinds={kinds} connection={connection} panel={panel} />
              {AXES.map(({ axis, name, icon, command }) => {
                const next = splitPane(split, at, axis)
                const named = withKeys(name, keys[command])
                return (
                  <button
                    key={axis}
                    type="button"
                    className="tp-close hover-only split-pane"
                    aria-label={`${name} of ${title}`}
                    title={next ? named : `${name}: this pane is too small`}
                    disabled={!next}
                    onClick={() => next && onSplit(next)}
                  >
                    <NamedIcon name={icon} title={named} />
                  </button>
                )
              })}
              <button
                type="button"
                className="btn sm ghost hover-only show-alone"
                aria-label={`Show ${title} alone`}
                title={withKeys("Show alone", keys["split-alone"])}
                onClick={() => onAlone(panel)}
              >
                Show alone
              </button>
              {several && (
                <button
                  type="button"
                  className="tp-close hover-only"
                  aria-label={`Close ${title}'s pane`}
                  title="Close pane"
                  onClick={() => close(at)}
                >
                  ×
                </button>
              )}
            </header>
            <div className="pane-body">
              <PanelBody kinds={kinds} connection={connection} panel={panel} focused={focused} />
            </div>
          </section>
        )
      })}
      <SplitDividers
        split={split}
        preview={preview}
        holder={holder}
        gap={gap}
        onPreview={setPreview}
        onCommit={onSplit}
      />
      {overlay}
      {menu && (
        <PaneMenu
          connection={connection}
          panel={menu.panel}
          kind={kinds.get(menu.panel) ?? ""}
          at={menu.at}
          before={splitChoices(menu.panel)}
          onClose={() => setMenu(undefined)}
        />
      )}
    </div>
  )
}

const BUTTON = "add-to-pane"

type AddProps = {
  from: RefObject<HTMLDivElement | null>
  choices: (from: Point) => readonly (MenuAction | MenuRule)[]
}

type Opened = { readonly anchor: Anchor; readonly at: Point }

function AddToPane({ from, choices }: AddProps) {
  const button = useRef<HTMLButtonElement>(null)
  const [opened, setOpened] = useState<Opened>()

  const open = () => {
    const box = button.current?.getBoundingClientRect()
    const outer = from.current?.getBoundingClientRect()
    if (!box || !outer) return
    setOpened({
      anchor: { left: box.left, top: box.top, bottom: box.bottom },
      at: { x: box.left - outer.left, y: box.bottom - outer.top },
    })
  }

  return (
    <>
      <button
        ref={button}
        type="button"
        className={`new-panel-button ${BUTTON}`}
        aria-haspopup="menu"
        aria-expanded={opened !== undefined}
        onClick={opened ? () => setOpened(undefined) : open}
      >
        <NamedIcon name="add" title="Add a panel" />
        Add a panel
      </button>
      {opened && (
        <MenuBox
          label="Add a panel"
          className="option-menu floating-menu"
          placed={{ below: opened.anchor }}
          keeps={`.${BUTTON}`}
          focused
          onClose={() => setOpened(undefined)}
        >
          <MenuChoices choices={choices(opened.at)} onChosen={() => setOpened(undefined)} />
        </MenuBox>
      )}
    </>
  )
}
