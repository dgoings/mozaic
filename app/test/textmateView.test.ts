// @vitest-environment jsdom
import { EditorView } from "@codemirror/view"
import { beforeAll, describe, expect, it, vi } from "vitest"
import { editor } from "../src/renderer/editor.ts"
import { languageNamed, preload } from "../src/renderer/languages.ts"

const counted = vi.hoisted(() => ({ lines: 0 }))

vi.mock("../src/renderer/textmate.ts", async (original) => {
  const actual = await original<typeof import("../src/renderer/textmate.ts")>()
  return {
    ...actual,
    tokenizedLine: (...args: Parameters<typeof actual.tokenizedLine>) => {
      counted.lines += 1
      return actual.tokenizedLine(...args)
    },
  }
})

beforeAll(() => preload(["typescript"]))

const LINES = 5000

const document_ = Array.from({ length: LINES }, (_, at) => `const value${at} = ${at}`).join("\n")

const handlers = {
  changed: () => undefined,
  moved: () => undefined,
  save: () => undefined,
  thread: () => undefined,
  blocks: { attach: () => undefined, detach: () => undefined },
}

const tuning = { wrapLines: false, lineNumbers: false, closeBrackets: false, fontSize: 13 }

const settled = async () => {
  let last = -1
  while (last !== counted.lines) {
    last = counted.lines
    await new Promise((resolve) => setTimeout(resolve, 100))
  }
}

const opened = async () => {
  const parent = document.createElement("div")
  document.body.append(parent)
  const shown = editor(parent, document_, "a.ts", handlers, tuning)
  await languageNamed("typescript")?.load()
  await settled()
  const view = EditorView.findFromDOM(parent)
  if (!view) throw new Error("no view")
  return { shown, view }
}

describe("the editor's own TextMate coloring", () => {
  it("colors a whole 5,000-line file, in idle slices after the lines on screen", async () => {
    counted.lines = 0
    const { shown } = await opened()
    expect(counted.lines).toBe(LINES)
    shown.destroy()
  })

  it("re-reads about one line for a keystroke in the middle of the file", async () => {
    const { shown, view } = await opened()
    counted.lines = 0
    const at = view.state.doc.line(2500).to
    view.dispatch({ changes: { from: at, insert: "1" } })
    await settled()
    expect(counted.lines).toBeGreaterThanOrEqual(1)
    expect(counted.lines).toBeLessThanOrEqual(3)
    shown.destroy()
  })

  it("re-reads the lines on screen at once when a comment opens, and the rest as the browser is idle", async () => {
    const { shown, view } = await opened()
    counted.lines = 0
    view.dispatch({ changes: { from: view.state.doc.line(10).from, insert: "/* " } })
    expect(counted.lines).toBeLessThan(LINES)
    await settled()
    const shownLine = [...view.dom.querySelectorAll(".cm-line")].find((line) => line.textContent?.includes("value11 "))
    expect(shownLine?.querySelector(".tok-comment")).not.toBeNull()
    expect(counted.lines).toBeGreaterThan(LINES - 20)
    view.dispatch({ changes: { from: view.state.doc.line(10).from, to: view.state.doc.line(10).from + 3 } })
    await settled()
    shown.destroy()
  })
})
