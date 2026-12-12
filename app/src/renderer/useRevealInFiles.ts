import { useAtomSet, useAtomValue } from "@effect/atom-react"
import { dockKey } from "./apps.ts"
import { appWantedAtom, filesPanelAtom, revealWantedAtom } from "./atoms.ts"

export const useRevealInFiles = (): ((path: string) => void) | null => {
  const files = useAtomValue(filesPanelAtom)
  const wantApp = useAtomSet(appWantedAtom)
  const wantReveal = useAtomSet(revealWantedAtom)
  if (files === null) return null
  return (path) => {
    wantReveal(path)
    wantApp(dockKey(files))
  }
}
