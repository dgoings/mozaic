import { describe, expect, it } from "vitest"
import { themeManifests } from "./themeFiles.ts"

type Theme = { id: string; dark: boolean; colors: Record<string, string> }
type Rgb = [number, number, number]

const channel = (value: number) => (value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4)

const parse = (color: string): Rgb => [1, 3, 5].map((at) => Number.parseInt(color.slice(at, at + 2), 16)) as Rgb

const luminance = ([r, g, b]: Rgb) => 0.2126 * channel(r / 255) + 0.7152 * channel(g / 255) + 0.0722 * channel(b / 255)

const contrast = (a: Rgb, b: Rgb) => {
  const [lighter = 0, darker = 0] = [luminance(a), luminance(b)].sort((x, y) => y - x)
  return (lighter + 0.05) / (darker + 0.05)
}

const mix = (first: string, percent: number, second: string): Rgb => {
  const [a, b] = [parse(first), parse(second)]
  return a.map((value, at) => value * (percent / 100) + (b[at] ?? 0) * (1 - percent / 100)) as Rgb
}

const hex = ([r, g, b]: Rgb) => `#${[r, g, b].map((value) => Math.round(value).toString(16).padStart(2, "0")).join("")}`

const themesIn = (toml: string): Theme[] =>
  toml
    .split(/^\[\[theme\]\]$/m)
    .slice(1)
    .map((chunk) => {
      const theme: Theme = { id: "", dark: false, colors: {} }
      let section = ""
      for (const line of chunk.split("\n")) {
        const heading = /^\[([^\]]+)\]/.exec(line)
        if (heading) section = heading[1] ?? ""
        const pair = /^([a-z-]+)\s*=\s*"([^"]*)"/.exec(line)
        if (!pair) continue
        const [, key = "", value = ""] = pair
        if (section === "" && key === "id") theme.id = value
        if (section === "" && key === "appearance") theme.dark = value === "dark"
        if (section === "theme.palette") theme.colors[key] = value
        if (section === "theme.roles") theme.colors[key] = value
        if (section === "theme.terminal" && key === "background") theme.colors["terminal-background"] = value
      }
      return theme
    })
    .filter((theme) => theme.id !== "")

const themes = themeManifests().flatMap(themesIn)

const at = (theme: Theme, name: string) => {
  const value = theme.colors[name]
  if (value === undefined) throw new Error(`${theme.id} has no ${name}`)
  return value
}

const grounds = (theme: Theme) => ({
  bg: parse(at(theme, "bg")),
  surface: parse(at(theme, "surface")),
  sunken: parse(at(theme, "surface-sunken")),
  group: mix(at(theme, "fg"), 4, at(theme, "surface")),
})

const readable = (theme: Theme, label: string, text: Rgb, grounded: Rgb[]) => {
  for (const ground of grounded) {
    expect(contrast(text, ground), `${theme.id} ${label} on ${hex(ground)}`).toBeGreaterThanOrEqual(4.5)
  }
}

describe("the shipped themes' text colors", () => {
  for (const theme of themes) {
    const { bg, surface, sunken, group } = grounds(theme)
    const fg = at(theme, "fg")

    it(`keep muted text and the accent readable in ${theme.id}`, () => {
      readable(theme, "muted", parse(at(theme, "muted")), [bg, surface, sunken, group])
      readable(theme, "accent", parse(at(theme, "accent")), [surface, sunken, group])
    })

    it(`keep ok, warn, and bad text readable once mixed toward the text color in ${theme.id}`, () => {
      for (const name of ["ok", "warn", "bad"]) {
        readable(theme, name, mix(at(theme, name), 50, fg), [bg, surface, sunken, group])
      }
    })

    it(`keep the editor's line numbers readable in ${theme.id}`, () => {
      readable(theme, "muted line numbers", parse(at(theme, "muted")), [parse(at(theme, "terminal-background"))])
    })

    it(`keep the update pill readable on its tint, at rest and hovered, in ${theme.id}`, () => {
      const warn = at(theme, "warn")
      const pill = mix(warn, 40, fg)
      for (const ground of [bg, surface, sunken, group]) {
        for (const tint of [14, 18]) {
          const tinted = mix(warn, tint, hex(ground))
          expect(contrast(pill, tinted), `${theme.id} update pill ${tint}% on ${hex(ground)}`).toBeGreaterThanOrEqual(
            4.5,
          )
        }
      }
    })

    it(`keep badge and @ sign text readable on their tints in ${theme.id}`, () => {
      const agent = theme.colors.agent ?? at(theme, "purple")
      for (const name of ["ok", "warn", "bad", "accent", "muted"]) {
        const color = at(theme, name)
        readable(theme, `${name} badge`, mix(color, 55, fg), [mix(color, 14, at(theme, "surface"))])
      }
      readable(theme, "@ sign", mix(agent, 72, fg), [mix(agent, 12, at(theme, "surface"))])
    })
  }
})
