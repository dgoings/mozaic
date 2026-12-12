export type SegmentOption = { value: string; name: string }

type Props = {
  label: string
  options: readonly SegmentOption[]
  current: string
  onChoose: (value: string) => void
}

export function SegmentedChoice({ label, options, current, onChoose }: Props) {
  return (
    <fieldset className="view-switch" aria-label={label}>
      {options.map(({ value, name }) => (
        <button key={value} type="button" title={name} aria-pressed={value === current} onClick={() => onChoose(value)}>
          {name}
        </button>
      ))}
    </fieldset>
  )
}
