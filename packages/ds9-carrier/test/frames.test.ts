import { describe, expect, it } from "vitest"
import { encoded, MAX_LINE, parsed } from "../src/frames.ts"

const notes = (line: string): { frame: unknown; said: string[] } => {
  const said: string[] = []
  const frame = parsed(line, (why) => said.push(why))
  return { frame, said }
}

describe("frames", () => {
  it("reads a frame it wrote", () => {
    const line = encoded({ ch: "acp", n: 3, line: '{"jsonrpc":"2.0","method":"session/prompt"}' })
    expect(parsed(line)).toEqual({ v: 2, ch: "acp", n: 3, line: '{"jsonrpc":"2.0","method":"session/prompt"}' })
  })

  it("drops a line that isn't JSON, saying so without its text", () => {
    const { frame, said } = notes('{"v":2,"ch":"acp","line":"secret words')
    expect(frame).toBeNull()
    expect(said).toHaveLength(1)
    expect(said[0]).not.toContain("secret")
  })

  it("refuses a line over 8 MB without parsing it", () => {
    const { frame, said } = notes(encoded({ ch: "acp", seq: 0, line: "x".repeat(MAX_LINE) }))
    expect(frame).toBeNull()
    expect(said[0]).toContain("8 MB")
  })

  it("drops an unknown channel, another version, and a frame missing a field", () => {
    expect(notes('{"v":2,"ch":"teleport"}').frame).toBeNull()
    expect(notes('{"v":1,"ch":"ping","t":1}').frame).toBeNull()
    expect(notes('{"v":2,"ch":"pong","t":1}').frame).toBeNull()
    expect(notes('{"v":2,"ch":"acp","n":-1,"line":"{}"}').frame).toBeNull()
    expect(notes("[1,2]").frame).toBeNull()
    expect(notes("null").frame).toBeNull()
  })

  it("tells the carrier's hello from the holder's", () => {
    expect(parsed(encoded({ ch: "hello", role: "carrier", key: "k", gen: "g", from: 0 }))).toMatchObject({
      role: "carrier",
    })
    expect(parsed(encoded({ ch: "hello", holder: "h", gen: "g", got: 2, first: 0 }))).toMatchObject({ got: 2 })
    expect(parsed('{"v":2,"ch":"hello","role":"carrier","gen":"g","got":2,"first":0}')).toBeNull()
  })
})
