import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"
import { Liveness } from "../src/liveness.ts"

describe("liveness", () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  const watched = () => {
    const replaced: string[] = []
    const pings: number[] = []
    const liveness = new Liveness({ replace: (why) => replaced.push(why), ping: () => pings.push(Date.now()) })
    liveness.start()
    return { liveness, replaced, pings }
  }

  it("pings every 10 s and replaces a silent link within 30 s", () => {
    const { replaced, pings } = watched()
    vi.advanceTimersByTime(29_000)
    expect(replaced).toEqual([])
    expect(pings).toHaveLength(2)
    vi.advanceTimersByTime(1_000)
    expect(replaced).toHaveLength(1)
    expect(replaced[0]).toContain("nothing heard")
    vi.advanceTimersByTime(60_000)
    expect(replaced).toHaveLength(1)
  })

  it("keeps a link it hears from", () => {
    const { liveness, replaced } = watched()
    for (let i = 0; i < 10; i++) {
      vi.advanceTimersByTime(20_000)
      liveness.heard()
    }
    expect(replaced).toEqual([])
    liveness.stop()
  })

  it("replaces the link at once when a timer fires more than 20 s late", () => {
    const { liveness, replaced } = watched()
    vi.advanceTimersByTime(5_000)
    liveness.heard()
    vi.setSystemTime(Date.now() + 25_000)
    vi.advanceTimersByTime(1_000)
    expect(replaced).toHaveLength(1)
    expect(replaced[0]).toContain("late")
  })
})
