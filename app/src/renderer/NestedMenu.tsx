import { Fragment, useId, useRef, useState } from "react"
import type { Entry, Item, Meter } from "../generated/mozaic_ui.ts"
import { Submenu } from "./ChoiceMenu.tsx"
import { MenuBox } from "./MenuBox.tsx"
import { detailed } from "./meter.ts"
import { opensSection } from "./nested.ts"
import type { MenuAction } from "./textMenu.ts"

type Props = { item: Item; run: (entry: Entry) => void }

function Detail({ meter }: { meter: Meter }) {
  const { used, size, left, tokens, cost, lines } = detailed(meter)
  return (
    <div className="nested-detail">
      <div className="nested-detail-head">
        <span className="option-group">Context</span>
        <span className="nested-detail-value">{left}% left</span>
      </div>
      <div className="nested-context">
        <meter className="context-bar" aria-label="Context used" min={0} max={size} value={used} />
        <span>{tokens}</span>
      </div>
      {cost !== null && (
        <>
          <div className="nested-detail-head">
            <span className="option-group">Cost</span>
            <span className="nested-detail-value">{cost}</span>
          </div>
          {lines.map((line) => (
            <div key={line.label} className="nested-cost-line">
              <span>{line.label}</span>
              <span>{line.cost}</span>
            </div>
          ))}
        </>
      )}
    </div>
  )
}

type EntryProps = { entry: Entry; run: (entry: Entry) => void; onChosen: () => void }

export function NestedEntry({ entry, run, onChosen }: EntryProps) {
  const { does } = entry
  if (does._tag === "heading")
    return (
      <div className="option-group" role="presentation">
        {entry.label}
      </div>
    )
  if (does._tag === "detail") return <Detail meter={does} />
  if (does._tag === "submenu")
    return (
      <Submenu
        label={entry.label}
        value={entry.description}
        heading={null}
        choices={does.value.map(
          (pick): MenuAction => ({
            label: pick.label,
            description: pick.description,
            current: pick.current,
            run: () => run({ ...pick, does: { _tag: "request", ...pick.sent }, fold: null }),
          }),
        )}
        onChosen={onChosen}
      />
    )
  return (
    <button
      type="button"
      role="menuitemradio"
      aria-checked={entry.current}
      className="option-choice"
      onClick={() => {
        onChosen()
        run(entry)
      }}
    >
      <span className="option-name">{entry.label}</span>
      {entry.description && <span className="option-description">{entry.description}</span>}
    </button>
  )
}

export function NestedMenu({ item, run }: Props) {
  const [anchor, setAnchor] = useState<DOMRect | null>(null)
  const trigger = useRef<HTMLButtonElement>(null)
  const id = useId()
  const shut = () => setAnchor(null)
  const said = [item.text, item.detail].filter((part) => part != null).join(", ")

  return (
    <>
      <button
        ref={trigger}
        type="button"
        className="segment nested-trigger"
        aria-haspopup="menu"
        aria-expanded={anchor !== null}
        aria-label={said}
        title={said}
        data-menu-trigger={id}
        onMouseDown={(event) => event.preventDefault()}
        onClick={() => setAnchor(anchor ? null : (trigger.current?.getBoundingClientRect() ?? null))}
      >
        <span className="nested-text">{item.text}</span>
        {item.detail && <span className="nested-detail-text">· {item.detail}</span>}
        <span aria-hidden="true">▾</span>
      </button>
      {anchor && (
        <MenuBox
          label={item.text}
          className="option-menu floating-menu nested-menu"
          placed={{ below: anchor }}
          keeps={`[data-menu-trigger="${CSS.escape(id)}"]`}
          onClose={shut}
        >
          {item.menu.map((entry, at) => (
            <Fragment key={`${entry.does._tag}:${entry.label}`}>
              {opensSection(entry, item.menu[at - 1]) && <hr className="text-menu-line" />}
              <NestedEntry entry={entry} run={run} onChosen={shut} />
            </Fragment>
          ))}
        </MenuBox>
      )}
    </>
  )
}
