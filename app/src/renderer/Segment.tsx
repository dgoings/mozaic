import { Dropdown } from "./Dropdown.tsx"
import type { Folding } from "./options.ts"

export type Choice = {
  readonly label: string
  readonly description?: string | null
  readonly current: boolean
  readonly run: () => void
} & Partial<Folding>

type Props = {
  readonly text: string
  readonly detail?: string | null
  readonly title?: string
  readonly name?: string
  readonly tone?: string | null
  readonly choices: readonly Choice[]
  readonly onOpen?: () => void
}

export function Segment({ text, detail, title, name, tone, choices, onOpen }: Props) {
  const className = tone ? `segment ${tone}` : "segment"
  const shown = (
    <>
      {text}
      {detail && <span className="segment-detail">{detail}</span>}
    </>
  )
  if (choices.length === 0 && onOpen === undefined) {
    return (
      <span className={className} title={title}>
        {shown}
      </span>
    )
  }
  return (
    <Dropdown
      label={name ?? text}
      current={String(choices.findIndex((choice) => choice.current))}
      choices={choices.map((choice, index) => ({
        value: String(index),
        name: choice.label,
        description: choice.description ?? null,
        group: choice.group ?? null,
        fold: choice.fold,
      }))}
      className={className}
      title={title}
      name={name}
      onOpen={onOpen}
      onChoose={(value) => choices[Number(value)]?.run()}
    >
      {shown}
    </Dropdown>
  )
}
