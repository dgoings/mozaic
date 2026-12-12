import { useAtomValue } from "@effect/atom-react"
import { useState } from "react"
import type { Asked, Entry, Item } from "../generated/mozaic_ui.ts"
import { itemAtom, shownWhileAtom } from "./atoms.ts"
import type { Connection } from "./connection.ts"
import { useEntries } from "./entries.ts"
import { useHeld } from "./held.ts"
import { home } from "./home.ts"
import { NameField } from "./NameField.tsx"
import { NestedMenu } from "./NestedMenu.tsx"
import { isNested } from "./nested.ts"
import { foldingOf } from "./options.ts"
import { tilde } from "./output.ts"
import type { Placed } from "./places.ts"
import { entriesAnswered, failure } from "./requests.ts"
import { type Choice, Segment } from "./Segment.tsx"

type ViewProps = {
  readonly connection: Connection
  readonly stream: string
  readonly pkg: string
  readonly item: Item
  readonly lead?: boolean
  readonly compact?: boolean
  readonly onProblem: (problem: string) => void
}

export function ItemView({ connection, stream, pkg, item, lead = false, compact = false, onProblem }: ViewProps) {
  const [more, setMore] = useState<readonly Entry[]>([])
  const [asking, setAsking] = useState<Asked | null>(null)
  const { run, answer } = useEntries({ connection, stream, pkg, onProblem, onAsk: setAsking })
  const asked = item.more ? `${pkg}/${item.more}` : null

  const load = () => {
    if (asked === null) return
    entriesAnswered({ connection, stream }, asked).then(setMore, (error: unknown) => onProblem(failure(error)))
  }

  const choices: readonly Choice[] = [...item.menu, ...more].map((entry) => ({
    label: entry.label,
    description: entry.description,
    current: entry.current,
    ...foldingOf(entry),
    run: () => run(entry),
  }))
  if (isNested(item)) return <NestedMenu item={item} run={run} />
  return (
    <>
      {lead && <span className="prompt-sep">›</span>}
      {asking ? (
        <NameField
          initial=""
          placeholder={asking.placeholder}
          className="setting-field short"
          asking
          onDone={(text) => {
            setAsking(null)
            answer(asking, text)
          }}
          onCancel={() => setAsking(null)}
        />
      ) : (
        <Segment
          text={tilde(item.text, home)}
          detail={compact ? null : item.detail}
          title={compact ? (item.detail ?? item.text) : item.text}
          name={compact ? (item.detail ?? undefined) : undefined}
          tone={item.tone}
          choices={choices}
          onOpen={asked === null ? undefined : load}
        />
      )}
    </>
  )
}

type ItemProps = {
  readonly connection: Connection
  readonly stream: string
  readonly args?: string
  readonly placed: Placed
  readonly lead: boolean
  readonly compact?: boolean
  readonly onProblem: (problem: string) => void
}

const listed = (answered: Item | readonly Item[] | null): readonly Item[] =>
  answered === null ? [] : "text" in answered ? [answered] : answered

export function ItemSegment({ connection, stream, args = "{}", placed, lead, compact = false, onProblem }: ItemProps) {
  const held = useHeld(useAtomValue(itemAtom(`${placed.pkg}/${placed.query}`, stream, args)))
  const shown = useAtomValue(shownWhileAtom(placed.pkg))(placed.shownWhile)
  const items = shown && held && "value" in held ? listed(held.value) : []
  return items.map((item, at) => (
    <ItemView
      key={`${item.text}${item.detail ?? ""}`}
      connection={connection}
      stream={stream}
      pkg={placed.pkg}
      item={item}
      lead={lead && at === 0}
      compact={compact}
      onProblem={onProblem}
    />
  ))
}
