import { describe, expect, it } from "vitest"
import {
  clipOf,
  coverageOf,
  insetOf,
  keepsDrawing,
  keyOf,
  scaleOf,
  stale,
  streamOf,
  stylesOf,
} from "../src/renderer/webPlace.ts"

const box = (left: number, top: number, right: number, bottom: number) => ({ left, top, right, bottom })

describe("which pages are kept", () => {
  it("names a panel's page by its stream and a kit block's by the stream and block", () => {
    expect(keyOf("web-1")).toBe("web-1")
    expect(keyOf("web-1", "web:2")).toBe("web-1#web:2")
    expect(streamOf("web-1#web:2")).toBe("web-1")
    expect(streamOf("web-1")).toBe("web-1")
  })

  it("lets go of the pages whose panel is in no workspace", () => {
    const live = new Set(["a", "b"])
    expect(stale(["a", "b#web:0", "c", "c#web:1"], live)).toEqual(["c", "c#web:1"])
  })

  it("keeps everything while every panel is still there", () => {
    expect(stale(["a"], new Set(["a"]))).toEqual([])
  })
})

describe("where a kept page is drawn", () => {
  it("is the visible part of its place inside every clipping ancestor", () => {
    expect(clipOf(box(0, 0, 100, 100), [box(10, 20, 500, 60), box(0, 0, 50, 500)])).toEqual(box(10, 20, 50, 60))
  })

  it("is nowhere once an ancestor hides all of it", () => {
    expect(clipOf(box(0, 0, 100, 100), [box(200, 200, 300, 300)])).toBeNull()
  })

  it("is all of it with no clipping ancestor", () => {
    expect(clipOf(box(0, 0, 100, 100), [])).toEqual(box(0, 0, 100, 100))
  })

  it("insets the clip in the page's own pixels, undoing the zoom", () => {
    expect(insetOf(box(0, 0, 100, 100), box(10, 0, 100, 50), 0.5)).toBe("inset(0px 0px 100px 20px)")
  })

  it("reads the zoom from how wide it is shown against how wide it is laid out", () => {
    expect(scaleOf(70, 100)).toBe(0.7)
    expect(scaleOf(70, 0)).toBe(1)
  })

  it("sizes the page as laid out and scales it to where it is shown", () => {
    const styles = stylesOf(box(10, 20, 80, 90), { w: 100, h: 100 }, box(10, 20, 80, 90))
    expect(styles).toMatchObject({
      left: "10px",
      top: "20px",
      width: "100px",
      height: "100px",
      transform: "scale(0.7)",
    })
  })
})

describe("when pages are drawn", () => {
  it("draws only while some kept page has a place in the window", () => {
    expect(keepsDrawing([])).toBe(false)
    expect(keepsDrawing([null, null])).toBe(false)
    expect(keepsDrawing([null, "slot"])).toBe(true)
  })
})

describe("whether another panel covers a kept page", () => {
  it("reads the elements under the page on a check frame", () => {
    expect(coverageOf(false, true, () => true)).toBe(true)
    expect(coverageOf(true, true, () => false)).toBe(false)
  })

  it("stays covered between checks without reading anything", () => {
    const read = () => {
      throw new Error("read between checks")
    }
    expect(coverageOf(true, false, read)).toBe(true)
  })

  it("stays uncovered between checks without reading anything", () => {
    const read = () => {
      throw new Error("read between checks")
    }
    expect(coverageOf(false, false, read)).toBe(false)
  })
})
