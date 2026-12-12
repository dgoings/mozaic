import { describe, expect, it } from "vitest"
import { isZoomWay, zoomedLevel } from "../src/main/zooming.ts"

describe("the whole window's zoom", () => {
  it("steps by half a level and resets to none", () => {
    expect(zoomedLevel(0, "in")).toBe(0.5)
    expect(zoomedLevel(0.5, "out")).toBe(0)
    expect(zoomedLevel(2, "reset")).toBe(0)
  })

  it("answers to in, out, and reset only", () => {
    expect(isZoomWay("in")).toBe(true)
    expect(isZoomWay("sideways")).toBe(false)
    expect(isZoomWay(undefined)).toBe(false)
  })
})
