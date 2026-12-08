import { useAtomValue } from "@effect/atom-react"
import type { Action, MadeBar } from "../generated/mozaic_ui.ts"
import { agentIcon, agentNamed } from "./agentName.ts"
import { aboutAtom, listed, workspacesAtom } from "./atoms.ts"
import type { Connection } from "./connection.ts"
import { useHeld } from "./held.ts"
import { NamedIcon } from "./icons.tsx"
import { useShowPanel } from "./PanelChip.tsx"
import { panelTitle } from "./panelTypes.tsx"

type Props = {
  connection: Connection
  made: MadeBar
  pending: string | undefined
  onAct: (action: Action) => Promise<boolean>
  onProblem: (problem: string) => void
}

export const makerSaid = (title: string, agent: string | null = null) => `${agentNamed(agent)} in ${title}`

function Source({ connection, made, onProblem }: Pick<Props, "connection" | "made" | "onProblem">) {
  const abouts = useAtomValue(aboutAtom)
  const workspaces = listed(useHeld(useAtomValue(workspacesAtom)))
  const showPanel = useShowPanel(connection, onProblem)
  const { maker } = made
  const kind = workspaces.flatMap(({ panels }) => panels).find((held) => held.panel === maker)?.kind
  if (maker !== null && kind !== undefined) {
    const said = makerSaid(panelTitle(kind, abouts.get(maker)), made.agentName)
    return (
      <button
        type="button"
        className="sk-maker"
        title={`Made by ${said}. Click to bring that terminal forward.`}
        onClick={() => showPanel(maker)}
      >
        <NamedIcon name={agentIcon(made.agentName)} title={agentNamed(made.agentName)} />
        <span>{said}</span>
      </button>
    )
  }
  if (made.label === null) return null
  return (
    <span className="sk-source">
      <NamedIcon name={made.tinted ? agentIcon(made.agentName) : "folder"} title={made.label} />
      {made.label}
    </span>
  )
}

export function MadeBarView({ connection, made, pending, onAct, onProblem }: Props) {
  return (
    <div className={made.tinted ? "sk-bar" : "sk-bar plain"}>
      <Source made={made} connection={connection} onProblem={onProblem} />
      {made.live && (
        <span className="sk-live" title="Live: it draws again each time its file is saved">
          <span key={made.revision ?? ""} className="dot ok" aria-hidden="true" />
          Live
        </span>
      )}
      <span className="grow" />
      {made.actions.map((action) => (
        <button
          key={action.label}
          type="button"
          className="btn sm sk-action"
          disabled={pending === action.label}
          onClick={() => void onAct(action)}
        >
          {action.label}
        </button>
      ))}
    </div>
  )
}
