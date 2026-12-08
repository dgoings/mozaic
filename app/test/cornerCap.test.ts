import fs from "node:fs"
import path from "node:path"
import { describe, expect, it } from "vitest"

const STYLES = path.resolve(import.meta.dirname, "../src/renderer/styles")

const cssFiles = (dir: string): string[] =>
  fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const full = path.join(dir, entry.name)
    if (entry.isDirectory()) return cssFiles(full)
    return entry.name.endsWith(".css") ? [full] : []
  })

const CAPPED = /min\(\s*[\d.]+(?:px|rem|em)\s*,\s*var\(--corner-max\)\s*\)/g

const radii = (source: string) =>
  [...source.matchAll(/(border(?:-[a-z]+){0,2}-radius)\s*:\s*([^;}]*)[;}]/g)].map((match) => ({
    property: match[1] as string,
    value: (match[2] as string).trim(),
  }))

const uncapped = (value: string) => value.replace(CAPPED, "").trim()

const bare = (value: string) => /[\d.]+(?:px|rem|em)|calc\(|var\(|min\(|max\(|clamp\(/.test(uncapped(value))

describe("the corner cap", () => {
  it("wraps every length of every radius in min(..., var(--corner-max)), leaving 0 and percentages alone", () => {
    const found = cssFiles(STYLES).flatMap((file) =>
      radii(fs.readFileSync(file, "utf8"))
        .filter(({ value }) => bare(value))
        .map(({ property, value }) => `${path.relative(STYLES, file)}: ${property}: ${value}`),
    )
    expect(found).toEqual([])
  })

  it("catches a bare length in each form a radius takes", () => {
    for (const value of [
      "6px",
      "0 0 8px 8px",
      "min(4px, var(--corner-max)) 4px",
      "calc(var(--r) + 2px)",
      "var(--r)",
      "0.5rem",
    ])
      expect(bare(value)).toBe(true)
    for (const value of ["0", "50%", "min(4px, var(--corner-max)) min(4px, var(--corner-max)) 0 0"])
      expect(bare(value)).toBe(false)
  })

  it("is found in the styles at all", () => {
    expect(radii(fs.readFileSync(path.join(STYLES, "base.css"), "utf8")).length).toBeGreaterThan(50)
  })
})
