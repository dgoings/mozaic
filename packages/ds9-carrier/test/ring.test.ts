import { describe, expect, it } from "vitest"
import { Ring } from "../src/ring.ts"

const filled = (ring: Ring, count: number, size = 1): Ring => {
  for (let i = 0; i < count; i++) ring.add((n) => `${n}`.padEnd(size, "."))
  return ring
}

describe("ring", () => {
  it("keeps frames until they are acked", () => {
    const ring = filled(new Ring(), 5)
    expect(ring.from(0).frames).toEqual(["0", "1", "2", "3", "4"])
    ring.ack(3)
    expect(ring.first).toBe(3)
    expect(ring.size).toBe(2)
    expect(ring.from(3)).toEqual({ gap: false, first: 3, frames: ["3", "4"] })
    ring.ack(99)
    expect(ring.size).toBe(0)
    expect(ring.bytes).toBe(0)
    expect(ring.first).toBe(5)
  })

  it("drops the oldest frames past its frame cap", () => {
    const ring = filled(new Ring(1024, 3), 5)
    expect(ring.size).toBe(3)
    expect(ring.first).toBe(2)
    expect(ring.dropped).toBe(2)
    expect(ring.full()).toBe(true)
  })

  it("drops the oldest frames past its byte cap", () => {
    const ring = filled(new Ring(100, 1000), 10, 30)
    expect(ring.bytes).toBeLessThanOrEqual(100)
    expect(ring.size).toBe(3)
    expect(ring.from(ring.first).frames[0]?.startsWith("7")).toBe(true)
  })

  it("answers a replay asked from below its first frame with a gap", () => {
    const ring = filled(new Ring(1024, 3), 6)
    expect(ring.from(1)).toEqual({ gap: true, first: 3, frames: ["3", "4", "5"] })
    expect(ring.from(4).gap).toBe(false)
  })

  it("stays bounded over many frames", () => {
    const ring = filled(new Ring(1024 * 1024, 100), 20_000, 10)
    expect(ring.size).toBe(100)
    expect(ring.from(ring.first).frames).toHaveLength(100)
    ring.clear()
    expect(ring.next).toBe(0)
    expect(ring.first).toBe(0)
  })
})
