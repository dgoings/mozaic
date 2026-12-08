// @vitest-environment jsdom
import { describe, expect, it } from "vitest"
import { Palette, Roles } from "../src/generated/mozaic_ui.ts"
import { applyTheme, chosenTheme, offeredThemes } from "../src/renderer/themes.ts"

const table = (id: string, appearance: "light" | "dark", roles: Record<string, string> | null = null) => ({
  pkg: "mozaic:canvas",
  table: JSON.stringify({
    id,
    name: id,
    appearance,
    palette: Object.fromEntries(Object.keys(Palette.fields).map((field) => [field, `${id}-${field}`])),
    roles:
      roles === null
        ? null
        : { ...Object.fromEntries(Object.keys(Roles.fields).map((field) => [field, null])), ...roles },
    terminal: {
      ansi: Array.from({ length: 16 }, () => "#111111"),
      foreground: "#eeeeee",
      background: `${id}-terminal`,
      cursor: "#ffffff",
      selection: "#333333",
      dimForeground: "#999999",
    },
  }),
})

const themes = offeredThemes([
  table("frappe", "dark", { syntaxKeyword: "#ff00ff" }),
  table("latte", "light"),
  { pkg: "mozaic:broken", table: "{}" },
])

describe("themes", () => {
  it("come from every extension's [[theme]] tables, leaving out one that doesn't decode", () => {
    expect(themes.map((theme) => theme.id)).toEqual(["frappe", "latte"])
  })

  it("are the one you chose, or follow macOS's light or dark", () => {
    const pick = (theme: string, dark: boolean) =>
      chosenTheme(themes, { theme, light: "latte", dark: "frappe" }, dark)?.id
    expect(pick("latte", true)).toBe("latte")
    expect(pick("system", true)).toBe("frappe")
    expect(pick("system", false)).toBe("latte")
    expect(pick("gone", false)).toBe("latte")
    expect(chosenTheme([], { theme: "frappe", light: "latte", dark: "frappe" }, true)).toBeUndefined()
  })

  it("set the palette and the roles they give, and clear a role the next one leaves out", () => {
    const root = document.createElement("div")
    const [frappe, latte] = themes
    if (!frappe || !latte) throw new Error("both themes decode")
    applyTheme(root, frappe)
    expect(root.style.getPropertyValue("--surface-sunken")).toBe("frappe-surfaceSunken")
    expect(root.style.getPropertyValue("--syntax-keyword")).toBe("#ff00ff")
    expect(root.style.getPropertyValue("--term-bg")).toBe("frappe-terminal")
    expect(root.dataset.theme).toBe("frappe")
    applyTheme(root, latte)
    expect(root.style.getPropertyValue("--syntax-keyword")).toBe("")
    expect(root.style.colorScheme).toBe("light")
  })

  it("set the faces, the corner cap and the chrome a theme names, and remove them for one that doesn't", () => {
    const root = document.createElement("div")
    const [, latte] = themes
    const dressed = offeredThemes([
      {
        ...table("deckard", "dark"),
        table: JSON.stringify({
          ...JSON.parse(table("deckard", "dark").table),
          faces: { ui: "IBM Plex Sans", mono: "IBM Plex Mono", frame: "Chakra Petch", readout: null },
          corners: "2px",
          chrome: "machined",
        }),
      },
    ])[0]
    if (!dressed || !latte) throw new Error("both themes decode")
    applyTheme(root, dressed)
    expect(root.style.getPropertyValue("--font-ui")).toBe("IBM Plex Sans")
    expect(root.style.getPropertyValue("--font-mono")).toBe("IBM Plex Mono")
    expect(root.style.getPropertyValue("--font-frame")).toBe("Chakra Petch")
    expect(root.style.getPropertyValue("--font-readout")).toBe("")
    expect(root.style.getPropertyValue("--corner-max")).toBe("2px")
    expect(root.dataset.chrome).toBe("machined")
    applyTheme(root, latte)
    for (const name of ["--font-ui", "--font-mono", "--font-frame", "--font-readout", "--corner-max"])
      expect(root.style.getPropertyValue(name)).toBe("")
    expect(root.dataset.chrome).toBeUndefined()
  })

  it("from an extension built before faces, corners and chrome still load and apply", () => {
    const old = JSON.parse(table("old", "dark").table)
    expect(Object.keys(old)).not.toContain("faces")
    const [theme] = offeredThemes([{ pkg: "mozaic:old", table: JSON.stringify(old) }])
    expect(theme?.id).toBe("old")
    const root = document.createElement("div")
    if (theme) applyTheme(root, theme)
    expect(root.style.getPropertyValue("--corner-max")).toBe("")
    expect(root.dataset.chrome).toBeUndefined()
  })

  it("ignore a corner cap that is not a plain length, a face with markup in it, and a chrome the window doesn't know", () => {
    const root = document.createElement("div")
    const odd = offeredThemes([
      {
        ...table("odd", "dark"),
        table: JSON.stringify({
          ...JSON.parse(table("odd", "dark").table),
          faces: { ui: "x; } body { display: none", mono: "Mono, monospace", frame: null, readout: null },
          corners: "2px; } * { color: red",
          chrome: "unheard-of",
        }),
      },
    ])[0]
    if (!odd) throw new Error("decodes")
    applyTheme(root, odd)
    expect(root.style.getPropertyValue("--corner-max")).toBe("")
    expect(root.style.getPropertyValue("--font-ui")).toBe("")
    expect(root.style.getPropertyValue("--font-mono")).toBe("Mono, monospace")
    expect(root.dataset.chrome).toBeUndefined()
  })
})
