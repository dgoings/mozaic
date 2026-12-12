import { useAtomValue } from "@effect/atom-react"
import { type CSSProperties, type ReactNode, useEffect, useEffectEvent, useRef, useState } from "react"
import type { Group, Workspace } from "../generated/mozaic_workspace.ts"
import { groupColorsAtom, swatchesAtom, workspaceColorsAtom } from "./atoms.ts"
import { BranchChip } from "./BranchChip.tsx"
import { clearOf, frameOf, type Point, type Rect, under } from "./canvas.ts"
import type { Connection } from "./connection.ts"
import { GroupMenu, GroupName, UnlinkMenu } from "./GroupFrame.tsx"
import { keepScroll } from "./keptScroll.ts"
import { PanelDot } from "./PanelDot.tsx"
import { Problem } from "./Problem.tsx"
import {
  collapseGroup,
  colorGroup,
  joinGroup,
  leaveGroup,
  place,
  renameGroup,
  unlinkGroup,
  useLaying,
} from "./panels.ts"
import { listKey } from "./panelsKept.ts"
import { Edited, panelType, TypeTag } from "./panelTypes.tsx"
import { ThreadChip } from "./Threads.tsx"

const ROW = "application/x-mozaic-panel"

type Menu =
  | { readonly kind: "group"; readonly at: Point; readonly group: Group }
  | { readonly kind: "panel"; readonly at: Point; readonly panel: string; readonly group: Group }

type Props = {
  connection: Connection
  workspace: Workspace
  rects: ReadonlyMap<string, Rect>
  collapsed: ReadonlySet<string>
  onOpenTabs: (panels: readonly string[]) => void
}

export function ListView({ connection, workspace, rects, collapsed, onOpenTabs }: Props) {
  const laying = useLaying(connection)
  const swatches = useAtomValue(swatchesAtom)
  const ownColor = useAtomValue(workspaceColorsAtom).get(workspace.workspace) ?? ""
  const groupColors = useAtomValue(groupColorsAtom(workspace.workspace))
  const id = workspace.workspace
  const holder = useRef<HTMLDivElement>(null)
  const [menu, setMenu] = useState<Menu>()
  const [renaming, setRenaming] = useState<string>()
  const [problem, setProblem] = useState<string>()
  const kinds = new Map(workspace.panels.map((panel) => [panel.panel, panel.kind]))
  const grouped = new Set(workspace.groups.flatMap((group) => group.panels))
  const loose = workspace.panels.map((panel) => panel.panel).filter((panel) => !grouped.has(panel))
  const groupOf = (panel: string) => workspace.groups.find((group) => group.panels.includes(panel))

  useEffect(() => (holder.current ? keepScroll(listKey(id), "list", holder.current) : undefined), [id])

  const failed = (error: unknown) => setProblem(error instanceof Error ? error.message : String(error))

  const regroup = (panel: string, into: Group | undefined) => {
    const from = groupOf(panel)
    if (from?.group === into?.group) return
    const rect = rects.get(panel)
    const others = [...rects].filter(([each]) => each !== panel).map(([, each]) => each)
    const frame = into && frameOf(into.panels.flatMap((member) => rects.get(member) ?? []))
    const moved = into ? joinGroup(connection, id, into.group, [panel]) : leaveGroup(connection, id, panel)
    const spot = rect && (frame ? under(frame, rect) : clearOf(others, rect))
    moved.then(() => spot && place(laying, id, panel, spot)).catch(failed)
  }

  const renamed = (group: Group, name: string | null) => {
    setRenaming(undefined)
    if (name !== null && name.trim() !== "" && name.trim() !== group.name) {
      renameGroup(connection, id, group.group, name).catch(failed)
    }
  }

  const chose = (action: () => void) => () => {
    setMenu(undefined)
    action()
  }

  const pointed = (event: MouseEvent) => {
    const box = holder.current?.getBoundingClientRect()
    return {
      x: event.clientX - (box?.left ?? 0),
      y: event.clientY - (box?.top ?? 0) + (holder.current?.scrollTop ?? 0),
    }
  }

  const onMenu = useEffectEvent((event: MouseEvent) => {
    if (!(event.target instanceof Element)) return
    const at = pointed(event)
    const head = event.target.closest<HTMLElement>(".list-group > header")?.dataset.group
    const group = workspace.groups.find((each) => each.group === head)
    const row = event.target.closest<HTMLElement>(".list-row")?.dataset.panel
    const holding = row === undefined ? undefined : groupOf(row)
    if (group) setMenu({ kind: "group", at, group })
    else if (row && holding) setMenu({ kind: "panel", at, panel: row, group: holding })
    else return
    event.preventDefault()
  })

  const onDoubleClick = useEffectEvent((event: MouseEvent) => {
    if (!(event.target instanceof Element) || event.target.closest("input")) return
    const head = event.target.closest<HTMLElement>(".list-group > header")?.dataset.group
    const group = workspace.groups.find((each) => each.group === head)
    if (!group) return
    if (event.target.closest(".list-group-name")) setRenaming(group.group)
    else onOpenTabs(group.panels)
  })

  const onAway = useEffectEvent((event: PointerEvent) => {
    if (event.target instanceof Element && !event.target.closest(".canvas-menu")) setMenu(undefined)
  })

  useEffect(() => {
    const held = holder.current
    if (!held) return
    held.addEventListener("contextmenu", onMenu)
    held.addEventListener("dblclick", onDoubleClick)
    held.addEventListener("pointerdown", onAway)
    return () => {
      held.removeEventListener("contextmenu", onMenu)
      held.removeEventListener("dblclick", onDoubleClick)
      held.removeEventListener("pointerdown", onAway)
    }
  }, [])

  const rows = (panels: readonly string[]) =>
    panels.map((panel) => (
      <Row
        key={panel}
        connection={connection}
        panel={panel}
        kind={kinds.get(panel) ?? ""}
        onOpen={() => onOpenTabs([panel])}
      />
    ))

  return (
    <div ref={holder} className="list-view">
      {problem && <Problem text={problem} />}
      {workspace.groups.map((group) => (
        <Section key={group.group} color={groupColors.get(group.group)} onDropped={(panel) => regroup(panel, group)}>
          <header data-group={group.group}>
            {renaming === group.group ? (
              <GroupName name={group.name} onDone={(name) => renamed(group, name)} />
            ) : (
              <b className="list-group-name" title="Double-click to rename">
                {group.name}
              </b>
            )}
            <span className="list-count">{group.panels.length}</span>
          </header>
          {rows(group.panels)}
        </Section>
      ))}
      <Section onDropped={(panel) => regroup(panel, undefined)}>
        <header>
          <b>Not in a group</b>
          <span className="list-count">{loose.length}</span>
        </header>
        {loose.length > 0 ? rows(loose) : <p className="hint list-drop">Drag a panel here.</p>}
      </Section>
      <p className="hint">
        Double-click a row to open it as a tab, or a group's header to open all its panels. Drag rows between groups to
        regroup.
      </p>
      {menu?.kind === "group" && (
        <GroupMenu
          at={menu.at}
          group={menu.group}
          collapsed={collapsed.has(menu.group.group)}
          color={groupColors.get(menu.group.group) ?? ""}
          swatches={swatches}
          avoiding={ownColor}
          onRename={chose(() => setRenaming(menu.group.group))}
          onToggle={chose(() =>
            collapseGroup(laying, id, menu.group.group, !collapsed.has(menu.group.group)).catch(failed),
          )}
          onColor={(color) => chose(() => colorGroup(connection, id, menu.group.group, color).catch(failed))()}
          onUnlink={chose(() => unlinkGroup(connection, id, menu.group.group).catch(failed))}
          onClose={() => setMenu(undefined)}
        />
      )}
      {menu?.kind === "panel" && (
        <UnlinkMenu
          at={menu.at}
          group={menu.group}
          onUnlink={chose(() => leaveGroup(connection, id, menu.panel).catch(failed))}
          onClose={() => setMenu(undefined)}
        />
      )}
    </div>
  )
}

type RowProps = { connection: Connection; panel: string; kind: string; onOpen: () => void }

function Row({ connection, panel, kind, onOpen }: RowProps) {
  const type = panelType(kind)
  return (
    <button
      type="button"
      className="list-row"
      data-panel={panel}
      draggable
      onDragStart={(event) => {
        event.dataTransfer.setData(ROW, panel)
        event.dataTransfer.effectAllowed = "move"
      }}
      onDoubleClick={onOpen}
      onKeyDown={(event) => {
        if (event.key === "Enter") onOpen()
      }}
    >
      <span className="list-mark">
        <PanelDot kind={kind} panel={panel} />
      </span>
      <TypeTag kind={kind} />
      <span className="list-name">
        <type.Name panel={panel} kind={kind} />
      </span>
      <Edited panel={panel} />
      <BranchChip connection={connection} panel={panel} kind={kind} />
      <ThreadChip panel={panel} />
    </button>
  )
}

type SectionProps = { color?: string; onDropped: (panel: string) => void; children: ReactNode }

function Section({ color, onDropped, children }: SectionProps) {
  const zone = useRef<HTMLElement>(null)
  const dropped = useEffectEvent(onDropped)

  useEffect(() => {
    const held = zone.current
    if (!held) return
    const carrying = (event: DragEvent) => event.dataTransfer?.types.includes(ROW) ?? false
    const over = (event: DragEvent) => {
      if (!carrying(event)) return
      event.preventDefault()
      held.classList.add("over")
    }
    const left = (event: DragEvent) => {
      if (!(event.relatedTarget instanceof Node && held.contains(event.relatedTarget))) held.classList.remove("over")
    }
    const drop = (event: DragEvent) => {
      held.classList.remove("over")
      const panel = event.dataTransfer?.getData(ROW)
      if (!panel) return
      event.preventDefault()
      dropped(panel)
    }
    held.addEventListener("dragover", over)
    held.addEventListener("dragleave", left)
    held.addEventListener("drop", drop)
    return () => {
      held.removeEventListener("dragover", over)
      held.removeEventListener("dragleave", left)
      held.removeEventListener("drop", drop)
    }
  }, [])

  const style = color ? ({ "--gc": `var(--${color})` } as CSSProperties) : undefined
  return (
    <section ref={zone} className={color ? "list-group" : "list-group loose"} style={style}>
      {children}
    </section>
  )
}
