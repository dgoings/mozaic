import { describe, expect, it } from "vitest"
import type { MenuGroup } from "../src/generated/mozaic_ui.ts"
import {
  afterFolding,
  arrowsFold,
  chosen,
  decodedFolds,
  foldingAll,
  hintAfter,
  isFolded,
  itemAt,
  itemCount,
  menuWanted,
  readFolds,
  saveFolds,
  searching,
  sectioned,
  shownName,
  stepped,
} from "../src/renderer/skillMenu.ts"

const groups: readonly MenuGroup[] = [
  {
    title: "This project",
    detail: "mozaic/.claude/skills",
    entries: [{ name: "/review-pr", hint: null, description: "Review" }],
  },
  {
    title: "Yours",
    detail: null,
    entries: [
      { name: "/pr-tour", hint: "[PR number or URL]", description: "Explain" },
      { name: "/grilling", hint: null, description: "Grill" },
    ],
  },
  {
    title: "ao-sdlc",
    detail: null,
    entries: [
      { name: "/ao-sdlc:plan", hint: null, description: "Plan" },
      { name: "/ao-sdlc:check", hint: null, description: "Verify" },
    ],
  },
  {
    title: "mattpocock-skills",
    detail: null,
    entries: [{ name: "/mattpocock-skills:tdd", hint: null, description: "Test first" }],
  },
]

describe("the menu on /", () => {
  it("opens for a / and the first word after it, and for nothing else", () => {
    expect(menuWanted("/")).toBe(true)
    expect(menuWanted("/pr-t")).toBe(true)
    expect(menuWanted("/pr-tour ")).toBe(false)
    expect(menuWanted("/pr-tour 123")).toBe(false)
    expect(menuWanted("explain /usr/bin")).toBe(false)
    expect(menuWanted("")).toBe(false)
  })

  it("starts the project, yours, and Mozaic open and every plugin folded", () => {
    expect(isFolded({}, "This project")).toBe(false)
    expect(isFolded({}, "Yours")).toBe(false)
    expect(isFolded({}, "Mozaic")).toBe(false)
    expect(isFolded({}, "ao-sdlc")).toBe(true)
    expect(isFolded({}, "Claude Code")).toBe(true)
    expect(isFolded({ "ao-sdlc": false, Yours: true }, "ao-sdlc")).toBe(false)
    expect(isFolded({ "ao-sdlc": false, Yours: true }, "Yours")).toBe(true)
  })

  it("numbers open rows and folded headings across groups, so the arrows walk one list", () => {
    const sections = sectioned(groups, {}, false)
    expect(sections.map(({ headAt, rows }) => [headAt, rows.map(({ at }) => at)])).toEqual([
      [undefined, [0]],
      [undefined, [1, 2]],
      [3, []],
      [4, []],
    ])
    expect(sections.map(({ count }) => count)).toEqual([1, 2, 2, 1])
    expect(itemCount(sections)).toBe(5)
    expect(itemAt(sections, 2)).toMatchObject({ kind: "row", entry: { name: "/grilling" } })
    expect(itemAt(sections, 3)).toMatchObject({ kind: "group", group: { title: "ao-sdlc" } })
    expect(itemAt(sections, 5)).toBeUndefined()
  })

  it("opens every group while a search is typed and leaves them unfoldable", () => {
    expect(searching("/")).toBe(false)
    expect(searching("/pl")).toBe(true)
    const sections = sectioned(groups, {}, true)
    expect(sections.every(({ folded, collapsible }) => !folded && !collapsible)).toBe(true)
    expect(itemCount(sections)).toBe(6)
  })

  it("folds with the arrows only at the end of / with no search, and moves the caret otherwise", () => {
    expect(arrowsFold("/", 1, 1)).toBe(true)
    expect(arrowsFold("/pl", 3, 3)).toBe(false)
    expect(arrowsFold("/pl", 1, 1)).toBe(false)
    expect(arrowsFold("/", 0, 0)).toBe(false)
    expect(arrowsFold("/", 0, 1)).toBe(false)
  })

  it("folds and opens one group and lands the selection on it", () => {
    const opened = afterFolding({}, groups, "ao-sdlc", false)
    expect(opened).toEqual({ folds: { "ao-sdlc": false }, at: 3 })
    const folded = afterFolding(opened.folds, groups, "Yours", true)
    expect(folded.at).toBe(1)
    expect(itemAt(sectioned(groups, folded.folds, false), 1)).toMatchObject({ kind: "group" })
  })

  it("folds every group when any is open, and opens every group when none is", () => {
    const folded = foldingAll(groups, {})
    expect(groups.every((group) => isFolded(folded, group.title))).toBe(true)
    const opened = foldingAll(groups, folded)
    expect(groups.every((group) => !isFolded(opened, group.title))).toBe(true)
  })

  it("remembers folds and ignores what is not a fold", () => {
    const kept = new Map<string, string>()
    const storage = {
      getItem: (key: string) => kept.get(key) ?? null,
      setItem: (key: string, v: string) => void kept.set(key, v),
    }
    saveFolds(storage, { "ao-sdlc": false, Yours: true })
    expect(readFolds(storage)).toEqual({ "ao-sdlc": false, Yours: true })
    expect(decodedFolds('{"a":1,"b":true}')).toEqual({ b: true })
    expect(decodedFolds("[true]")).toEqual({})
    expect(decodedFolds("nope")).toEqual({})
    expect(decodedFolds(null)).toEqual({})
  })

  it("shows a plugin's skill without the plugin and keeps the full name for the field", () => {
    const plugin = groups[2]
    const plan = plugin?.entries[0]
    if (!plugin || !plan) throw new Error("fixture")
    expect(shownName(plugin, plan)).toBe("/plan")
    expect(chosen(plan).text).toBe("/ao-sdlc:plan ")
    expect(shownName(groups[1] as MenuGroup, { name: "/pr-tour", hint: null, description: "" })).toBe("/pr-tour")
  })

  it("wraps from the last row to the first and back", () => {
    expect(stepped(2, 1, 3)).toBe(0)
    expect(stepped(0, -1, 3)).toBe(2)
    expect(stepped(1, 1, 3)).toBe(2)
    expect(stepped(0, 1, 0)).toBe(0)
  })

  it("puts the name and a space in the field, and greys the hint until you type", () => {
    const [project, yours] = groups
    const tour = chosen(yours?.entries[0] ?? { name: "", hint: null, description: "" })
    expect(tour).toEqual({ text: "/pr-tour ", hint: "[PR number or URL]" })
    expect(hintAfter("/pr-tour ", tour)).toBe("[PR number or URL]")
    expect(hintAfter("/pr-tour 1", tour)).toBeNull()
    const review = chosen(project?.entries[0] ?? { name: "", hint: null, description: "" })
    expect(hintAfter(review.text, review)).toBeNull()
    expect(hintAfter("/pr-tour ", undefined)).toBeNull()
  })
})
