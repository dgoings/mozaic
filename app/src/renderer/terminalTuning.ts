import { useAtomValue } from "@effect/atom-react"
import { Schema } from "effect"
import { createContext, useMemo } from "react"
import { Chapters, CursorShape, Density, Spacing, type TerminalView } from "../generated/mozaic_ui.ts"
import { settingValuesAtom, shownThemeAtom } from "./atoms.ts"
import { type Metrics, measure } from "./painter.ts"
import { named } from "./settingRows.ts"

const monospace = () => getComputedStyle(document.documentElement).getPropertyValue("--font-mono").trim()

const MONOSPACE = monospace()

export type Tuned = {
  readonly density: Density
  readonly keepOpen: number
  readonly chapters: Chapters
  readonly spacing: Spacing
  readonly cursor: CursorShape
  readonly optionAsMeta: boolean
  readonly family: string
  readonly fontSize: number
  readonly head: string | null
  readonly lead: string | null
  readonly trail: string | null
}

export const TUNED: Tuned = {
  density: "detailed",
  keepOpen: 3,
  chapters: { show: true, breakAfter: 900, open: "latest" },
  spacing: "compact",
  cursor: "block",
  optionAsMeta: false,
  family: MONOSPACE,
  fontSize: 13,
  head: null,
  lead: null,
  trail: null,
}

export const TerminalTuned = createContext(TUNED)

const fontOf = (font: string) => {
  const base = monospace()
  return font.trim() === "" ? base : `${font.trim()}, ${base}`
}

export const useTerminalTuning = (pkg: string, { head, lead, trail, tuning }: TerminalView): Tuned => {
  const values = useAtomValue(settingValuesAtom(pkg))
  useAtomValue(shownThemeAtom)
  return {
    density: named(Density, values, tuning.density, TUNED.density),
    keepOpen: named(Schema.Number, values, tuning.keepOpen, TUNED.keepOpen),
    chapters: named(Chapters, values, tuning.chapters, TUNED.chapters),
    spacing: named(Spacing, values, tuning.spacing, TUNED.spacing),
    cursor: named(CursorShape, values, tuning.cursor, TUNED.cursor),
    optionAsMeta: named(Schema.Boolean, values, tuning.optionAsMeta, TUNED.optionAsMeta),
    family: fontOf(named(Schema.String, values, tuning.font, "")),
    fontSize: named(Schema.Number, values, tuning.fontSize, TUNED.fontSize),
    head,
    lead,
    trail,
  }
}

export const useMetrics = ({ family, fontSize }: Tuned): Metrics =>
  useMemo(() => measure(family, fontSize), [family, fontSize])
