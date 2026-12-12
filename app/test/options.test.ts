import { describe, expect, it } from "vitest"
import { foldingOf, foldsOf, grouped } from "../src/renderer/options.ts"

describe("choices", () => {
  it("keep a run of choices from one group together under its heading", () => {
    const choice = (value: string, group: string | null) => ({ value, name: value, description: null, group })
    expect(
      grouped([choice("a", "Calm"), choice("b", "Calm"), choice("c", null)]).map((run) => [
        run.group,
        run.choices.map((c) => c.value),
      ]),
    ).toEqual([
      ["Calm", ["a", "b"]],
      [null, ["c"]],
    ])
  })
})

describe("a group that folds", () => {
  it("is named by an entry's fold, starting folded when it says closed", () => {
    expect(foldingOf({ fold: { title: "Other workspaces", closed: true } })).toEqual({
      group: "Other workspaces",
      fold: { closed: true },
    })
    expect(foldingOf({ fold: null })).toEqual({ group: null })
    expect(foldingOf({})).toEqual({ group: null })
  })

  it("is the first fold among its choices", () => {
    expect(foldsOf([{}, { fold: { closed: false } }])).toEqual({ closed: false })
    expect(foldsOf([{}, {}])).toBeUndefined()
  })
})
