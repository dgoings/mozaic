import type { Point } from "./canvas.ts"

export type Pressed = { readonly pointerId: number; readonly clientX: number; readonly clientY: number }

type Ending = { readonly cancel: () => void; readonly escape: boolean }

export const drag = (
  target: HTMLElement,
  pressed: Pressed,
  move: (by: Point, event: globalThis.PointerEvent) => void,
  done: (by: Point, event: globalThis.PointerEvent) => void,
  ending?: Ending,
) => {
  const start = { x: pressed.clientX, y: pressed.clientY }
  const by = (moving: globalThis.PointerEvent) => ({ x: moving.clientX - start.x, y: moving.clientY - start.y })
  let last: globalThis.PointerEvent | undefined
  const onMove = (moving: globalThis.PointerEvent) => {
    last = moving
    move(by(moving), moving)
  }
  const stop = () => {
    target.removeEventListener("pointermove", onMove)
    target.removeEventListener("pointerup", onUp)
    target.removeEventListener("pointercancel", lost)
    target.removeEventListener("lostpointercapture", lost)
    window.removeEventListener("keydown", onKey, true)
    if (target.hasPointerCapture(pressed.pointerId)) target.releasePointerCapture(pressed.pointerId)
  }
  const onUp = (released: globalThis.PointerEvent) => {
    stop()
    done(by(released), released)
  }
  const abandon = () => {
    stop()
    ending?.cancel()
  }
  const lost = () => {
    if (last === undefined) return abandon()
    stop()
    done(by(last), last)
  }
  const onKey = (event: KeyboardEvent) => {
    if (event.key !== "Escape") return
    event.preventDefault()
    event.stopPropagation()
    abandon()
  }
  target.setPointerCapture(pressed.pointerId)
  target.addEventListener("pointermove", onMove)
  target.addEventListener("pointerup", onUp)
  target.addEventListener("pointercancel", lost)
  target.addEventListener("lostpointercapture", lost)
  if (ending?.escape) window.addEventListener("keydown", onKey, true)
  return stop
}
