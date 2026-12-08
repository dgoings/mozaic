import { type CSSProperties, type PointerEvent as ReactPointerEvent, type RefObject, useEffect, useRef } from "react"
import type { TabSplit } from "../generated/mozaic_ui.ts"
import { cellAt, dividers, dragged, lineAt, middled, reach, type Segment, snapLabel } from "./split.ts"

export type Preview = {
  readonly split: TabSplit
  readonly key: string
  readonly label: { readonly text: string; readonly x: number; readonly y: number } | undefined
}

type Props = {
  split: TabSplit
  preview: Preview | undefined
  holder: RefObject<HTMLDivElement | null>
  gap: number
  onPreview: (preview: Preview | undefined) => void
  onCommit: (split: TabSplit) => void
}

const keyOf = ({ vertical, before }: Segment) => `${vertical ? "column" : "row"}:${before[0]}`

export function SplitDividers({ split, preview, holder, gap, onPreview, onCommit }: Props) {
  const shown = preview?.split ?? split
  return (
    <>
      {dividers(shown).map((segment) => (
        <Divider
          key={keyOf(segment)}
          segment={segment}
          split={split}
          shown={shown}
          dragging={preview?.key === keyOf(segment)}
          holder={holder}
          gap={gap}
          onPreview={onPreview}
          onCommit={onCommit}
        />
      ))}
      {preview?.label && (
        <span className="split-label" style={{ left: preview.label.x, top: preview.label.y }}>
          {preview.label.text}
        </span>
      )}
    </>
  )
}

type DividerProps = {
  segment: Segment
  split: TabSplit
  shown: TabSplit
  dragging: boolean
  holder: RefObject<HTMLDivElement | null>
  gap: number
  onPreview: (preview: Preview | undefined) => void
  onCommit: (split: TabSplit) => void
}

const KEYS = {
  column: { less: "ArrowLeft", more: "ArrowRight" },
  row: { less: "ArrowUp", more: "ArrowDown" },
}

function Divider({ segment, split, shown, dragging, holder, gap, onPreview, onCommit }: DividerProps) {
  const stop = useRef<(commit: boolean) => void>(undefined)
  const { vertical } = segment
  const key = keyOf(segment)
  const keys = vertical ? KEYS.column : KEYS.row
  const { least, most } = reach(shown, segment)
  const now = lineAt(shown, segment)

  useEffect(() => () => stop.current?.(false), [])

  const cellOf = (event: PointerEvent) => {
    const held = holder.current
    if (!held) return segment.at
    const box = held.getBoundingClientRect()
    return vertical
      ? cellAt(event.clientX - box.left - held.clientLeft, held.clientWidth, gap)
      : cellAt(event.clientY - box.top - held.clientTop, held.clientHeight, gap)
  }

  const start = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 || stop.current) return
    event.preventDefault()
    const node = event.currentTarget
    const pointer = event.pointerId
    node.setPointerCapture(pointer)
    let next = split
    const move = (moved: PointerEvent) => {
      next = dragged(split, segment, cellOf(moved), moved.altKey)
      const box = holder.current?.getBoundingClientRect()
      const text = snapLabel(lineAt(next, segment))
      onPreview({
        split: next,
        key,
        label: box && text ? { text, x: moved.clientX - box.left + 14, y: moved.clientY - box.top + 14 } : undefined,
      })
    }
    const finish = (commit: boolean) => {
      node.removeEventListener("pointermove", move)
      node.removeEventListener("pointerup", up)
      node.removeEventListener("pointercancel", cancel)
      node.removeEventListener("lostpointercapture", cancel)
      window.removeEventListener("keydown", dropped, true)
      if (node.hasPointerCapture(pointer)) node.releasePointerCapture(pointer)
      stop.current = undefined
      onPreview(undefined)
      if (commit && next !== split) onCommit(next)
    }
    const up = () => finish(true)
    const cancel = () => finish(false)
    const dropped = (pressed: KeyboardEvent) => {
      if (pressed.key !== "Escape") return
      pressed.preventDefault()
      pressed.stopPropagation()
      finish(false)
    }
    stop.current = finish
    node.addEventListener("pointermove", move)
    node.addEventListener("pointerup", up)
    node.addEventListener("pointercancel", cancel)
    node.addEventListener("lostpointercapture", cancel)
    window.addEventListener("keydown", dropped, true)
  }

  const style = {
    "--at": segment.at,
    "--from": segment.start,
    "--to": segment.end,
    "--gap": `${gap}px`,
  } as CSSProperties

  return (
    // biome-ignore lint/a11y/useSemanticElements: a pane divider has no native element
    <div
      className="split-divider"
      data-vertical={vertical || undefined}
      data-dragging={dragging || undefined}
      role="separator"
      aria-orientation={vertical ? "vertical" : "horizontal"}
      aria-label={vertical ? "Resize the panes beside this line" : "Resize the panes above and below this line"}
      aria-valuenow={now}
      aria-valuemin={least}
      aria-valuemax={most}
      tabIndex={0}
      title="Drag to resize, hold Option to move freely, double-click to centre"
      style={style}
      onPointerDown={start}
      onDoubleClick={() => {
        const next = middled(split, segment)
        if (next !== split) onCommit(next)
      }}
      onKeyDown={(event) => {
        const by = event.key === keys.less ? -1 : event.key === keys.more ? 1 : 0
        if (by === 0 || stop.current) return
        event.preventDefault()
        const next = dragged(split, segment, segment.at + by, true)
        if (next !== split) onCommit(next)
      }}
    />
  )
}
