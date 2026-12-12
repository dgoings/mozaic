// @vitest-environment jsdom
import { EditorView } from "@codemirror/view"
import { beforeAll, describe, expect, it } from "vitest"
import { depthRuns, splitBrackets } from "../src/renderer/brackets.ts"
import { editor } from "../src/renderer/editor.ts"
import { codeHtml, highlightedHunk } from "../src/renderer/highlighting.ts"
import { languageNamed, preload } from "../src/renderer/languages.ts"
import { markdown } from "../src/renderer/markdown.ts"

beforeAll(() => preload(["typescript", "rust", "wit", "sh"]))

const depths = (html: string) =>
  [...html.matchAll(/<span class="([^"]*tok-depth-(\d)[^"]*)">([^<]*)<\/span>/g)].map(
    ([, , depth, text]) => `${text}${depth}`,
  )

describe("brackets by depth", () => {
  it("number each opener and its closer alike and go one deeper inside", () => {
    expect(splitBrackets("f(a[b]{c})", 0).pieces.filter(({ depth }) => depth !== null)).toEqual([
      { text: "(", depth: 0 },
      { text: "[", depth: 1 },
      { text: "]", depth: 1 },
      { text: "{", depth: 1 },
      { text: "}", depth: 1 },
      { text: ")", depth: 0 },
    ])
  })

  it("go round after six levels, and never below the top on a stray closer", () => {
    expect(splitBrackets("((((((()", 0).pieces.map(({ depth }) => depth)).toEqual([0, 1, 2, 3, 4, 5, 0, 0])
    expect(splitBrackets(")(", 0).pieces.map(({ depth }) => depth)).toEqual([0, 0])
  })

  it("leave brackets in strings and comments out of the count", () => {
    const { runs, end } = depthRuns(
      [
        { text: "(", role: "punctuation" },
        { text: '"(("', role: "string" },
        { text: ")", role: "punctuation" },
      ],
      0,
    )
    expect(end).toBe(0)
    expect(runs.map(({ depth }) => depth)).toEqual([0, null, 0])
  })

  it("color an answer's code by depth only when asked", () => {
    const code = "const total = sum(items.map((item) => [item]))"
    expect(codeHtml(code, "typescript")).not.toContain("tok-depth")
    const shown = depths(codeHtml(code, "typescript", null, true))
    expect(shown).toEqual(["(0", "(1", "(2", ")2", "[2", "]2", ")1", ")0"])
  })

  it("keep each bracket's own role beside its depth", () => {
    expect(codeHtml("fn f(x: u8) {}", "rust", null, true)).toContain('class="tok-punctuation tok-depth-0"')
  })

  it("reach the languages that only have today's colors, and a shell session", () => {
    expect(depths(codeHtml("record a { b: list<option<u8>> }", "wit", null, true))).toContain("{0")
    expect(codeHtml("$ (ls | wc)\nout", "console", null, true)).toContain("tok-depth-0")
  })

  it("reach the code in a diff and in markdown", () => {
    const shown = codeHtml("-f(a)\n+f(b)", "diff", "typescript", true)
    expect(shown).toContain("tok-depth-0")
    expect(markdown("```ts\nf((x))\n```", null, "quiet", true).textContent).toContain("f((x))")
    expect(markdown("```ts\nf((x))\n```", null, "quiet", true).querySelector(".tok-depth-1")).not.toBeNull()
    expect(markdown("```ts\nf((x))\n```", null, "quiet").querySelector(".tok-depth-1")).toBeNull()
    const lines = [{ kind: "add" as const, old: null, new: 1, text: "f((x))" }]
    expect(highlightedHunk(lines, "typescript", true)?.get(lines[0] as never)).toContain("tok-depth-1")
  })
})

const handlers = {
  changed: () => undefined,
  moved: () => undefined,
  save: () => undefined,
  thread: () => undefined,
  blocks: { attach: () => undefined, detach: () => undefined },
}

describe("the editor's brackets by depth", () => {
  it("marks each bracket like an answer does, and goes back when the setting does", async () => {
    const parent = document.createElement("div")
    document.body.append(parent)
    const tuning = { wrapLines: false, lineNumbers: false, closeBrackets: false, fontSize: 13 }
    const shown = editor(parent, "f((x))", "a.ts", handlers, { ...tuning, bracketsByDepth: true })
    await languageNamed("typescript")?.load()
    await new Promise((resolve) => setTimeout(resolve, 100))
    expect(EditorView.findFromDOM(parent)).not.toBeNull()
    expect(parent.querySelectorAll(".tok-depth-1").length).toBe(2)
    shown.tune({ ...tuning, bracketsByDepth: false })
    await new Promise((resolve) => setTimeout(resolve, 100))
    expect(parent.querySelectorAll("[class*=tok-depth]").length).toBe(0)
    shown.destroy()
  })
})
