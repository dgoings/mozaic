import { RegistryContext, useAtomValue } from "@effect/atom-react"
import { useContext, useMemo } from "react"
import {
  focusedPanelAtom,
  keeperAtom,
  keysAtom,
  listed,
  offeredPanelsAtom,
  revealAtom,
  workspacesAtom,
} from "./atoms.ts"
import type { Entry } from "./commands.ts"
import type { Connection } from "./connection.ts"
import { useFileListing } from "./fileListing.ts"
import { candidatesIn, type Found, rankFiles, recentFiles } from "./fileSearch.ts"
import { useHeld } from "./held.ts"
import { FILE } from "./kinds.ts"
import { openPayload, startedPanel } from "./panels.ts"

export const FILES = "Files"

const NO_FOLDERS = "Add a folder to this workspace to search its files."
const LOOKING = "Looking through this workspace's folders…"
const NO_FILES = "No file in this workspace's folders matches."

export type FileEntries = { readonly entries: readonly Entry[]; readonly note: string | undefined }

export const useFileEntries = (
  connection: Connection,
  workspace: string | null,
  wanted: string | null,
): FileEntries => {
  const registry = useContext(RegistryContext)
  const found = listed(useHeld(useAtomValue(workspacesAtom))).find((each) => each.workspace === workspace)
  const offered = useAtomValue(offeredPanelsAtom).get(FILE)
  const keys = useAtomValue(keysAtom)
  const focused = useAtomValue(focusedPanelAtom)
  const folders = found?.folders ?? []
  const panels = found?.panels ?? []
  const { listed: files, loading, problem } = useFileListing(connection, folders, wanted !== null)
  const candidates = useMemo(() => candidatesIn(files), [files])

  const open = async (path: string): Promise<string | undefined> => {
    const panel = panels.find((each) => each.kind === FILE && keys.get(each.panel) === path)
    if (panel) {
      registry.set(revealAtom, { panel: panel.panel, tab: false })
      return undefined
    }
    const keeper = registry.get(keeperAtom)
    if (!offered || keeper === null) return "Open a workspace to keep a file in"
    await keeper(await startedPanel(connection, offered, openPayload(offered, path)), FILE)
    return undefined
  }

  const ranked = useMemo(
    () => (wanted === null ? [] : rankFiles(candidates, wanted, recentFiles(panels, keys, focused))),
    [candidates, wanted, panels, keys, focused],
  )
  const shown = ranked.map(entryFor(open))

  if (wanted === null) return { entries: [], note: undefined }
  if (folders.length === 0) return { entries: [], note: NO_FOLDERS }
  if (shown.length > 0) return { entries: shown, note: problem }
  return { entries: [], note: problem ?? (loading ? LOOKING : NO_FILES) }
}

const entryFor =
  (open: (path: string) => Promise<string | undefined>) =>
  ({ path, name, folder, nameMarks, folderMarks }: Found): Entry => ({
    key: `file/${path}`,
    group: FILES,
    label: name,
    detail: folder,
    marks: { label: nameMarks, detail: folderMarks },
    enter: "opens it",
    run: () => open(path),
  })
