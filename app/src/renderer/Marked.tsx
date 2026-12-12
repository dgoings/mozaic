type MarkedProps = { readonly text: string; readonly marks?: readonly number[] | undefined }

type Run = { readonly from: number; readonly text: string; readonly lit: boolean }

export const runsOf = (text: string, marks: readonly number[]): readonly Run[] => {
  const lit = new Set(marks)
  const runs: { from: number; text: string; lit: boolean }[] = []
  ;[...text].forEach((letter, from) => {
    const last = runs[runs.length - 1]
    if (last && last.lit === lit.has(from)) last.text += letter
    else runs.push({ from, text: letter, lit: lit.has(from) })
  })
  return runs
}

export function Marked({ text, marks }: MarkedProps) {
  if (!marks || marks.length === 0) return text
  return runsOf(text, marks).map(({ from, text: run, lit }) =>
    lit ? (
      <mark key={from} className="palette-mark">
        {run}
      </mark>
    ) : (
      <span key={from}>{run}</span>
    ),
  )
}
