import { useAtomValue } from "@effect/atom-react"
import { Schema } from "effect"
import { useRef, useState } from "react"
import type { Popover, Progress } from "../generated/mozaic_ui.ts"
import { agentNamed } from "./agentName.ts"
import { settingValuesAtom } from "./atoms.ts"
import type { Connection } from "./connection.ts"
import { PopoverBox } from "./PopoverBlock.tsx"
import { type Line, lineOf, ticking } from "./progress.ts"
import { RunMark } from "./RunMark.tsx"
import { named } from "./settingRows.ts"
import { useNow } from "./useNow.ts"

type Props = { connection: Connection; stream: string; pkg: string; progress: Progress }

export const quietAfterOf = (values: unknown, progress: Progress) =>
  named(Schema.Number, values, progress.quietAfter, 0)

export function useLine(pkg: string, progress: Progress): Line {
  const quietAfter = quietAfterOf(useAtomValue(settingValuesAtom(pkg)), progress)
  return lineOf(progress, useNow(ticking(progress)), quietAfter)
}

const planOf = (progress: Progress, step: string): Popover | null =>
  progress.plan === null
    ? null
    : { text: step, marks: [], label: `${agentNamed(progress.agentName)}'s plan`, detail: null, query: progress.plan }

function Step({ connection, stream, pkg, progress, step }: Props & { step: string }) {
  const [anchor, setAnchor] = useState<DOMRect | null>(null)
  const trigger = useRef<HTMLButtonElement>(null)
  const plan = planOf(progress, step)
  if (plan === null) return <span className="progress-step">{step}</span>
  return (
    <>
      <button
        ref={trigger}
        type="button"
        className="progress-step"
        aria-haspopup="dialog"
        aria-expanded={anchor !== null}
        title={`Show ${agentNamed(progress.agentName)}'s plan`}
        data-popover-trigger="progress-plan"
        onMouseDown={(event) => event.preventDefault()}
        onClick={() => setAnchor(anchor ? null : (trigger.current?.getBoundingClientRect() ?? null))}
      >
        {step}
      </button>
      {anchor && (
        <PopoverBox
          connection={connection}
          stream={stream}
          pkg={pkg}
          popover={plan}
          anchor={anchor}
          keeps='[data-popover-trigger="progress-plan"]'
          onClose={() => setAnchor(null)}
        />
      )}
    </>
  )
}

export function ProgressView({ connection, stream, pkg, progress }: Props) {
  const line = useLine(pkg, progress)
  const quiet = line.quiet !== null
  const restarting = progress.countsTo !== null
  return (
    <div
      className={`progress-line ${progress.state}${quiet ? " quiet" : ""}${restarting ? " restarting" : ""}`}
      role="status"
      title={line.text}
    >
      <RunMark state={progress.state} />
      <b className="progress-state">{line.label}</b>
      {line.took && (
        <span className="progress-took" aria-hidden="true">
          {line.took}
        </span>
      )}
      {line.doing && <span className={restarting ? "progress-doing counting" : "progress-doing"}>{line.doing}</span>}
      {line.step && <Step connection={connection} stream={stream} pkg={pkg} progress={progress} step={line.step} />}
      {line.heard && (
        <span className="progress-heard" aria-hidden="true">
          {line.heard}
        </span>
      )}
      {line.quiet && <span className="progress-quiet">{line.quiet}</span>}
    </div>
  )
}
