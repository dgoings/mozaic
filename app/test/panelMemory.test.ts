import { describe, expect, it } from "vitest"
import { decoded, encoded, panelMemory, remembered, type Storing } from "../src/renderer/panelMemory.ts"
import { isTextSizeCommand, MAX_SCALE, MIN_SCALE, percentOf, resized, scaledSize } from "../src/renderer/textSize.ts"

const storage = (initial: string | null = null): Storing & { held: string | null } => {
  const store = {
    held: initial,
    getItem: () => store.held,
    setItem: (_: string, value: string) => {
      store.held = value
    },
  }
  return store
}

describe("what a panel remembers", () => {
  it("keeps each scroller's place and the cursor apart, and merges into what was there", () => {
    const edit = remembered({}, "file", { scrolls: { edit: { top: 300, left: 0 } } })
    const read = remembered(edit, "file", {
      scrolls: { read: { top: 80, left: 4 } },
      cursor: { path: "a.md", anchor: 5, head: 9 },
    })
    expect(read).toEqual({
      file: {
        scrolls: { edit: { top: 300, left: 0 }, read: { top: 80, left: 4 } },
        cursor: { path: "a.md", anchor: 5, head: 9 },
      },
    })
  })

  it("forgets a panel when nothing is left to remember, and a text size of 100%", () => {
    const sized = remembered({}, "one", { scale: 1.2 })
    expect(sized).toEqual({ one: { scale: 1.2 } })
    expect(remembered(sized, "one", { scale: 1 })).toEqual({})
  })

  it("reads back what it wrote, and nothing from a damaged note", () => {
    const memories = remembered(remembered({}, "a", { scale: 0.8 }), "b", {
      scrolls: { stream: { top: -40, left: 0 } },
    })
    expect(decoded(encoded(memories))).toEqual(memories)
    expect(decoded(null)).toEqual({})
    expect(decoded("{not json")).toEqual({})
    expect(decoded("[1]")).toEqual({})
    expect(decoded(JSON.stringify({ a: { scrolls: { x: { top: "far", left: 0 } }, scale: "big" }, b: 7 }))).toEqual({})
  })

  it("saves a little after a change and at once on demand, and starts from what was saved", () => {
    const store = storage()
    const memory = panelMemory(store)
    memory.remember("one", { scrolls: { page: { top: 120, left: 0 } } })
    expect(memory.recall("one").scrolls?.page?.top).toBe(120)
    expect(store.held).toBeNull()
    memory.flush()
    expect(panelMemory(store).recall("one").scrolls?.page?.top).toBe(120)
    expect(panelMemory(store).recall("two")).toEqual({})
  })

  it("lets go of panels that are in no workspace or sidebar, and tells listeners only of real changes", () => {
    const memory = panelMemory(storage())
    let heard = 0
    memory.subscribe(() => {
      heard += 1
    })
    memory.remember("kept", { scale: 1.5 })
    memory.remember("kept", { scale: 1.5 })
    memory.remember("gone", { scale: 0.7 })
    expect(heard).toBe(2)
    memory.forgetOutside(["kept"])
    expect(memory.recall("gone")).toEqual({})
    expect(memory.recall("kept").scale).toBe(1.5)
    expect(heard).toBe(3)
    memory.forgetOutside(["kept"])
    expect(heard).toBe(3)
  })
})

describe("a panel's text size", () => {
  it("steps by a tenth, stays between half and double, and resets to normal", () => {
    expect(resized(1, "zoom-in")).toBe(1.1)
    expect(resized(1.1, "zoom-in")).toBe(1.2)
    expect(resized(1, "zoom-out")).toBe(0.9)
    expect(resized(0.5, "zoom-out")).toBe(MIN_SCALE)
    expect(resized(2, "zoom-in")).toBe(MAX_SCALE)
    expect(resized(1.7, "zoom-reset")).toBe(1)
  })

  it("scales a font size to whole pixels and shows a percentage", () => {
    expect(scaledSize(13, 1)).toBe(13)
    expect(scaledSize(13, 1.5)).toBe(20)
    expect(percentOf(1.1)).toBe("110%")
    expect(percentOf(0.9)).toBe("90%")
  })

  it("answers to the three zoom menu commands only", () => {
    expect(isTextSizeCommand("zoom-in")).toBe(true)
    expect(isTextSizeCommand("zoom-reset")).toBe(true)
    expect(isTextSizeCommand("next-tab")).toBe(false)
  })
})
