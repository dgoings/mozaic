import { useAtomValue } from "@effect/atom-react"
import { Schema } from "effect"
import { useContext, useEffect, useState } from "react"
import {
  type FoldedRun,
  ShownSteps,
  type Step,
  type StepButton,
  type Steps,
  type StepText,
  type StepTuning,
  type Tone,
} from "../generated/mozaic_ui.ts"
import { agentNamed } from "./agentName.ts"
import { runStepsAtom, settingValuesAtom } from "./atoms.ts"
import type { Connection } from "./connection.ts"
import { Counts, DiffView } from "./Diff.tsx"
import { codePath, fileName } from "./files.ts"
import { useHeld } from "./held.ts"
import { useStillOpen } from "./OpenedView.tsx"
import { useShowPanel } from "./PanelChip.tsx"
import { Problem } from "./Problem.tsx"
import { OpenBeside } from "./panel.ts"
import { answered, failure, requested } from "./requests.ts"
import { named } from "./settingRows.ts"
import { leftOutLine, runShown } from "./steps.ts"

type Answering = { readonly connection: Connection; readonly stream: string; readonly pkg: string }

type Tuned = { readonly all: boolean; readonly explain: boolean; readonly expand: boolean; readonly files: boolean }

const useStepTuning = (pkg: string, tuning: StepTuning): Tuned => {
  const values = useAtomValue(settingValuesAtom(pkg))
  return {
    all: named(ShownSteps, values, tuning.shown, "last") === "all",
    explain: named(Schema.Boolean, values, tuning.explain, true),
    expand: named(Schema.Boolean, values, tuning.expand, false),
    files: named(Schema.Boolean, values, tuning.files, true),
  }
}

const chipTone = (tone: Tone) => (tone === "idle" || tone === "info" ? "muted" : tone)

const buttonStyle = (tone: Tone) => {
  if (tone === "ok") return "btn sm primary"
  if (tone === "bad" || tone === "warn") return "btn sm danger"
  return "btn sm"
}

type Props = { connection: Connection; stream: string; pkg: string; steps: Steps }

export function StepsView({ connection, stream, pkg, steps }: Props) {
  const tuned = useStepTuning(pkg, steps.tuning)
  const answering = { connection, stream, pkg }
  if (steps.folded !== null)
    return <FoldedRunView steps={steps} folded={steps.folded} tuned={tuned} answering={answering} />
  return <RunView steps={steps} tuned={tuned} answering={answering} />
}

type RunProps = { steps: Steps; tuned: Tuned; answering: Answering }

function RunView({ steps, tuned, answering }: RunProps) {
  const [chosen, setChosen] = useState<boolean>()
  const expanded = chosen ?? tuned.all
  const { items } = steps
  const earlier = items.slice(0, -1)
  const shown = expanded ? items : [...earlier.filter((step) => step.answers.length > 0), ...items.slice(-1)]
  const hidden = earlier.length - (shown.length - 1)
  return (
    <div className="tool-run">
      {(expanded || hidden > 0) && (
        <button type="button" className="btn ghost sm asks-toggle" onClick={() => setChosen(!expanded)}>
          {expanded ? `Hide earlier ${steps.many}` : `Show ${hidden} earlier ${hidden === 1 ? steps.one : steps.many}`}
        </button>
      )}
      <StepList steps={steps} shown={shown} tuned={tuned} answering={answering} />
    </div>
  )
}

type FoldedProps = RunProps & { folded: FoldedRun }

function FoldedRunView({ steps, folded, tuned, answering }: FoldedProps) {
  const [chosen, setChosen] = useState<boolean>()
  const open = chosen ?? tuned.all
  return (
    <div className="tool-run">
      <button
        type="button"
        className="run-summary"
        aria-expanded={open}
        onMouseDown={(event) => event.preventDefault()}
        onClick={() => setChosen(!open)}
      >
        {folded.summary}
      </button>
      <div className="run-steps">
        {open ? (
          <OpenRun steps={steps} folded={folded} tuned={tuned} answering={answering} />
        ) : (
          <StepList steps={steps} shown={steps.items} tuned={tuned} answering={answering} />
        )}
      </div>
    </div>
  )
}

function OpenRun({ steps, folded, tuned, answering }: FoldedProps) {
  const { stream, pkg } = answering
  const all = useHeld(useAtomValue(runStepsAtom(`${pkg}/${folded.query}`, stream, folded.args)))
  const shown = runShown(steps.items, folded, all)
  return (
    <>
      {shown.leftOut > 0 && <div className="run-left-out">{leftOutLine(shown.leftOut, steps)}</div>}
      <StepList steps={steps} shown={shown.steps} tuned={tuned} answering={answering} />
    </>
  )
}

type ListProps = { steps: Steps; shown: readonly Step[]; tuned: Tuned; answering: Answering }

function StepList({ steps, shown, tuned, answering }: ListProps) {
  return shown.map((step) => (
    <StepView key={step.id} step={step} folder={steps.folder} tuned={tuned} answering={answering} />
  ))
}

type StepProps = { step: Step; folder: string | null; tuned: Tuned; answering: Answering }

function StepView({ step, folder, tuned, answering }: StepProps) {
  const [chosen, setChosen] = useState<boolean>()
  const asking = step.answers.length > 0
  const recorded = step.diffs.length > 0 || step.texts.length > 0
  const open = chosen ?? (step.open || (recorded && asking) || (step.diffs.length > 0 && tuned.expand))
  const added = step.diffs.reduce((sum, diff) => sum + diff.added, 0)
  const removed = step.diffs.reduce((sum, diff) => sum + diff.removed, 0)
  const explained = tuned.explain && step.explained !== null
  return (
    <div className="tool-item">
      <div className={`tool${asking ? " asking" : ""}${open ? " open" : ""}`}>
        <div className="tool-head">
          <button
            type="button"
            className="tool-summary"
            aria-expanded={open}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => setChosen(!open)}
          >
            <span className={`chip ${chipTone(step.tone)}`}>{step.chip}</span>
            <span className={explained ? "tool-title explain" : "tool-title"}>
              {explained ? step.explained : step.title}
            </span>
            {step.diffs.length > 0 && <Counts added={added} removed={removed} />}
            {step.note && <span className="meta">{step.note}</span>}
          </button>
          {tuned.files && <StepFiles files={step.files} folder={folder} beside={answering.stream} />}
          {step.opened && <StepOpened panels={step.opened} agent={step.agentName} connection={answering.connection} />}
        </div>
        {open && <StepDetails step={step} answering={answering} />}
      </div>
      {asking && <StepAnswers buttons={step.answers} answering={answering} />}
    </div>
  )
}

export function StepOpened({
  panels,
  agent,
  connection,
}: {
  panels: readonly string[]
  agent: string | null
  connection: Connection
}) {
  const showPanel = useShowPanel(connection, () => undefined)
  return useStillOpen(panels).map(({ panel, title }) => (
    <button
      key={panel}
      type="button"
      className="tool-file"
      title={`Show ${title}, which ${agentNamed(agent)} opened`}
      onMouseDown={(event) => event.preventDefault()}
      onClick={() => showPanel(panel)}
    >
      {title} ›
    </button>
  ))
}

function StepFiles({ files, folder, beside }: { files: readonly string[]; folder: string | null; beside: string }) {
  const openBeside = useContext(OpenBeside)
  const spots = files.flatMap((path) => codePath(path, folder ?? "/", "") ?? [])
  return spots.map((spot) => (
    <button
      key={spot.path}
      type="button"
      className="tool-file"
      title={spot.path}
      onMouseDown={(event) => event.preventDefault()}
      onClick={(event) => openBeside(spot.path, beside, { line: spot.line, second: event.metaKey })}
    >
      {fileName(spot.path)}
    </button>
  ))
}

function StepDetails({ step, answering }: { step: Step; answering: Answering }) {
  if (step.diffs.length === 0 && step.texts.length === 0) {
    return <div className="tool-section tool-label">Nothing recorded.</div>
  }
  return (
    <>
      {step.diffs.map((diff) => (
        <DiffView key={diff.patch} diff={diff} />
      ))}
      {step.texts.map((text) => (
        <WorkedOut key={text.label} text={text} answering={answering} />
      ))}
    </>
  )
}

function WorkedOut({ text, answering }: { text: StepText; answering: Answering }) {
  const [body, setBody] = useState(" ")
  const { connection, stream, pkg } = answering
  const { request, payload } = text.sent
  useEffect(() => {
    answered({ connection, stream }, `${pkg}/${request}`, payload).then(
      (value) => setBody(typeof value === "string" && value !== "" ? value : "Nothing."),
      (error: unknown) => setBody(failure(error)),
    )
  }, [connection, stream, pkg, request, payload])
  return (
    <div className="tool-section">
      <div className="tool-label">{text.label}</div>
      <pre>{body.trimEnd()}</pre>
    </div>
  )
}

function StepAnswers({ buttons, answering }: { buttons: readonly StepButton[]; answering: Answering }) {
  const [sending, setSending] = useState(false)
  const [problem, setProblem] = useState<string>()
  const { connection, stream, pkg } = answering
  const answer = ({ sent }: StepButton) => {
    setSending(true)
    setProblem(undefined)
    requested({ connection, stream }, `${pkg}/${sent.request}`, sent.payload).then((refused) => {
      if (refused === undefined) return
      setProblem(refused)
      setSending(false)
    })
  }
  return (
    <div className="tool-ask attached">
      <div className="tool-ask-options">
        {buttons.map((button) => (
          <button
            key={button.label}
            type="button"
            className={buttonStyle(button.tone)}
            disabled={sending}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => answer(button)}
          >
            {button.label}
          </button>
        ))}
      </div>
      {problem && <Problem text={problem} />}
    </div>
  )
}
