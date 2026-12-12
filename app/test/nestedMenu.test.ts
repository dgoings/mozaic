import { describe, expect, it } from "vitest"
import type { Entry, Item } from "../src/generated/mozaic_ui.ts"
import { isNested, opensSection } from "../src/renderer/nested.ts"

const request = { _tag: "request", request: "set-option", payload: "{}" } as const

const entry = (does: Entry["does"]): Entry => ({ label: "Entry", description: null, current: false, does, fold: null })

const item = (...menu: Entry[]): Item => ({
  text: "Accept edits",
  detail: null,
  tone: null,
  menu,
  more: null,
  placing: null,
})

describe("a menu with nested entries", () => {
  it("is one whose entries open a submenu, head a section, or show details", () => {
    expect(isNested(item(entry(request)))).toBe(false)
    expect(isNested(item(entry(request), entry({ _tag: "heading" })))).toBe(true)
    expect(isNested(item(entry({ _tag: "submenu", value: [] })))).toBe(true)
    expect(isNested(item(entry({ _tag: "detail", used: 1n, size: 2n, cost: null, breakdown: null })))).toBe(true)
  })

  it("rules off each section, and a heading always starts one", () => {
    const head = entry({ _tag: "heading" })
    const sub = entry({ _tag: "submenu", value: [] })
    expect(opensSection(head, undefined)).toBe(false)
    expect(opensSection(entry(request), head)).toBe(false)
    expect(opensSection(sub, entry(request))).toBe(true)
    expect(opensSection(sub, sub)).toBe(false)
    expect(opensSection(head, sub)).toBe(true)
  })
})
