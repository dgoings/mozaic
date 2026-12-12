import { describe, expect, it } from "vitest"
import { clockOf } from "../src/renderer/chapters.ts"
import { labelAt } from "../src/renderer/rowTime.ts"

describe("a row's time", () => {
  it("follows the label as the time of day in your time zone", () => {
    const at = new Date(2026, 11, 5, 14, 32).getTime()
    expect(labelAt("Sent", at)).toBe(`Sent · ${clockOf(at)}`)
    expect(labelAt("Sent", String(at))).toBe(`Sent · ${clockOf(at)}`)
    expect(labelAt("Sent", at)).toMatch(/14:32|2:32/)
  })

  it("leaves the label alone with no time", () => {
    expect(labelAt("Sent", null)).toBe("Sent")
    expect(labelAt("Sent", undefined)).toBe("Sent")
  })
})
