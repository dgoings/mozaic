import type { MenuEntry, MenuGroup } from "../generated/mozaic_ui.ts"

export type Folds = Readonly<Record<string, boolean>>

export type MenuRow = { readonly entry: MenuEntry; readonly at: number }

export type MenuSection = {
  readonly group: MenuGroup
  readonly count: number
  readonly folded: boolean
  readonly collapsible: boolean
  readonly headAt: number | undefined
  readonly rows: readonly MenuRow[]
}

export type MenuItem =
  | { readonly kind: "group"; readonly group: MenuGroup }
  | { readonly kind: "row"; readonly group: MenuGroup; readonly entry: MenuEntry }

export type Chosen = { readonly text: string; readonly hint: string | null }

const OPEN_BY_DEFAULT: readonly string[] = ["This project", "Yours", "Mozaic"]

const STORED_FOLDS = "mozaic-skill-folds"

export const menuWanted = (text: string) => /^\/\S*$/.test(text)

export const searching = (text: string) => text.trim().replace(/^\/+/, "") !== ""

export const arrowsFold = (text: string, start: number, end: number) =>
  start === end && end === text.length && !searching(text)

export const isFolded = (folds: Folds, title: string) => folds[title] ?? !OPEN_BY_DEFAULT.includes(title)

export const sectioned = (groups: readonly MenuGroup[], folds: Folds, searched: boolean): readonly MenuSection[] => {
  let at = 0
  return groups.map((group) => {
    const folded = !searched && isFolded(folds, group.title)
    const headAt = folded ? at++ : undefined
    const rows = folded ? [] : group.entries.map((entry) => ({ entry, at: at++ }))
    return { group, count: group.entries.length, folded, collapsible: !searched, headAt, rows }
  })
}

export const itemAt = (sections: readonly MenuSection[], at: number): MenuItem | undefined => {
  for (const { group, headAt, rows } of sections) {
    if (headAt === at) return { kind: "group", group }
    const row = rows.find((each) => each.at === at)
    if (row) return { kind: "row", group, entry: row.entry }
  }
  return undefined
}

export const itemCount = (sections: readonly MenuSection[]) =>
  sections.reduce((sum, { headAt, rows }) => sum + rows.length + (headAt === undefined ? 0 : 1), 0)

export const folding = (folds: Folds, title: string, folded: boolean): Folds => ({ ...folds, [title]: folded })

export const foldingAll = (groups: readonly MenuGroup[], folds: Folds): Folds => {
  const folded = groups.some((group) => !isFolded(folds, group.title))
  return { ...folds, ...Object.fromEntries(groups.map((group) => [group.title, folded])) }
}

export const afterFolding = (folds: Folds, groups: readonly MenuGroup[], title: string, folded: boolean) => {
  const next = folding(folds, title, folded)
  const sections = sectioned(groups, next, false)
  const section = sections.find((each) => each.group.title === title)
  return { folds: next, at: section?.headAt ?? section?.rows[0]?.at ?? 0 }
}

export const shownName = (group: MenuGroup, entry: MenuEntry) =>
  entry.name.startsWith(`/${group.title}:`) ? `/${entry.name.slice(group.title.length + 2)}` : entry.name

export const decodedFolds = (stored: string | null): Folds => {
  try {
    const value: unknown = stored === null ? null : JSON.parse(stored)
    if (typeof value !== "object" || value === null || Array.isArray(value)) return {}
    return Object.fromEntries(Object.entries(value).filter(([, each]) => typeof each === "boolean"))
  } catch {
    return {}
  }
}

export const readFolds = (storage: Pick<Storage, "getItem">) => decodedFolds(storage.getItem(STORED_FOLDS))

export const saveFolds = (storage: Pick<Storage, "setItem">, folds: Folds) =>
  storage.setItem(STORED_FOLDS, JSON.stringify(folds))

export const stepped = (at: number, step: 1 | -1, count: number) => (count === 0 ? 0 : (at + step + count) % count)

export const chosen = (entry: MenuEntry): Chosen => ({ text: `${entry.name} `, hint: entry.hint })

export const hintAfter = (text: string, last: Chosen | undefined) =>
  last !== undefined && last.hint !== null && last.text === text ? last.hint : null
