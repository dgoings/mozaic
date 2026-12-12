export type Entry = { readonly url: string; readonly title: string; readonly pageState?: string }

export type History = { readonly entries: readonly Entry[]; readonly index: number }

const kept = new Map<string, History>()

export const remember = (key: string, entries: readonly Entry[], index: number) => {
  if (entries.length === 0) return
  kept.set(key, { entries, index: Math.min(Math.max(index, 0), entries.length - 1) })
}

export const recall = (key: string) => kept.get(key)

const SEPARATOR = "#"

export const streamOf = (key: string) => key.split(SEPARATOR)[0] ?? key

export const forgetOutside = (live: ReadonlySet<string>) => {
  for (const key of kept.keys()) if (!live.has(streamOf(key))) kept.delete(key)
}
