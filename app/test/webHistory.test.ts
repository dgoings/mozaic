import { describe, expect, it } from "vitest"
import { forgetOutside, recall, remember } from "../src/main/webHistory.ts"

const entry = (url: string, pageState?: string) => ({ url, title: url, ...(pageState ? { pageState } : {}) })

describe("a web panel's kept history", () => {
  it("keeps the entries and where it was in them", () => {
    remember("one", [entry("http://a/"), entry("http://a/two", "scrolled")], 1)
    const kept = recall("one")
    expect(kept?.index).toBe(1)
    expect(kept?.entries[1]?.pageState).toBe("scrolled")
  })

  it("keeps the earlier history when a page has none yet", () => {
    remember("two", [entry("http://a/")], 0)
    remember("two", [], 0)
    expect(recall("two")?.entries).toHaveLength(1)
  })

  it("holds the index inside the entries", () => {
    remember("three", [entry("http://a/")], 9)
    expect(recall("three")?.index).toBe(0)
  })

  it("lets go of the pages whose panel is gone, a kit block's with its panel", () => {
    remember("four", [entry("http://a/")], 0)
    remember("five#web:0", [entry("http://a/")], 0)
    remember("six", [entry("http://a/")], 0)
    forgetOutside(new Set(["five", "six"]))
    expect(recall("four")).toBeUndefined()
    expect(recall("five#web:0")).toBeDefined()
    expect(recall("six")).toBeDefined()
  })
})
