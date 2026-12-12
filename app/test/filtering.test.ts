import { describe, expect, it } from "vitest"
import type { ListEntry } from "../src/generated/mozaic_ui.ts"
import {
  chipChoices,
  chosenChip,
  counted,
  EVERYTHING,
  kept,
  narrowedTo,
  ofEntry,
  offersChoice,
  summed,
} from "../src/renderer/filtering.ts"

const entry = (label: string, detail: string, tags: readonly string[]): ListEntry => ({
  row: { tone: null, label, detail, panel: null, at: null },
  actions: [],
  key: null,
  glyph: null,
  color: null,
  current: false,
  open: null,
  rename: null,
  menu: [],
  workspace: null,
  icon: null,
  controls: [],
  badges: [],
  edge: null,
  tags,
  group: null,
  mark: null,
})

const entries = [
  entry("git", "Follows each terminal's repo", ["yours", "customized"]),
  entry("pr-watch", "Your open pull requests", ["yours"]),
  entry("terminal", "Folds your shells into sessions", ["core"]),
]

const labels = (narrowing: Parameters<typeof kept>[0]) =>
  entries.filter((each) => kept(narrowing)(ofEntry(each))).map(({ row }) => row.label)

describe("a filter over a listing", () => {
  it("keeps rows whose label or detail has the text, in any case", () => {
    expect(labels(EVERYTHING)).toEqual(["git", "pr-watch", "terminal"])
    expect(labels({ text: "PULL", tag: null })).toEqual(["pr-watch"])
    expect(labels({ text: "  git ", tag: null })).toEqual(["git"])
  })

  it("keeps rows tagged with the chip, within what the text keeps", () => {
    expect(labels({ text: "", tag: "yours" })).toEqual(["git", "pr-watch"])
    expect(labels({ text: "repo", tag: "yours" })).toEqual(["git"])
    expect(labels({ text: "", tag: "linked" })).toEqual([])
  })

  it("counts every chip's rows within what the text keeps, with All first", () => {
    const filter = {
      placeholder: "Search",
      current: null,
      chips: [
        { label: "Yours", tag: "yours", tone: null, sends: null },
        { label: "Needs you", tag: "needs-you", tone: "bad" as const, sends: null },
      ],
    }
    expect(counted(filter, entries.map(ofEntry), "").map(({ label, count }) => [label, count])).toEqual([
      ["All", 3],
      ["Yours", 2],
      ["Needs you", 0],
    ])
    expect(counted(filter, entries.map(ofEntry), "shell").map(({ count }) => count)).toEqual([1, 0, 0])
  })
})

describe("a filter drawn as one dropdown", () => {
  const store = {
    label: "Store",
    tag: "",
    tone: null,
    sends: { label: "Store", request: "pick-view", payload: "{}", strm: null, confirm: null },
  }
  const filter = {
    placeholder: "Search",
    current: null,
    chips: [
      { label: "Yours", tag: "yours", tone: null, sends: null },
      { label: "Needs you", tag: "needs-you", tone: "bad" as const, sends: null },
      store,
    ],
  }
  const chips = counted(filter, entries.map(ofEntry), "")

  it("offers nothing to pick when All is the only choice", () => {
    expect(offersChoice(counted({ placeholder: "Search", current: null, chips: [] }, entries.map(ofEntry), ""))).toBe(
      false,
    )
    expect(offersChoice(chips)).toBe(true)
  })

  it("says the choice shown with its count, All until a chip is picked", () => {
    expect(summed(chosenChip(chips, EVERYTHING, null))).toBe("All 3")
    expect(summed(chosenChip(chips, { text: "", tag: "yours" }, null))).toBe("Yours 2")
    expect(summed(chosenChip(chips, { text: "", tag: "gone" }, null))).toBe("All 3")
  })

  it("lists every choice with its count on its line, and a choice that sends a request after a separator", () => {
    expect(chipChoices(chips).map(({ value, name, group }) => [value, name, group])).toEqual([
      ["All", "All 3", null],
      ["Yours", "Yours 2", null],
      ["Needs you", "Needs you 0", null],
      ["Store", "Store", ""],
    ])
  })

  it("leaves All out and shows the choice in force while one that sends a request is current", () => {
    const inStore = counted({ ...filter, current: "Store" }, entries.map(ofEntry), "")
    expect(inStore.map(({ label }) => label)).toEqual(["Yours", "Needs you", "Store"])
    expect(summed(chosenChip(inStore, EVERYTHING, "Store"))).toBe("Store")
    expect(inStore[2]?.count).toBe(0)
  })

  it("narrows to the tag picked, keeping the text, and back to everything", () => {
    expect(narrowedTo({ text: "git", tag: null }, "yours")).toEqual({ text: "git", tag: "yours" })
    expect(narrowedTo({ text: "git", tag: "yours" }, null)).toEqual({ text: "git", tag: null })
  })
})
