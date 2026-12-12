import { type Kept, keptOf, withKept } from "./kept.ts"

export type Scroll = { readonly top: number; readonly left: number }

export type Cursor = { readonly path: string; readonly anchor: number; readonly head: number }

export type Memory = {
  readonly scrolls?: Readonly<Record<string, Scroll>>
  readonly cursor?: Cursor
  readonly scale?: number
}

export type Memories = Kept<Memory>

export type Storing = Pick<Storage, "getItem" | "setItem">

const STORED = "mozaic-panel-memory"

const SAVE_AFTER_MS = 250

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value)

const isScroll = (value: unknown): value is Scroll =>
  isRecord(value) && Number.isFinite(value.top) && Number.isFinite(value.left)

const isCursor = (value: unknown): value is Cursor =>
  isRecord(value) && typeof value.path === "string" && Number.isInteger(value.anchor) && Number.isInteger(value.head)

const memoryFrom = (value: unknown): Memory | undefined => {
  if (!isRecord(value)) return undefined
  const scrolls = isRecord(value.scrolls)
    ? Object.fromEntries(Object.entries(value.scrolls).filter(([, each]) => isScroll(each)))
    : {}
  const scale = typeof value.scale === "number" && Number.isFinite(value.scale) ? value.scale : undefined
  const memory: Memory = {
    ...(Object.keys(scrolls).length > 0 ? { scrolls: scrolls as Record<string, Scroll> } : {}),
    ...(isCursor(value.cursor) ? { cursor: value.cursor } : {}),
    ...(scale !== undefined && scale !== 1 ? { scale } : {}),
  }
  return Object.keys(memory).length === 0 ? undefined : memory
}

export const decoded = (stored: string | null): Memories => {
  try {
    const value: unknown = stored === null ? null : JSON.parse(stored)
    if (!isRecord(value)) return {}
    return Object.fromEntries(
      Object.entries(value).flatMap(([panel, each]) => {
        const memory = memoryFrom(each)
        return memory === undefined ? [] : [[panel, memory] as const]
      }),
    )
  } catch {
    return {}
  }
}

export const encoded = (memories: Memories) => JSON.stringify(memories)

export const remembered = (memories: Memories, panel: string, patch: Memory): Memories => {
  const had = memories[panel] ?? {}
  const next = memoryFrom({ ...had, ...patch, scrolls: { ...had.scrolls, ...patch.scrolls } })
  return withKept(memories, panel, next)
}

export type PanelMemory = {
  readonly recall: (panel: string) => Memory
  readonly remember: (panel: string, patch: Memory) => void
  readonly forgetOutside: (live: readonly string[]) => void
  readonly subscribe: (listener: () => void) => () => void
  readonly flush: () => void
}

export const panelMemory = (storage: Storing): PanelMemory => {
  let memories = decoded(storage.getItem(STORED))
  let waiting: ReturnType<typeof setTimeout> | undefined
  const listeners = new Set<() => void>()
  const flush = () => {
    clearTimeout(waiting)
    waiting = undefined
    storage.setItem(STORED, encoded(memories))
  }
  const changed = () => {
    waiting ??= setTimeout(flush, SAVE_AFTER_MS)
    for (const listener of listeners) listener()
  }
  return {
    recall: (panel) => memories[panel] ?? {},
    remember: (panel, patch) => {
      const next = remembered(memories, panel, patch)
      if (JSON.stringify(next[panel]) === JSON.stringify(memories[panel])) return
      memories = next
      changed()
    },
    forgetOutside: (live) => {
      const next = keptOf(memories, live)
      if (Object.keys(next).length === Object.keys(memories).length) return
      memories = next
      changed()
    },
    subscribe: (listener) => {
      listeners.add(listener)
      return () => {
        listeners.delete(listener)
      }
    },
    flush,
  }
}
