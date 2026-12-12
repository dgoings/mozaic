import { useSyncExternalStore } from "react"
import { panelMemory } from "./panelMemory.ts"

export const kept = panelMemory(sessionStorage)

addEventListener("pagehide", kept.flush)

addEventListener("beforeunload", kept.flush)

export const listKey = (workspace: string) => `list:${workspace}`

export const useTextScale = (panel: string) => useSyncExternalStore(kept.subscribe, () => kept.recall(panel).scale ?? 1)
