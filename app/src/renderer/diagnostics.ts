import type { Mark, Tone } from "../generated/mozaic_ui.ts"

export type Gutter = "bad" | "warn"

export type Glyph = { readonly tone: Gutter; readonly message: string }

export type Counts = { readonly errors: number; readonly warnings: number }

const gutterTone = (tone: Tone): Gutter | null => (tone === "bad" || tone === "warn" ? tone : null)

export const countsOf = (marks: readonly Mark[]): Counts => ({
  errors: marks.filter(({ tone }) => tone === "bad").length,
  warnings: marks.filter(({ tone }) => tone === "warn").length,
})

export const countsLabel = ({ errors, warnings }: Counts): string =>
  [
    errors > 0 ? `${errors} ${errors === 1 ? "error" : "errors"}` : null,
    warnings > 0 ? `${warnings} ${warnings === 1 ? "warning" : "warnings"}` : null,
  ]
    .filter(Boolean)
    .join(", ")

export const glyphsByLine = (marks: readonly Mark[]): ReadonlyMap<number, Glyph> => {
  const lines = new Map<number, Glyph>()
  for (const { line, tone, message } of marks) {
    const shown = gutterTone(tone)
    if (shown === null) continue
    const before = lines.get(line)
    if (before === undefined || (before.tone === "warn" && shown === "bad")) lines.set(line, { tone: shown, message })
  }
  return lines
}
