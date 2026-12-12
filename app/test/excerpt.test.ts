// @vitest-environment jsdom
import { EditorState } from "@codemirror/state"
import { beforeAll, describe, expect, it } from "vitest"
import { around, excerptLines, grownLines } from "../src/renderer/excerpt.ts"
import { languageNamed, preload } from "../src/renderer/languages.ts"

beforeAll(() => preload(["rust"]))

const body = (count: number, indent = "    ") =>
  Array.from({ length: count }, (_, index) => `${indent}let value${index} = ${index};`)

const rust = (text: string) => {
  const support = languageNamed("rust")?.support
  if (!support) throw new Error("rust did not load")
  return EditorState.create({ doc: text, extensions: [support] })
}

const small = [
  "impl Thing {",
  "    fn open(&self) {",
  ...body(8),
  "    }",
  "",
  "    fn close(&self) {",
  ...body(3),
  "    }",
  "}",
]

describe("the lines an excerpt shows", () => {
  it("takes the function the line is in", () => {
    const state = rust(small.join("\n"))
    expect(excerptLines(state, 6)).toEqual({ first: 2, last: 11 })
  })

  it("takes the enclosing block when the function it is in is short", () => {
    const state = rust(small.join("\n"))
    expect(excerptLines(state, 14)).toEqual({ first: 1, last: 18 })
  })

  it("takes 5 lines either side when the function is longer than 30", () => {
    const long = ["fn big() {", ...body(40), "}"]
    const state = rust(long.join("\n"))
    expect(excerptLines(state, 20)).toEqual({ first: 15, last: 25 })
  })

  it("takes 5 lines either side in a file with no parser", () => {
    const text = Array.from({ length: 40 }, (_, index) => `line ${index + 1}`).join("\n")
    expect(excerptLines(EditorState.create({ doc: text }), 20)).toEqual({ first: 15, last: 25 })
  })

  it("stops at the ends of the file", () => {
    expect(around(2, 40)).toEqual({ first: 1, last: 7 })
    expect(around(39, 40)).toEqual({ first: 34, last: 40 })
  })
})

describe("showing more", () => {
  it("adds 20 lines the way the bar points and stops at the file's end", () => {
    expect(grownLines({ first: 30, last: 40 }, "above", 20, 100)).toEqual({ first: 10, last: 40 })
    expect(grownLines({ first: 10, last: 40 }, "above", 20, 100)).toEqual({ first: 1, last: 40 })
    expect(grownLines({ first: 30, last: 90 }, "below", 20, 100)).toEqual({ first: 30, last: 100 })
  })

  it("shows every line that way with all", () => {
    expect(grownLines({ first: 30, last: 40 }, "above", "all", 100)).toEqual({ first: 1, last: 40 })
    expect(grownLines({ first: 30, last: 40 }, "below", "all", 100)).toEqual({ first: 30, last: 100 })
  })
})
