import { RegistryContext, useAtomSet, useAtomValue } from "@effect/atom-react"
import { type ReactNode, useContext, useLayoutEffect, useRef, useState } from "react"
import type { Workspace } from "../generated/mozaic_workspace.ts"
import {
  keysAtom,
  newPanelAtom,
  type OfferedPanel,
  offeredPanelsAtom,
  recentPanelKindsAtom,
  settingsDialogAtom,
} from "./atoms.ts"
import { chooseFile } from "./bridge.ts"
import type { Point, Rect } from "./canvas.ts"
import type { Connection } from "./connection.ts"
import { IncludePicker, type Making, PICKER } from "./IncludePicker.tsx"
import { NameField } from "./NameField.tsx"
import { newPanelEntries, rememberedKinds } from "./newPanelMenu.ts"
import { hereFor, includeAt, newOfferedPanel, newPanelLabel, openPayload, useLaying } from "./panels.ts"
import { adding, type Pooled } from "./pool.ts"
import { openPanelSheet } from "./sheets.ts"
import type { MenuAction, MenuRule } from "./textMenu.ts"
import { useHere } from "./useHere.ts"

const EDGE = 8

type Bounds = () => { readonly w: number; readonly h: number }

function AskBox({ at, bounds, children }: { at: Point; bounds: Bounds; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null)
  const [place, setPlace] = useState(at)
  useLayoutEffect(() => {
    const size = box.current?.getBoundingClientRect()
    if (!size) return
    const { w, h } = bounds()
    setPlace({
      x: Math.max(EDGE, Math.min(at.x, w - size.width - EDGE)),
      y: Math.max(EDGE, Math.min(at.y, h - size.height - EDGE)),
    })
  }, [at, bounds])
  return (
    <div ref={box} className="option-menu canvas-menu" style={{ left: place.x, top: place.y }}>
      {children}
    </div>
  )
}

type Overlay =
  | { readonly kind: "asking"; readonly at: Point; readonly place: Rect; readonly offered: OfferedPanel }
  | { readonly kind: "include"; readonly at: Point; readonly place: Rect; readonly only?: string }

type Params = {
  connection: Connection
  workspace: Workspace
  workspaces: readonly Workspace[]
  bounds: Bounds
  onMade: (panel: string) => void
  onProblem: (problem: string | undefined) => void
  onCancel?: () => void
}

export type NewPanelFlow = {
  readonly entries: (at: Point, place: Rect) => readonly (MenuAction | MenuRule)[]
  readonly include: (at: Point, place: Rect) => void
  readonly overlay: ReactNode
}

export const useNewPanel = ({
  connection,
  workspace,
  workspaces,
  bounds,
  onMade,
  onProblem,
  onCancel,
}: Params): NewPanelFlow => {
  const registry = useContext(RegistryContext)
  const laying = useLaying(connection)
  const id = workspace.workspace
  const here = useHere(workspace)
  const policies = useAtomValue(newPanelAtom)
  const offeredPanels = useAtomValue(offeredPanelsAtom)
  const keys = useAtomValue(keysAtom)
  const recent = useAtomValue(recentPanelKindsAtom)
  const setRecentKinds = useAtomSet(recentPanelKindsAtom)
  const setDialog = useAtomSet(settingsDialogAtom)
  const [overlay, setOverlay] = useState<Overlay>()

  const failed = (error: unknown) => onProblem(error instanceof Error ? error.message : String(error))
  const policyOf = (kind: string) => policies.get(kind) ?? "alwaysNew"

  const picking = (at: Point) => {
    const { w, h } = bounds()
    return {
      x: Math.max(EDGE, Math.min(at.x, w - PICKER.w - EDGE)),
      y: Math.max(EDGE, Math.min(at.y, h - PICKER.h - EDGE)),
    }
  }

  const includeHere = ({ panel, kind }: Pooled, place: Rect) => {
    setOverlay(undefined)
    onProblem(undefined)
    includeAt(laying, id, panel, kind, place).then(() => onMade(panel), failed)
  }

  const makePanel = (offered: OfferedPanel, place: Rect, answer: string | null) => {
    const plan =
      policyOf(offered.kind) === "oneShared"
        ? adding(
            "oneShared",
            workspaces,
            id,
            offered.kind,
            ({ panel }) => answer === null || keys.get(panel) === answer,
          )
        : null
    if (plan?.kind === "here") return onMade(plan.panel)
    if (plan?.kind === "include") return includeHere(plan.panel, place)
    const payload = openPayload(offered, answer, hereFor(offered, here))
    return newOfferedPanel(laying, id, offered, payload, place).then(onMade, failed)
  }

  const askAndMake = (offered: OfferedPanel, at: Point, place: Rect) => {
    setOverlay(undefined)
    const { ask } = offered.panel
    if (ask === null) return makePanel(offered, place, null)
    if (ask.pick === null) return setOverlay({ kind: "asking", at, place, offered })
    chooseFile(ask.pick).then((answer) => (answer === null ? undefined : makePanel(offered, place, answer)), failed)
  }

  const start = (offered: OfferedPanel, at: Point, place: Rect) => {
    setOverlay(undefined)
    onProblem(undefined)
    setRecentKinds(rememberedKinds(recent, offered.kind))
    if (offered.panel.sheet === true) {
      const payload = openPayload(offered, null, hereFor(offered, here))
      return void openPanelSheet(connection, registry, offered, payload, null)
    }
    const policy = policyOf(offered.kind)
    if (policy === "newOrExisting" && adding(policy, workspaces, id, offered.kind, () => true).kind === "pick") {
      return setOverlay({ kind: "include", at: picking(at), place, only: offered.kind })
    }
    askAndMake(offered, at, place)
  }

  const making = (kind: string, at: Point, place: Rect): Making | undefined => {
    const offered = offeredPanels.get(kind)
    return offered && { kind, label: newPanelLabel(offered.panel), make: () => askAndMake(offered, at, place) }
  }

  const entries = (at: Point, place: Rect) =>
    newPanelEntries(
      offeredPanels,
      recent,
      (offered) => start(offered, at, place),
      () => setDialog({ query: "new panel" }),
    )

  const shown = overlay && (
    <>
      {overlay.kind === "asking" && (
        <AskBox at={overlay.at} bounds={bounds}>
          <NameField
            initial=""
            asking
            placeholder={overlay.offered.panel.ask?.placeholder}
            onDone={(text) => {
              setOverlay(undefined)
              makePanel(overlay.offered, overlay.place, text)
            }}
            onCancel={() => {
              setOverlay(undefined)
              onCancel?.()
            }}
          />
        </AskBox>
      )}
      {overlay.kind === "include" && (
        <IncludePicker
          workspaces={workspaces}
          here={workspace}
          at={overlay.at}
          making={overlay.only === undefined ? undefined : making(overlay.only, overlay.at, overlay.place)}
          onPick={(pooled) => includeHere(pooled, overlay.place)}
          onClose={() => setOverlay(undefined)}
        />
      )}
    </>
  )

  return {
    entries,
    include: (at, place) => setOverlay({ kind: "include", at: picking(at), place }),
    overlay: shown,
  }
}
