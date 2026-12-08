import { Schema } from "effect"
import { Roles, Theme } from "../generated/mozaic_ui.ts"
import type { OfferedContribution } from "../generated/mozaic_window.ts"

export type ThemeChoice = { readonly theme: string; readonly light: string; readonly dark: string }

const SYSTEM = "system"

const decodeTheme = Schema.decodeUnknownSync(Theme)

const ROLES = Object.keys(Roles.fields)

const cssName = (field: string) => `--${field.replace(/[A-Z]/g, (letter) => `-${letter.toLowerCase()}`)}`

export const offeredThemes = (offered: readonly OfferedContribution[]): readonly Theme[] =>
  offered.flatMap((contribution) => {
    try {
      return [decodeTheme(JSON.parse(contribution.table))]
    } catch {
      return []
    }
  })

export const chosenTheme = (themes: readonly Theme[], choice: ThemeChoice, dark: boolean): Theme | undefined => {
  const wanted = choice.theme === SYSTEM ? (dark ? choice.dark : choice.light) : choice.theme
  const appearance = dark ? "dark" : "light"
  return (
    themes.find((theme) => theme.id === wanted) ?? themes.find((theme) => theme.appearance === appearance) ?? themes[0]
  )
}

const CHROMES: readonly string[] = ["machined"]

const PLAIN_LENGTH = /^\d+(?:\.\d+)?(?:px|rem|em)$/

const FONT_FAMILY_LIST = /^[\w\s"',.-]{1,200}$/

const FACES = ["ui", "mono", "frame", "readout"] as const

const setOrRemove = (style: CSSStyleDeclaration, name: string, value: string | null | undefined) => {
  if (value == null) style.removeProperty(name)
  else style.setProperty(name, value)
}

export const applyTheme = (root: HTMLElement, theme: Theme) => {
  const { style } = root
  for (const [field, value] of Object.entries(theme.palette)) style.setProperty(cssName(field), value)
  for (const field of ROLES) {
    const value = theme.roles?.[field as keyof typeof Roles.fields]
    if (value == null) style.removeProperty(cssName(field))
    else style.setProperty(cssName(field), value)
  }
  for (const face of FACES) {
    const family = theme.faces?.[face]
    setOrRemove(style, `--font-${face}`, family != null && FONT_FAMILY_LIST.test(family) ? family : null)
  }
  setOrRemove(style, "--corner-max", theme.corners != null && PLAIN_LENGTH.test(theme.corners) ? theme.corners : null)
  style.setProperty("--term-bg", theme.terminal.background)
  style.colorScheme = theme.appearance
  root.dataset.theme = theme.id
  root.dataset.appearance = theme.appearance
  if (theme.chrome != null && CHROMES.includes(theme.chrome)) root.dataset.chrome = theme.chrome
  else delete root.dataset.chrome
}
