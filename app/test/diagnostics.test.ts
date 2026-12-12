import { describe, expect, it } from "vitest"
import type { Mark } from "../src/generated/mozaic_ui.ts"
import { countsLabel, countsOf, glyphsByLine } from "../src/renderer/diagnostics.ts"

const mark = (line: number, tone: Mark["tone"], message = "m"): Mark => ({ line, column: 1, tone, message })

describe("the problems in a file", () => {
  const marks = [mark(1, "warn"), mark(2, "bad"), mark(2, "warn"), mark(5, "warn"), mark(6, "info"), mark(7, "idle")]

  it("counts errors and warnings and leaves out the rest", () => {
    expect(countsOf(marks)).toEqual({ errors: 1, warnings: 3 })
  })

  it("reads the count out in words", () => {
    expect(countsLabel({ errors: 1, warnings: 2 })).toBe("1 error, 2 warnings")
    expect(countsLabel({ errors: 0, warnings: 1 })).toBe("1 warning")
  })

  it("puts one mark in the gutter for each line, the error over a warning on the same line", () => {
    const glyphs = glyphsByLine([
      mark(2, "warn", "first"),
      mark(2, "bad", "worse"),
      mark(3, "bad", "a"),
      mark(3, "warn", "b"),
    ])
    expect(glyphs.get(2)).toEqual({ tone: "bad", message: "worse" })
    expect(glyphs.get(3)).toEqual({ tone: "bad", message: "a" })
    expect(glyphsByLine(marks).has(6)).toBe(false)
    expect([...glyphsByLine(marks).keys()]).toEqual([1, 2, 5])
  })
})
