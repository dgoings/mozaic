import { describe, expect, it } from "vitest"
import type { FoldedRun, Step, Steps } from "../src/generated/mozaic_ui.ts"
import { leftOutLine, runShown } from "../src/renderer/steps.ts"

const step = (id: string): Step => ({
  id,
  tone: "idle",
  chip: "✓",
  title: `Read ${id}.rs`,
  explained: null,
  note: null,
  files: [],
  diffs: [],
  texts: [],
  answers: [],
  open: false,
  opened: null,
  agentName: null,
})

const folded: FoldedRun = {
  summary: "Read 3 files",
  count: 3,
  query: "run-steps",
  args: JSON.stringify({ seq: "7", run: 0 }),
}

const run: Steps = {
  items: [step("b")],
  folder: null,
  one: "tool call",
  many: "tool calls",
  tuning: { shown: null, explain: null, expand: null, files: null },
  folded,
}

describe("a folded run", () => {
  it("shows every step once they arrive, and what shows anyway until then", () => {
    const all = { value: [step("a"), step("b"), step("c")] }
    expect(runShown(run.items, folded, all)).toEqual({ steps: all.value, leftOut: 0 })
    expect(runShown(run.items, folded, undefined)).toEqual({ steps: [step("b")], leftOut: 0 })
    expect(runShown(run.items, folded, { unanswered: "out of fuel" }).steps).toEqual([step("b")])
  })

  it("says how many earlier steps its query left out", () => {
    const latest = { value: [step("c")] }
    expect(runShown(run.items, { ...folded, count: 1_501 }, latest).leftOut).toBe(1_500)
    expect(leftOutLine(1_500, run)).toBe("1,500 earlier tool calls not shown")
    expect(leftOutLine(1, run)).toBe("1 earlier tool call not shown")
  })
})
