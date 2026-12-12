import { type MouseEvent, type PointerEvent, useRef, useState } from "react"

type Spot = { readonly key: string; readonly middle: number }

export const beforeOf = (spots: readonly Spot[], at: number) => spots.find((spot) => at < spot.middle)?.key ?? null

export const placedBefore = (list: readonly string[], item: string, before: string | null) => {
  const without = list.filter((each) => each !== item)
  const at = before === null ? -1 : without.indexOf(before)
  return at < 0 ? [...without, item] : [...without.slice(0, at), item, ...without.slice(at)]
}

export type Axis = "x" | "y"

const spotsIn = (zone: HTMLElement, skip: string, axis: Axis) =>
  [...zone.querySelectorAll<HTMLElement>("[data-sort]")]
    .filter((each) => each.dataset.sort !== skip)
    .map((each) => {
      const box = each.getBoundingClientRect()
      const middle = axis === "x" ? box.left + box.width / 2 : box.top + box.height / 2
      return { key: each.dataset.sort ?? "", middle }
    })

type Over = { readonly zone: string; readonly before: string | null }

type Held = { readonly key: string; readonly element: HTMLElement; readonly x: number; readonly y: number }

const STILL = 4

export const overAt = (x: number, y: number, key: string): Over | null => {
  const zone = document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-zone]")
  const id = zone?.dataset.zone
  if (!zone || !id) return null
  const axis = zone.dataset.axis === "x" ? "x" : "y"
  return { zone: id, before: beforeOf(spotsIn(zone, key, axis), axis === "x" ? x : y) }
}

export const useSortable = (onDrop: (key: string, zone: string, before: string | null) => void) => {
  const held = useRef<Held | null>(null)
  const lifted = useRef(false)
  const dropped = useRef(false)
  const [over, setOver] = useState<Over | null>(null)

  const settle = () => {
    held.current?.element.style.removeProperty("transform")
    held.current?.element.removeAttribute("data-lifted")
    held.current = null
    lifted.current = false
    setOver(null)
  }

  const item = (key: string) => ({
    "data-sort": key,
    "data-before": over?.before === key ? "" : undefined,
    onPointerDown: (event: PointerEvent<HTMLElement>) => {
      if (event.button !== 0) return
      const element = event.currentTarget.closest<HTMLElement>("[data-sort]") ?? event.currentTarget
      held.current = { key, element, x: event.clientX, y: event.clientY }
      event.currentTarget.setPointerCapture(event.pointerId)
    },
    onPointerMove: (event: PointerEvent<HTMLElement>) => {
      const holding = held.current
      if (holding?.key !== key) return
      const dx = event.clientX - holding.x
      const dy = event.clientY - holding.y
      if (!lifted.current && Math.hypot(dx, dy) < STILL) return
      lifted.current = true
      holding.element.dataset.lifted = ""
      holding.element.style.transform = `translate(${dx}px, ${dy}px)`
      const next = overAt(event.clientX, event.clientY, key)
      setOver((now) => (now?.zone === next?.zone && now?.before === next?.before ? now : next))
    },
    onPointerUp: (event: PointerEvent<HTMLElement>) => {
      if (held.current?.key !== key) return
      if (lifted.current) {
        dropped.current = true
        const target = overAt(event.clientX, event.clientY, key)
        if (target) onDrop(key, target.zone, target.before)
      }
      settle()
    },
    onPointerCancel: settle,
    onClickCapture: (event: MouseEvent) => {
      if (!dropped.current) return
      dropped.current = false
      event.preventDefault()
      event.stopPropagation()
    },
  })

  const zone = (id: string, axis: Axis = "y") => ({
    "data-zone": id,
    "data-axis": axis,
    "data-end": over?.zone === id && over.before === null ? "" : undefined,
  })

  return { item, zone, hovering: over?.zone ?? null }
}
