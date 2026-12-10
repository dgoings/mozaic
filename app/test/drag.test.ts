// @vitest-environment jsdom
import { describe, expect, it } from "vitest"
import { drag } from "../src/renderer/drag.ts"

const held = () => {
  const target = document.createElement("div")
  let capturing = false
  target.setPointerCapture = () => {
    capturing = true
  }
  target.hasPointerCapture = () => capturing
  target.releasePointerCapture = () => {
    capturing = false
  }
  return target
}

const pointer = (type: string, clientX = 0, clientY = 0) => {
  const event = new Event(type)
  return Object.assign(event, { clientX, clientY, pointerId: 1 })
}

const started = (onEscape = false) => {
  const target = held()
  const seen: string[] = []
  drag(
    target,
    { pointerId: 1, clientX: 10, clientY: 10 },
    (by) => seen.push(`move ${by.x},${by.y}`),
    (by) => seen.push(`done ${by.x},${by.y}`),
    { escape: onEscape, cancel: () => seen.push("cancel") },
  )
  return { target, seen }
}

describe("a drag on the canvas", () => {
  it("ends where the pointer is let go", () => {
    const { target, seen } = started()
    target.dispatchEvent(pointer("pointermove", 30, 15))
    target.dispatchEvent(pointer("pointerup", 40, 20))
    target.dispatchEvent(pointer("lostpointercapture"))
    expect(seen).toEqual(["move 20,5", "done 30,10"])
  })

  it("ends where it last moved to when the pointer is lost before it's let go, as a trackpad does when you let go while still moving", () => {
    for (const lost of ["lostpointercapture", "pointercancel"]) {
      const { target, seen } = started()
      target.dispatchEvent(pointer("pointermove", 30, 15))
      target.dispatchEvent(pointer("pointermove", 50, 40))
      target.dispatchEvent(pointer(lost))
      target.dispatchEvent(pointer("pointerup", 90, 90))
      expect(seen).toEqual(["move 20,5", "move 40,30", "done 40,30"])
    }
  })

  it("is put back when the pointer is lost before it moved", () => {
    const { target, seen } = started()
    target.dispatchEvent(pointer("lostpointercapture"))
    expect(seen).toEqual(["cancel"])
  })

  it("is put back by Escape when it listens for it", () => {
    const { target, seen } = started(true)
    target.dispatchEvent(pointer("pointermove", 30, 15))
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }))
    target.dispatchEvent(pointer("pointerup", 40, 20))
    expect(seen).toEqual(["move 20,5", "cancel"])
  })
})
