import { Schema } from "effect"
import { type CSSProperties, useState } from "react"
import type { Action, Asked, Block, Board, BoardCard, BoardColumn } from "../generated/mozaic_ui.ts"
import { Content } from "../generated/mozaic_ui.ts"
import { badgesOf } from "./Badges.tsx"
import { boardClass, counted, initials, laid, moved, personColor, staysPut } from "./board.ts"
import { type Choice, ChoiceMenu } from "./ChoiceMenu.tsx"
import type { Point } from "./canvas.ts"
import type { Connection } from "./connection.ts"
import { DialogFrame } from "./DialogFrame.tsx"
import { useEntries } from "./entries.ts"
import { ItemView } from "./ItemSegment.tsx"
import { KitBlocks } from "./KitBlocks.tsx"
import { NameField } from "./NameField.tsx"
import { answered, failure, requested } from "./requests.ts"
import { useSortable } from "./sortable.ts"

type Shared = {
  connection: Connection
  stream: string
  pkg: string
  onAct: (action: Action) => void
  onProblem: (problem: string) => void
}

type Props = Shared & { board: Board; keep?: (card: BoardCard) => boolean }

type Menu = { readonly at: Point; readonly label: string; readonly choices: readonly Choice[] }

type Popped = { readonly title: string; readonly blocks: readonly Block[] }

type Sorting = ReturnType<typeof useSortable>

type Sort = ReturnType<Sorting["item"]>

const decodeBlocks = Schema.decodeUnknownSync(Content)

function People({ people }: { people: readonly string[] }) {
  return (
    <span className="board-people">
      {people.map((name) => (
        <span
          key={name}
          className="board-person"
          title={name}
          style={{ "--c": `var(--${personColor(name)})` } as CSSProperties}
        >
          {initials(name)}
        </span>
      ))}
    </span>
  )
}

type CardProps = Shared & { card: BoardCard; compact: boolean; sort?: Sort; onPop: (card: BoardCard) => void }

function CardView({ connection, stream, pkg, card, compact, sort, onAct, onPop, onProblem }: CardProps) {
  const [menu, setMenu] = useState<Menu>()
  const [asking, setAsking] = useState<Asked | null>(null)
  const { run, answer } = useEntries({ connection, stream, pkg, onProblem, onAsk: setAsking })
  const choices: Choice[] = card.menu.map((each) => ({ label: each.label, run: () => run(each) }))
  const said = [card.kind, card.title, ...card.badges.map(({ text }) => text)].filter(Boolean).join(", ")
  const { top, topBadges, metaBadges } = laid(card, compact)
  const { "data-sort": sorted, "data-before": before, ...dragging } = sort ?? {}
  const opened = () => {
    if (card.popup) onPop(card)
    else if (card.open) onAct(card.open)
  }
  return (
    <article
      className={card.current ? "board-card current" : "board-card"}
      style={card.color ? ({ "--c": `var(--${card.color})` } as CSSProperties) : undefined}
      data-sort={sorted}
      data-before={before}
    >
      {asking ? (
        <NameField
          initial=""
          placeholder={asking.placeholder}
          onDone={(text) => {
            setAsking(null)
            answer(asking, text)
          }}
          onCancel={() => setAsking(null)}
        />
      ) : (
        <button
          type="button"
          className="board-card-open"
          aria-label={said}
          aria-current={card.current}
          aria-haspopup={card.popup ? "dialog" : undefined}
          onClick={opened}
          onContextMenu={(event) => {
            if (choices.length === 0) return
            event.preventDefault()
            setMenu({ at: { x: event.clientX, y: event.clientY }, label: card.title, choices })
          }}
          {...dragging}
        >
          {top && (
            <span className="board-card-top">
              <span className="board-card-kind">{card.kind}</span>
              {topBadges.length > 0 && <span className="board-card-badges">{badgesOf(topBadges)}</span>}
              <People people={card.people} />
            </span>
          )}
          <span className="board-card-title" title={compact ? card.title : undefined}>
            {card.title}
          </span>
        </button>
      )}
      {(metaBadges.length > 0 || card.links.length > 0) && (
        <div className="board-card-meta">
          {badgesOf(metaBadges)}
          {card.links.map((link) => (
            <ItemView
              key={`${link.text}/${link.detail}`}
              connection={connection}
              stream={stream}
              pkg={pkg}
              item={link}
              onProblem={onProblem}
            />
          ))}
        </div>
      )}
      {card.actions.length > 0 && (
        <div className="board-card-actions">
          {card.actions.map((action, at) => (
            <button
              key={action.label}
              type="button"
              className={at === 0 ? "btn sm primary" : "btn sm"}
              aria-label={`${action.label}: ${card.title}`}
              onClick={() => onAct(action)}
            >
              {action.label}
            </button>
          ))}
        </div>
      )}
      {menu && <ChoiceMenu {...menu} onClose={() => setMenu(undefined)} />}
    </article>
  )
}

type CellProps = Shared & {
  compact: boolean
  column: BoardColumn
  cards: readonly BoardCard[]
  sorting?: Sorting
  onPop: (card: BoardCard) => void
}

function Cell({ column, cards, sorting, ...shared }: CellProps) {
  return (
    <div className="board-cards" {...sorting?.zone(column.key)}>
      {cards.map((card) => (
        <CardView key={card.key} {...shared} card={card} sort={sorting?.item(card.key)} />
      ))}
      {cards.length === 0 && column.empty && <p className="board-empty">{column.empty}</p>}
    </div>
  )
}

function Head({ column }: { column: BoardColumn }) {
  return (
    <header className="board-column-head">
      <span className="board-column-title">{column.title}</span>
      <span className="board-count">{counted(column)}</span>
    </header>
  )
}

export function BoardView({ board, keep, ...shared }: Props) {
  const { connection, stream, pkg, onProblem } = shared
  const [popped, setPopped] = useState<Popped>()
  const shown = (column: BoardColumn) => (keep ? column.cards.filter(keep) : column.cards)
  const sorting = useSortable((card, column, before) => {
    if (board.move === null) return
    const into = board.columns.find(({ key }) => key === column)
    if (!into || staysPut(into, card, before)) return
    requested({ connection, stream }, board.move, moved(card, column, before)).then((problem) => {
      if (problem) onProblem(problem)
    })
  })
  const dragged = board.move === null ? undefined : sorting
  const pop = (card: BoardCard) => {
    if (!card.popup) return
    answered({ connection, stream }, `${pkg}/${card.popup.request}`, card.popup.payload)
      .then((reply) => setPopped({ title: card.kind ?? card.title, blocks: decodeBlocks(reply) }))
      .catch((error: unknown) => onProblem(failure(error)))
  }
  return (
    <>
      <section className={boardClass(board)} aria-label={board.label}>
        {board.columns.map((column) => (
          <section key={column.key} className="board-column" aria-label={column.title}>
            <Head column={column} />
            <Cell
              {...shared}
              compact={board.compact === true}
              column={column}
              cards={shown(column)}
              sorting={dragged}
              onPop={pop}
            />
          </section>
        ))}
      </section>
      {popped && (
        <DialogFrame title={popped.title} hint="" wide onClose={() => setPopped(undefined)}>
          <KitBlocks connection={connection} stream={stream} pkg={pkg} blocks={popped.blocks} className="offered" />
        </DialogFrame>
      )}
    </>
  )
}
