import type { Action, BoardCard, Filter, ListEntry, Tone } from "../generated/mozaic_ui.ts"

export type Narrowing = { readonly text: string; readonly tag: string | null }

export type Narrowable = { readonly said: readonly string[]; readonly tags: readonly string[] }

export const EVERYTHING: Narrowing = { text: "", tag: null }

export const ofEntry = (entry: ListEntry): Narrowable => ({
  said: [entry.row.label, entry.row.detail ?? ""],
  tags: entry.tags,
})

export const ofCard = (card: BoardCard): Narrowable => ({
  said: [card.title, card.kind ?? "", ...card.people],
  tags: card.tags,
})

const says = ({ said }: Narrowable, text: string) => {
  const wanted = text.trim().toLowerCase()
  return wanted === "" || said.some((each) => each.toLowerCase().includes(wanted))
}

export const kept =
  ({ text, tag }: Narrowing) =>
  (shown: Narrowable) =>
    says(shown, text) && (tag === null || shown.tags.includes(tag))

export type Counted = {
  readonly label: string
  readonly tag: string | null
  readonly count: number
  readonly tone: Tone | null
  readonly sends: Action | null
}

export const counted = (filter: Filter, shown: readonly Narrowable[], text: string): readonly Counted[] => {
  const said = shown.filter((each) => says(each, text))
  const all: readonly Counted[] =
    filter.current === null ? [{ label: "All", tag: null, count: said.length, tone: null, sends: null }] : []
  return [
    ...all,
    ...filter.chips.map(({ label, tag, tone, sends }) => ({
      label,
      tag,
      count: sends === null ? said.filter((each) => each.tags.includes(tag)).length : 0,
      tone,
      sends,
    })),
  ]
}

export const offersChoice = (chips: readonly Counted[]) => chips.length > 1

const NOTHING_COUNTED: Counted = { label: "All", tag: null, count: 0, tone: null, sends: null }

export const chosenChip = (chips: readonly Counted[], { tag }: Narrowing, current: string | null): Counted =>
  (current === null
    ? (chips.find((chip) => chip.sends === null && chip.tag === tag) ?? chips.find((chip) => chip.tag === null))
    : chips.find((chip) => chip.label === current)) ?? NOTHING_COUNTED

export const summed = ({ label, count, sends }: Counted) => (sends === null ? `${label} ${count}` : label)

export const chipChoices = (chips: readonly Counted[]) =>
  chips.map((chip) => ({
    value: chip.label,
    name: summed(chip),
    description: null,
    group: chip.sends === null ? null : "",
  }))

export const narrowedTo = (narrowing: Narrowing, tag: string | null): Narrowing => ({ ...narrowing, tag })
