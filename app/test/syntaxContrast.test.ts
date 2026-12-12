import { readFileSync } from "node:fs"
import { describe, expect, it } from "vitest"
import { Roles } from "../src/generated/mozaic_ui.ts"
import { canvasManifest, themeManifests } from "./themeFiles.ts"

type Theme = { id: string; background: string; roles: Record<string, string> }

const channel = (value: number) => (value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4)

const luminance = (color: string) => {
  const [r = 0, g = 0, b = 0] = [1, 3, 5].map((at) => channel(Number.parseInt(color.slice(at, at + 2), 16) / 255))
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

const contrast = (a: string, b: string) => {
  const [lighter = 0, darker = 0] = [luminance(a), luminance(b)].sort((x, y) => y - x)
  return (lighter + 0.05) / (darker + 0.05)
}

const themesIn = (toml: string): Theme[] =>
  toml
    .split(/^\[\[theme\]\]$/m)
    .slice(1)
    .map((chunk) => {
      const theme: Theme = { id: "", background: "", roles: {} }
      let section = ""
      for (const line of chunk.split("\n")) {
        const heading = /^\[([^\]]+)\]/.exec(line)
        if (heading) section = heading[1] ?? ""
        const pair = /^([a-z-]+)\s*=\s*"([^"]*)"/.exec(line)
        if (!pair) continue
        const [, key = "", value = ""] = pair
        if (section === "" && key === "id") theme.id = value
        if (section === "theme.terminal" && key === "background") theme.background = value
        if (section === "theme.roles") theme.roles[key] = value
      }
      return theme
    })
    .filter((theme) => theme.id !== "")

const canvasThemes = themesIn(canvasManifest())

const themes = themeManifests()
  .flatMap(themesIn)
  .filter((theme) => Object.keys(theme.roles).some((role) => role.startsWith("syntax")))

const syntaxRoles = Object.keys(Roles.fields)
  .filter((field) => field.startsWith("syntax") && field !== "syntaxVariable")
  .map((field) => field.replace(/[A-Z]/g, (letter) => `-${letter.toLowerCase()}`))

describe("the shipped themes' syntax roles", () => {
  it("cover Frappé, Latte, Macchiato, and Mocha", () => {
    expect(canvasThemes.map((theme) => theme.id)).toEqual(["frappe", "latte", "macchiato", "mocha"])
  })

  for (const theme of themes) {
    it(`give every role at least 4.5:1 against ${theme.id}'s code background`, () => {
      for (const role of syntaxRoles) {
        const color = theme.roles[role]
        expect(color, `${theme.id} ${role}`).toBeDefined()
        expect(contrast(color ?? "#000000", theme.background), `${theme.id} ${role}`).toBeGreaterThanOrEqual(4.5)
      }
    })
  }
})

const depthRoles = [
  ...readFileSync(new URL("../src/renderer/styles/syntax.css", import.meta.url), "utf8").matchAll(
    /\.tok-depth-(\d+)\s*\{\s*color:\s*var\(--(syntax-[a-z-]+)\)/g,
  ),
].map(([, depth = "", role = ""]) => ({ depth: Number(depth), role }))

describe("the bracket depth colors", () => {
  it("are six, each one of the syntax roles", () => {
    expect(depthRoles.map(({ depth }) => depth)).toEqual([0, 1, 2, 3, 4, 5])
    for (const { role } of depthRoles) expect(syntaxRoles).toContain(role)
    expect(new Set(depthRoles.map(({ role }) => role)).size).toBe(6)
  })

  for (const theme of themes) {
    it(`have at least 4.5:1 against ${theme.id}'s code background`, () => {
      for (const { depth, role } of depthRoles)
        expect(
          contrast(theme.roles[role] ?? "#000000", theme.background),
          `${theme.id} depth ${depth} (${role})`,
        ).toBeGreaterThanOrEqual(4.5)
    })
  }
})
