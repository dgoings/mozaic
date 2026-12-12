import { describe, expect, it } from "vitest"
import { isProseField } from "../src/renderer/prose.ts"

describe("which typed fields are prose", () => {
  it("gives a reason, a note, and a message several lines", () => {
    for (const field of ["reason", "note", "message", "text"]) expect(isProseField(field)).toBe(true)
  })

  it("keeps a name, a path, and an address on one line", () => {
    for (const field of ["name", "path", "url", "port"]) expect(isProseField(field)).toBe(false)
  })
})
