// @vitest-environment jsdom
import { EditorState } from "@codemirror/state"
import { describe, expect, it } from "vitest"
import type { Thread } from "../src/generated/mozaic_threads.ts"
import { type ThreadSpot, threadBlocksFor } from "../src/renderer/editor.ts"
import {
  chipOf,
  countOf,
  entrySubject,
  type HostBox,
  inHost,
  placeThreads,
  scaleOf,
  subjectOf,
  subjectStream,
  textMap,
} from "../src/renderer/threads.ts"

const thread = (id: string, quote: string, line: number | null = null, resolved = false): Thread => ({
  id,
  quote,
  line,
  resolved,
  comments: [{ author: "Autumn", agent: false, text: "Why?" }],
  agent: null,
  agentName: null,
  place: null,
  answering: false,
  unread: false,
})

describe("placing threads", () => {
  const text = "fn a() {}\nfn resolve_path() {}\nlet x = resolve_path();\n"

  it("puts a thread on its words", () => {
    const { placed, lost } = placeThreads(text, [thread("t1", "let x")])
    expect(placed.map(({ thread: { id }, from, to }) => [id, from, to])).toEqual([["t1", 31, 36]])
    expect(lost).toEqual([])
  })

  it("picks the occurrence nearest the line it started on", () => {
    const [near] = placeThreads(text, [thread("t1", "resolve_path", 3)]).placed
    expect(near?.from).toBe(text.lastIndexOf("resolve_path"))
    const [first] = placeThreads(text, [thread("t1", "resolve_path", 2)]).placed
    expect(first?.from).toBe(text.indexOf("resolve_path"))
    const [unlined] = placeThreads(text, [thread("t1", "resolve_path")]).placed
    expect(unlined?.from).toBe(text.indexOf("resolve_path"))
  })

  it("prefers a match from where the output starts, and falls back to the title only when the words are not there", () => {
    const entry = "echo plan\nthe plan reads files\n"
    const [inOutput] = placeThreads(entry, [thread("t1", "plan")], false, 10).placed
    expect(inOutput?.from).toBe(entry.indexOf("the plan") + 4)
    const [inTitle] = placeThreads(entry, [thread("t1", "echo")], false, 10).placed
    expect(inTitle?.from).toBe(0)
  })

  it("follows its words when the text above them changes", () => {
    const edited = `// new\n// lines\n${text}`
    const [moved] = placeThreads(edited, [thread("t1", "let x", 3)]).placed
    expect(moved?.from).toBe(edited.indexOf("let x"))
  })

  it("loses a thread whose words are gone", () => {
    const { placed, lost } = placeThreads(text, [thread("t1", "let y"), thread("t2", "fn a")])
    expect(placed.map(({ thread: { id } }) => id)).toEqual(["t2"])
    expect(lost.map(({ id }) => id)).toEqual(["t1"])
  })

  it("matches words across line breaks and runs of spaces", () => {
    const { placed } = placeThreads("one\n  two   three", [thread("t1", "one two three")])
    expect(placed).toHaveLength(1)
  })

  it("leaves resolved threads out unless asked", () => {
    const threads = [thread("t1", "fn a", null, true)]
    expect(placeThreads(text, threads).placed).toEqual([])
    expect(placeThreads(text, threads).lost).toEqual([])
    expect(placeThreads(text, threads, true).placed).toHaveLength(1)
  })

  it("gives two threads on the same words their own marks", () => {
    const { placed } = placeThreads(text, [thread("t1", "fn a"), thread("t2", "fn a")])
    expect(placed.map(({ thread: { id } }) => id)).toEqual(["t1", "t2"])
  })
})

describe("counting", () => {
  it("counts the open threads on the same words as one mark", () => {
    expect(countOf([thread("a", "x"), thread("b", "x", null, true)])).toBe(1)
  })

  it("counts comments in a thread", () => {
    const talked = { ...thread("a", "x"), comments: [...thread("a", "x").comments, ...thread("a", "x").comments] }
    expect(countOf([talked])).toBe(2)
  })
})

describe("what a thread is kept under", () => {
  it("is a stream named for what it is on", () => {
    expect(subjectStream("mozaic:file|/a.rs")).toBe("thread:mozaic:file|/a.rs")
  })
})

describe("the text of a panel", () => {
  it("joins its text nodes and says which node an offset is in", () => {
    document.body.innerHTML = "<div id=r><p>Hello <b>big</b></p><p>world</p></div>"
    const map = textMap(document.getElementById("r") as HTMLElement)
    expect(map.text).toBe("Hello big\nworld")
    const range = map.range(6, 9)
    expect(range?.toString()).toBe("big")
    expect(map.range(0, 15)?.toString()).toBe("Hello bigworld")
  })

  it("says where the text of an element starts", () => {
    document.body.innerHTML = "<div id=r><p>echo plan</p><div id=o><p>the plan</p></div></div>"
    const map = textMap(document.getElementById("r") as HTMLElement)
    expect(map.startOf(document.getElementById("o") as HTMLElement)).toBe(map.text.indexOf("the plan"))
    expect(map.startOf(document.createElement("i"))).toBeUndefined()
  })
})

describe("the title-bar chip", () => {
  it("says answering while an agent works on an open thread, then answered until it is opened", () => {
    expect(chipOf([thread("t1", "a")])).toBeNull()
    expect(chipOf([{ ...thread("t1", "a"), answering: true }])).toBe("answering")
    expect(chipOf([{ ...thread("t1", "a"), unread: true }])).toBe("answered")
    expect(
      chipOf([
        { ...thread("t1", "a"), unread: true },
        { ...thread("t2", "b"), answering: true },
      ]),
    ).toBe("answering")
  })

  it("ignores a resolved thread", () => {
    expect(chipOf([{ ...thread("t1", "a", null, true), unread: true }])).toBeNull()
  })
})

describe("what a selection's thread is on", () => {
  const selection = { panel: "terminal:1", about: "mozaic:agent", key: null as string | null }

  it("is the turn or command it was made in, not the panel", () => {
    const key = entrySubject("mozaic:agent", "terminal:1", "turn:3")
    expect(key).toBe("mozaic:agent|terminal:1|turn:3")
    expect(subjectOf({ ...selection, key }, "mozaic:terminal|home")).toBe(key)
  })

  it("is what the panel shows otherwise", () => {
    expect(subjectOf({ ...selection, key: "stale" }, "mozaic:file|/a.rs")).toBe("mozaic:file|/a.rs")
    expect(subjectOf(selection, undefined)).toBeNull()
  })
})

describe("a file's thread as a block between the lines", () => {
  const state = EditorState.create({ doc: "fn a() {}\nfn resolve_path() {}\nlet x = 1;\n" })
  const home = { attach: () => undefined, detach: () => undefined }
  const spot = (open: boolean, from: number): ThreadSpot => ({ threads: ["t1"], from, to: from + 4, count: 1, open })
  const blocksAt = (spots: readonly ThreadSpot[]) => {
    const found: { at: number; block: boolean }[] = []
    const cursor = threadBlocksFor(state, spots, home).iter()
    for (; cursor.value; cursor.next()) found.push({ at: cursor.from, block: cursor.value.spec.block === true })
    return found
  }

  it("opens under the line the words are on, at the end of the whole line", () => {
    expect(blocksAt([spot(true, 13)])).toEqual([{ at: state.doc.line(2).to, block: true }])
  })

  it("is there only while the thread is open", () => {
    expect(blocksAt([spot(false, 13)])).toEqual([])
  })

  it("holds one block for each open spot, in line order", () => {
    expect(blocksAt([spot(true, 33), spot(true, 2)]).map(({ at }) => at)).toEqual([
      state.doc.line(1).to,
      state.doc.line(3).to,
    ])
  })
})

describe("placing a count in its panel's own coordinates", () => {
  const panel = (left: number, top: number, width: number, layoutWidth: number): HostBox => ({
    rect: { left, top, width },
    layoutWidth,
    border: { left: 1, top: 1 },
  })

  it("is the same distance from the panel's corner at any zoom, in the panel's own pixels", () => {
    const whole = inHost({ left: 300, top: 250 }, panel(100, 200, 400, 400))
    const half = inHost({ left: 200, top: 225 }, panel(100, 200, 200, 400))
    expect(whole).toEqual({ left: 199, top: 49 })
    expect(half).toEqual({ left: 199, top: 49 })
  })

  it("reads the zoom from how much wider the panel is on screen than in layout", () => {
    expect(scaleOf(panel(0, 0, 300, 600))).toBe(0.5)
    expect(scaleOf(panel(0, 0, 600, 600))).toBe(1)
    expect(scaleOf(panel(0, 0, 0, 0))).toBe(1)
  })

  it("moves with the panel, since only the distance from its corner counts", () => {
    const here = inHost({ left: 360, top: 330 }, panel(100, 200, 400, 400))
    const moved = inHost({ left: 560, top: 380 }, panel(300, 250, 400, 400))
    expect(moved).toEqual(here)
  })

  it("leaves room for a title bar above the words", () => {
    expect(inHost({ left: 10, top: 100 }, panel(0, 0, 400, 400), 30)).toEqual({ left: 9, top: 69 })
  })
})
