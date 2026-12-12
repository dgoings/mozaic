import { describe, expect, it } from "vitest"
import { restoringKey, restoringSrc } from "../src/main/web.ts"

describe("a page asked for as a restore", () => {
  it("carries its panel's key in an empty page's address", () => {
    expect(restoringSrc("panel:abc")).toBe("about:blank#panel:abc")
    expect(restoringKey(restoringSrc("panel:abc"))).toBe("panel:abc")
    expect(restoringKey(restoringSrc("panel:abc#web:0"))).toBe("panel:abc#web:0")
  })

  it("is not one for an ordinary address", () => {
    expect(restoringKey("http://localhost:4201/")).toBeUndefined()
    expect(restoringKey("about:blank")).toBeUndefined()
  })
})
