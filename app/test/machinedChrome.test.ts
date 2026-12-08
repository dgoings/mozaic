import fs from "node:fs"
import path from "node:path"
import { describe, expect, it } from "vitest"

const FILE = path.resolve(import.meta.dirname, "../src/renderer/styles/chrome/machined.css")
const SCOPE = ':root[data-chrome="machined"]'

const source = () => fs.readFileSync(FILE, "utf8")

const splitTop = (text: string, separator: string): string[] => {
  const parts: string[] = []
  let depth = 0
  let start = 0
  for (let i = 0; i < text.length; i++) {
    const char = text[i]
    if (char === "(" || char === "[") depth++
    else if (char === ")" || char === "]") depth--
    else if (char === separator && depth === 0) {
      parts.push(text.slice(start, i))
      start = i + 1
    }
  }
  parts.push(text.slice(start))
  return parts.map((part) => part.trim()).filter((part) => part !== "")
}

const selectors = (css: string): string[] => {
  const found: string[] = []
  const walk = (text: string) => {
    let i = 0
    while (i < text.length) {
      const open = text.indexOf("{", i)
      if (open === -1) return
      const header = text.slice(i, open).trim()
      let depth = 1
      let close = open + 1
      while (close < text.length && depth > 0) {
        if (text[close] === "{") depth++
        else if (text[close] === "}") depth--
        close++
      }
      const inside = text.slice(open + 1, close - 1)
      if (header.startsWith("@")) {
        if (!header.startsWith("@keyframes")) walk(inside)
      } else found.push(...splitTop(header, ","))
      i = close
    }
  }
  walk(css)
  return found
}

describe("the machined chrome stylesheet", () => {
  it('scopes every rule under :root[data-chrome="machined"], so no theme without it changes', () => {
    const found = selectors(source())
    expect(found.length).toBeGreaterThan(20)
    expect(found.filter((selector) => !selector.startsWith(SCOPE))).toEqual([])
  })

  it("finds an unscoped rule, including one inside a media query", () => {
    const css = `${SCOPE} .a, .b { color: red }\n@media (x) { ${SCOPE} .c { top: 0 } .d { top: 1px } }`
    expect(selectors(css).filter((selector) => !selector.startsWith(SCOPE))).toEqual([".b", ".d"])
  })

  it("has no animation that runs for ever", () => {
    expect(source()).not.toMatch(/animation[^;{}]*infinite/)
  })

  it("has no transition that stays on under prefers-reduced-motion", () => {
    const outside = source().replace(/@media \(prefers-reduced-motion: reduce\) \{[\s\S]*?\n\}\n/g, "")
    expect(outside.match(/transition\s*:\s*(?!none)[^;]*/g) ?? []).toEqual([])
  })
})
