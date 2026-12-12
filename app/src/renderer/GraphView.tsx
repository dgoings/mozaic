import { type CSSProperties, useId, useLayoutEffect, useMemo, useRef, useState } from "react"
import type { Action, Graph, GraphEdge, GraphNode } from "../generated/mozaic_ui.ts"
import { arrowKey, laidOut, NODE } from "./graph.ts"

type Props = { graph: Graph; onAct: (action: Action) => void }

const lit = (edge: GraphEdge, hovered: string | null) => {
  if (hovered === null) return ""
  return edge.from === hovered || edge.to === hovered ? " lit" : " dim"
}

export function GraphView({ graph, onAct }: Props) {
  const laid = useMemo(
    () =>
      laidOut(
        graph.nodes.map((node) => node.id),
        graph.edges,
      ),
    [graph],
  )
  const arrow = useId()
  const frame = useRef<HTMLElement>(null)
  const [scale, setScale] = useState(1)
  const [hovered, setHovered] = useState<string | null>(null)

  useLayoutEffect(() => {
    const held = frame.current
    if (!held) return
    const observer = new ResizeObserver(([entry]) => {
      if (entry) setScale(Math.min(1, entry.contentRect.width / Math.max(laid.width, 1)))
    })
    observer.observe(held)
    return () => observer.disconnect()
  }, [laid.width])

  const node = (shown: GraphNode) => {
    const at = laid.at.get(shown.id)
    if (!at) return null
    const style: CSSProperties = { left: at.x, top: at.y, width: NODE.w, height: NODE.h }
    const className = `graph-node${shown.tone ? ` ${shown.tone}` : ""}`
    const title = shown.detail ? `${shown.label}: ${shown.detail}` : shown.label
    const content = (
      <>
        <span className="graph-label">{shown.label}</span>
        {shown.detail && <span className="graph-detail">{shown.detail}</span>}
      </>
    )
    const { action } = shown
    if (!action) {
      return (
        <div key={shown.id} className={className} style={style} title={title}>
          {content}
        </div>
      )
    }
    return (
      <button
        key={shown.id}
        type="button"
        className={className}
        style={style}
        title={title}
        aria-label={action.label}
        onClick={() => onAct(action)}
        onMouseEnter={() => setHovered(shown.id)}
        onMouseLeave={() => setHovered(null)}
        onFocus={() => setHovered(shown.id)}
        onBlur={() => setHovered(null)}
      >
        {content}
      </button>
    )
  }

  return (
    <figure ref={frame} className="graph" aria-label={graph.label} style={{ height: laid.height * scale }}>
      <div className="graph-world" style={{ width: laid.width, height: laid.height, transform: `scale(${scale})` }}>
        <svg width={laid.width} height={laid.height} aria-hidden="true">
          <defs>
            <marker id={arrow} viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto">
              <path d="M 0 0 L 8 4 L 0 8 z" className="graph-arrow" />
            </marker>
          </defs>
          {graph.edges.map((edge) => {
            const d = laid.paths.get(arrowKey(edge))
            if (!d) return null
            return (
              <path
                key={arrowKey(edge)}
                d={d}
                className={`graph-edge ${edge.style}${edge.faint ? " faint" : ""}${lit(edge, hovered)}`}
                markerEnd={`url(#${arrow})`}
              />
            )
          })}
        </svg>
        {graph.nodes.map(node)}
      </div>
    </figure>
  )
}
