import { useAtomValue } from "@effect/atom-react"
import type { Workspace } from "../generated/mozaic_workspace.ts"
import { aboutAtom, focusedPanelAtom, frontAtom, openedAtom } from "./atoms.ts"
import { useHeld } from "./held.ts"
import { encodeHere, hereOf } from "./here.ts"
import { home } from "./home.ts"
import { panelTitle } from "./panelTypes.tsx"

export const useHere = (workspace: Workspace | undefined, chosen: string | null = null) => {
  const abouts = useAtomValue(aboutAtom)
  const front = useAtomValue(frontAtom)
  const focused = useAtomValue(focusedPanelAtom)
  const opened = useHeld(useAtomValue(openedAtom))
  const current = opened && "value" in opened ? opened.value : null
  const shown = workspace !== undefined && workspace.workspace === current ? front : []
  return encodeHere(hereOf(workspace, { abouts, front: shown, focused, titleOf: panelTitle }, chosen, home))
}
