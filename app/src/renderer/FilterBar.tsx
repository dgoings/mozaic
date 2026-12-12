import { useAtomValue } from "@effect/atom-react"
import type { Action, Filter } from "../generated/mozaic_ui.ts"
import { filterStyleAtom } from "./atoms.ts"
import { Dropdown } from "./Dropdown.tsx"
import { type Counted, chipChoices, chosenChip, type Narrowing, narrowedTo, offersChoice, summed } from "./filtering.ts"

type Props = {
  filter: Filter
  chips: readonly Counted[]
  narrowing: Narrowing
  onNarrow: (narrowing: Narrowing) => void
  onSend: (action: Action) => unknown
}

export function FilterBar({ filter, chips, narrowing, onNarrow, onSend }: Props) {
  const style = useAtomValue(filterStyleAtom)
  const search = (
    <input
      type="search"
      className="kit-search"
      placeholder={filter.placeholder}
      aria-label={filter.placeholder}
      value={narrowing.text}
      onChange={(event) => onNarrow({ ...narrowing, text: event.target.value })}
      onKeyDown={(event) => {
        if (event.key !== "Escape" || narrowing.text === "") return
        event.stopPropagation()
        onNarrow({ ...narrowing, text: "" })
      }}
    />
  )
  const chosen = chosenChip(chips, narrowing, filter.current)
  const choose = (label: string) => {
    const picked = chips.find((chip) => chip.label === label)
    if (picked?.sends) onSend(picked.sends)
    else if (picked) onNarrow(narrowedTo(narrowing, picked.tag))
  }
  if (style === "dropdown")
    return (
      <div className="kit-filter">
        {offersChoice(chips) && (
          <Dropdown
            label="Show"
            name={`Show: ${summed(chosen)}`}
            current={chosen.label}
            choices={chipChoices(chips)}
            className="btn sm kit-filter-pick"
            onChoose={choose}
          >
            Show: {summed(chosen)}
          </Dropdown>
        )}
        {search}
      </div>
    )
  return (
    <div className="kit-filter">
      {search}
      <fieldset className="filter-chips" aria-label="Show">
        {chips.map((chip) => (
          <button
            key={chip.label}
            type="button"
            className={chip.tone !== null && chip.count > 0 ? `filter-chip ${chip.tone}` : "filter-chip"}
            aria-pressed={chosen.label === chip.label}
            onClick={() => choose(chip.label)}
          >
            {chip.label} {chip.sends === null && <b>{chip.count}</b>}
          </button>
        ))}
      </fieldset>
    </div>
  )
}
