import type { RegistryContext } from "@effect/atom-react"
import { Atom } from "effect/reactivity"
import type { ContextType } from "react"
import type { Sheet, SheetInput } from "../generated/mozaic_ui.ts"
import { composerAtom, keeperAtom, type OfferedPanel, scratchAtom, unsentAtom } from "./atoms.ts"
import type { Connection } from "./connection.ts"
import { startedPanel } from "./panels.ts"
import { panelType } from "./panelTypes.tsx"
import { answered, failure, requested } from "./requests.ts"

type Registry = ContextType<typeof RegistryContext>

const aboutPanel = (panel: string) => JSON.stringify({ panel })

const prefill = (registry: Registry, connection: Connection, panel: string, input: SheetInput | null) => {
  if (input?._tag === "field") registry.set(composerAtom(panel), { mode: "field", prefix: input.prefix })
  if (input?._tag === "command") {
    const ran = { name: input.name, command: input.command, example: input.example }
    registry.set(composerAtom(panel), { mode: "command", ran })
  }
  if (input?._tag === "field" || input?._tag === "command") registry.set(unsentAtom(panel), input.text)
  if (input?._tag === "typed" && input.value !== "")
    connection.send({ _tag: "text", strm: panel, text: input.value, paste: false })
}

export const keepSheet = async (
  connection: Connection,
  registry: Registry,
  pkg: string,
  sheet: Sheet,
  panel: string,
  workspace: string | undefined,
) => {
  const keeper = registry.get(keeperAtom)
  if (workspace === undefined || keeper === null) throw new Error("Open a workspace to keep it in")
  await keeper(panel, sheet.panel)
  if (sheet.keep === null) return
  const problem = await requested({ connection, stream: pkg }, `${pkg}/${sheet.keep}`, aboutPanel(panel))
  if (problem) throw new Error(problem)
}

export const dismissSheet = (
  connection: Connection,
  pkg: string,
  sheet: Sheet,
  panel: string,
  offered: OfferedPanel | undefined,
) => {
  if (sheet.dismiss === null) return panelType(sheet.panel).end(connection, panel, offered)
  void requested({ connection, stream: pkg }, `${pkg}/${sheet.dismiss}`, aboutPanel(panel))
}

export const openSheet = async (
  connection: Connection,
  registry: Registry,
  pkg: string,
  sheet: Sheet,
  keeping: boolean,
  workspace: string | undefined,
) => {
  registry.set(scratchAtom, { stage: "sheet", pkg, sheet, panel: null })
  try {
    const panel = String(await answered({ connection, stream: pkg }, `${pkg}/${sheet.request}`, sheet.payload))
    prefill(registry, connection, panel, sheet.input)
    if (!keeping) return registry.set(scratchAtom, { stage: "sheet", pkg, sheet, panel })
    await keepSheet(connection, registry, pkg, sheet, panel, workspace)
    registry.set(scratchAtom, null)
  } catch (error) {
    registry.set(scratchAtom, { stage: "sheet", pkg, sheet, panel: null, problem: failure(error) })
  }
}

export type PanelSheet = {
  readonly offered: OfferedPanel
  readonly panel: string | null
  readonly beside: string | null
  readonly problem?: string
}

export const panelSheetAtom = Atom.make<PanelSheet | null>(null).pipe(Atom.keepAlive)

export const endPanelSheet = (connection: Connection, registry: Registry) => {
  const shown = registry.get(panelSheetAtom)
  registry.set(panelSheetAtom, null)
  if (shown?.panel) panelType(shown.offered.kind).end(connection, shown.panel, shown.offered)
}

export const openPanelSheet = async (
  connection: Connection,
  registry: Registry,
  offered: OfferedPanel,
  payload: string,
  beside: string | null,
) => {
  endPanelSheet(connection, registry)
  registry.set(panelSheetAtom, { offered, panel: null, beside })
  try {
    const panel = await startedPanel(connection, offered, payload)
    registry.set(panelSheetAtom, { offered, panel, beside })
  } catch (error) {
    registry.set(panelSheetAtom, { offered, panel: null, beside, problem: failure(error) })
  }
}
