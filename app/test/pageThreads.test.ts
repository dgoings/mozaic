// @vitest-environment jsdom
import { describe, expect, it } from "vitest"
import { findWords, PAGE_THREADS } from "../src/main/pageThreads.ts"

describe("finding a thread's words in a web page", () => {
  it("finds words across tags and says which are gone", () => {
    document.body.innerHTML = "<p>The plan reads the <b>turn's</b> files first.</p>"
    expect(findWords({ quotes: ["reads the turn's files", "nothing here"], open: [] })).toEqual([true, false])
  })

  it("ignores scripts and treats runs of spaces as one", () => {
    document.body.innerHTML = "<script>var hidden = 1</script><p>one   two</p>"
    expect(findWords({ quotes: ["hidden", "one two"], open: [] })).toEqual([false, true])
  })

  it("builds a script that carries its words as data", () => {
    const script = PAGE_THREADS({ quotes: ['say "hi"'], open: ["0"] })
    expect(script).toContain('["say \\"hi\\""]')
    expect(script.startsWith("(")).toBe(true)
  })
})
