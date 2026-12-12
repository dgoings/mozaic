import { useAtomValue } from "@effect/atom-react"
import { type CSSProperties, useState } from "react"
import type { Action, Asked, ListEntry, Listing } from "../generated/mozaic_ui.ts"
import { frontAtom, listed, openedAtom, placedItemsAtom, workspaceColorsAtom, workspacesAtom } from "./atoms.ts"
import { badgesOf } from "./Badges.tsx"
import { type Choice, ChoiceMenu } from "./ChoiceMenu.tsx"
import type { Point } from "./canvas.ts"
import type { Connection } from "./connection.ts"
import { useEntries } from "./entries.ts"
import { byGroup, byWorkspace, showingInFront, toneRank } from "./grouping.ts"
import { useHeld } from "./held.ts"
import { ROW } from "./hosts.ts"
import { ItemSegment, ItemView } from "./ItemSegment.tsx"
import { NamedIcon } from "./icons.tsx"
import { NameField } from "./NameField.tsx"
import { PanelChip } from "./PanelChip.tsx"
import { itemsIn, merged } from "./places.ts"
import { RunMark } from "./RunMark.tsx"
import { requested } from "./requests.ts"
import { placedBefore, useSortable } from "./sortable.ts"
import { useHere } from "./useHere.ts"

type Props = {
  connection: Connection
  stream: string
  pkg: string
  listing: Listing
  keep?: (entry: ListEntry) => boolean
  onAct: (action: Action) => void
  onProblem: (problem: string) => void
}

type Menu = { readonly at: Point; readonly label: string; readonly choices: readonly Choice[] }

type Editing = { readonly asked: Asked; readonly initial: string; readonly renaming: boolean }

type NavProps = Omit<Props, "listing"> & { entry: ListEntry; sort: ReturnType<ReturnType<typeof useSortable>["item"]> }

function NavRow({ connection, stream, pkg, entry, sort, onAct, onProblem }: NavProps) {
  const [editing, setEditing] = useState<Editing | null>(null)
  const [menu, setMenu] = useState<Menu>()
  const offered = useAtomValue(placedItemsAtom)
  const workspaces = listed(useHeld(useAtomValue(workspacesAtom)))
  const here = useHere(workspaces.find((each) => each.workspace === entry.workspace))
  const colors = useAtomValue(workspaceColorsAtom)
  const color = entry.color ?? (entry.workspace ? colors.get(entry.workspace) : undefined)
  const { run, answer } = useEntries({
    connection,
    stream,
    pkg,
    onProblem,
    onAsk: (asked) => setEditing({ asked, initial: "", renaming: false }),
  })
  const rename = () => {
    if (entry.rename) setEditing({ asked: entry.rename, initial: entry.row.label, renaming: true })
  }
  const finish = (text: string) => {
    setEditing(null)
    if (!editing) return
    const { asked, renaming } = editing
    if (!renaming) return answer(asked, text)
    requested({ connection, stream }, asked.request, merged(asked.payload, asked.field, text)).then((problem) => {
      if (problem) onProblem(problem)
    })
  }

  if (editing) {
    return (
      <NameField
        initial={editing.initial}
        placeholder={editing.asked.placeholder}
        onDone={finish}
        onCancel={() => setEditing(null)}
      />
    )
  }
  const choices: Choice[] = [
    ...(entry.rename ? [{ label: "Rename", run: rename }] : []),
    ...entry.menu.map((each) => ({ label: each.label, run: () => run(each) })),
  ]
  const described = entry.row.detail !== null || entry.badges.length > 0
  const said =
    described && entry.open ? [entry.open.label, ...entry.badges.map(({ text }) => text)].join(", ") : undefined
  return (
    <div
      className={entry.actions.length > 0 ? "flow-row with-actions" : "flow-row"}
      data-edge={entry.edge ?? undefined}
    >
      <button
        type="button"
        className={described ? "flow described" : "flow"}
        aria-label={said}
        aria-description={said === undefined ? undefined : (entry.row.detail ?? undefined)}
        aria-current={entry.current}
        style={color ? ({ "--c": `var(--${color})` } as CSSProperties) : undefined}
        onClick={() => entry.open && onAct(entry.open)}
        onContextMenu={(event) => {
          if (choices.length === 0) return
          event.preventDefault()
          setMenu({ at: { x: event.clientX, y: event.clientY }, label: entry.row.label, choices })
        }}
        onDoubleClick={(event) => {
          if (event.target instanceof Element && event.target.closest(".name")) rename()
        }}
        {...sort}
      >
        {entry.icon !== null ? (
          <span className="glyph" aria-hidden="true">
            <NamedIcon name={entry.icon} title={entry.row.label} />
          </span>
        ) : (
          entry.glyph && (
            <span className="glyph" aria-hidden="true">
              {entry.glyph}
            </span>
          )
        )}
        {described ? (
          <span className="flow-text">
            <span className="flow-name">
              <span className="name" title={entry.row.label}>
                {entry.row.label}
              </span>
              {badgesOf(entry.badges)}
            </span>
            {entry.row.detail && (
              <span className="hint" title={entry.row.detail}>
                {entry.row.detail}
              </span>
            )}
          </span>
        ) : (
          <span className="name" title={entry.row.label}>
            {entry.row.label}
          </span>
        )}
      </button>
      {entry.actions.length > 0 && (
        <span className="flow-actions">
          {entry.actions.map((action) => (
            <button
              key={action.label}
              type="button"
              className="btn sm"
              aria-label={`${action.label}: ${entry.row.label}`}
              onClick={() => onAct(action)}
            >
              {action.label}
            </button>
          ))}
        </span>
      )}
      {entry.workspace && (
        <span className="row-items">
          {itemsIn(offered, ROW).map((placed) => (
            <ItemSegment
              key={`${placed.pkg}/${placed.query}`}
              connection={connection}
              stream={placed.stream}
              args={here}
              placed={placed}
              lead={false}
              compact
              onProblem={onProblem}
            />
          ))}
        </span>
      )}
      {menu && <ChoiceMenu {...menu} onClose={() => setMenu(undefined)} />}
    </div>
  )
}

type EntryProps = Omit<Props, "listing"> & { entry: ListEntry }

function EntryRow({
  connection,
  stream,
  pkg,
  entry: { row, actions, icon, controls, badges, edge, mark },
  onAct,
  onProblem,
}: EntryProps) {
  return (
    <div className={icon === null ? "listing-row" : "listing-row iconed"} data-edge={edge ?? undefined}>
      {mark !== null ? (
        <RunMark state={mark} said />
      ) : icon === null ? (
        <span className={`dot ${row.tone ?? "idle"}`} aria-hidden="true" />
      ) : (
        <span className="app-icon" aria-hidden="true">
          <NamedIcon name={icon} title={row.label} />
        </span>
      )}
      <span className="listing-title">
        <span className="flow-name">
          <span className="name" title={row.label}>
            {row.label}
          </span>
          {badgesOf(badges)}
        </span>
        {row.detail && (
          <span className="hint" title={row.detail}>
            {row.detail}
          </span>
        )}
        {row.panel && <PanelChip connection={connection} panel={row.panel} onProblem={onProblem} />}
      </span>
      <span className="listing-actions">
        {actions.map((action) => (
          <button
            key={action.label}
            type="button"
            className="btn sm"
            aria-label={`${action.label}: ${row.label}`}
            onClick={() => onAct(action)}
          >
            {action.label}
          </button>
        ))}
        {controls.map((item) => (
          <ItemView
            key={item.detail ?? item.text}
            connection={connection}
            stream={stream}
            pkg={pkg}
            item={item}
            compact
            onProblem={onProblem}
          />
        ))}
      </span>
    </div>
  )
}

const panelOf = ({ row }: ListEntry) => ({ panel: row.panel })

const rowRank = ({ row }: ListEntry) => toneRank(row.tone)

const entryKey = ({ row, actions }: ListEntry) =>
  [row.label, row.panel, ...actions.map(({ request, payload }) => `${request} ${payload}`)].join("\n")

export function ListingView({ connection, stream, pkg, listing, keep, onAct, onProblem }: Props) {
  const keys = listing.entries.flatMap(({ key }) => (key === null ? [] : [key]))
  const sorting = useSortable((key, _zone, before) => {
    if (listing.reorder === null) return
    const order = placedBefore(keys, key, before)
    requested({ connection, stream }, listing.reorder, JSON.stringify({ order })).then((problem) => {
      if (problem) onProblem(problem)
    })
  })
  const workspaces = listed(useHeld(useAtomValue(workspacesAtom)))
  const opened = useHeld(useAtomValue(openedAtom))
  const current = opened && "value" in opened ? opened.value : null
  const front = useAtomValue(frontAtom)
  const inFront = (entry: ListEntry) => listing.foldInFront && showingInFront(entry.row.panel, front)
  const visible = keep ? listing.entries.filter(keep) : listing.entries
  const shown = visible.filter((entry) => !inFront(entry))
  const showing = visible.filter(inFront)
  const rows = (entries: readonly ListEntry[]) =>
    entries.map((entry) =>
      entry.open ? (
        <NavRow
          key={entry.key ?? entryKey(entry)}
          connection={connection}
          stream={stream}
          pkg={pkg}
          entry={entry}
          sort={sorting.item(entry.key ?? "")}
          onAct={onAct}
          onProblem={onProblem}
        />
      ) : (
        <EntryRow
          key={entryKey(entry)}
          connection={connection}
          stream={stream}
          pkg={pkg}
          entry={entry}
          onAct={onAct}
          onProblem={onProblem}
        />
      ),
    )
  return (
    <div
      className={listing.stacked === true ? "listing stacked" : "listing"}
      {...(listing.reorder === null ? {} : sorting.zone(stream))}
    >
      {visible.length === 0 && listing.empty && <p className="hint">{listing.empty}</p>}
      {listing.grouping === "byGroup"
        ? byGroup(shown, (entry) => entry.group).map(({ group, items }) => (
            <div key={group ?? ""} className="listing-group">
              {group !== null && (
                <span className="listing-head group-head">
                  <b>{group}</b>
                  <span className="hint">{items.length}</span>
                </span>
              )}
              {rows(items)}
            </div>
          ))
        : listing.grouping === "byWorkspace"
          ? byWorkspace(shown, panelOf, workspaces, current, rowRank).map(({ workspace, items }) => (
              <div key={workspace?.workspace ?? "elsewhere"} className="listing-group">
                <span className="listing-head">
                  {workspace ? (
                    <>
                      <span className="glyph">{workspace.glyph}</span> <b>{workspace.name}</b>
                    </>
                  ) : (
                    <b>No workspace</b>
                  )}
                  <span className="hint">{items.length}</span>
                </span>
                {rows(items)}
              </div>
            ))
          : rows(shown)}
      {showing.length > 0 && (
        <div className="listing-group in-front">
          <span className="listing-head">
            <b>Already showing in front of you</b>
            <span className="hint">{showing.length}</span>
          </span>
          {rows(showing)}
        </div>
      )}
    </div>
  )
}
