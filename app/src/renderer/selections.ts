import type { Selection, SelectionAction } from "../generated/mozaic_ui.ts"
import type { Anchor } from "./fitted.ts"
import { START_THREAD } from "./hosts.ts"
import type { Heading } from "./textMenu.ts"

type Point = { readonly x: number; readonly y: number }

export type OfferedAction = { readonly pkg: string; readonly value: SelectionAction }

export type Picked = { readonly selection: Selection; readonly at: Point }

export type AskBox = { readonly selection: Selection; readonly anchor: Anchor; readonly offered: OfferedAction }

export type ActionRan = { readonly selection: Selection; readonly anchor: Anchor }

export type Copied = { readonly text: string; readonly selection: Selection }

export type PanelNote = { readonly panel: string; readonly text: string }

export const bareSelection = (panel: string, about: string | null = null): Selection => ({
  panel,
  path: null,
  firstLine: null,
  lastLine: null,
  text: "",
  url: null,
  title: null,
  entry: null,
  about,
  key: null,
  picture: null,
})

export const wholeFile = (panel: string, path: string, about: string | null = null): Selection => ({
  ...bareSelection(panel, about),
  path,
})

export const fileLines = (
  panel: string,
  path: string,
  text: string,
  firstLine: number | null,
  lastLine: number | null,
) => ({
  ...bareSelection(panel),
  path,
  firstLine,
  lastLine,
  text,
})

export const entrySelection = (panel: string, about: string, entry: string, title: string): Selection => ({
  ...bareSelection(panel, about),
  entry,
  title,
})

const pointsAt = ({ text, path, url, entry }: Selection) =>
  text !== "" || path !== null || url !== null || entry !== null

const actionName = (label: string) => label.trim().toLowerCase()

export const shownActions = (offered: readonly OfferedAction[], hidden: readonly string[]) => {
  const left = new Set(hidden.map(actionName))
  return left.size === 0 ? offered : offered.filter(({ value }) => !left.has(actionName(value.label)))
}

export const offeredFor = (offered: readonly OfferedAction[], selection: Selection) =>
  offered.filter(
    ({ value }) => (value.bare === true || pointsAt(selection)) && (value.captures !== true || selection.text === ""),
  )

export const threadStarter = (offered: readonly OfferedAction[], selection: Selection) =>
  selection.text.trim() === ""
    ? undefined
    : offeredFor(offered, selection).find(({ pkg, value }) => `${pkg}/${value.request}` === START_THREAD)

export const labelled = (selection: Selection, title: string | null): Selection =>
  title === null || selection.title !== null || pointsAt(selection) ? selection : { ...selection, title }

export const pastedSelection = (copied: Copied | null, pasted: string) =>
  copied !== null && copied.text === pasted ? copied.selection : undefined

export const targetsOf = (offered: readonly OfferedAction[]) => [
  ...new Map(
    offered.flatMap(({ pkg, value }) => (value.target === null ? [] : [[`${pkg}/${value.target}`, pkg] as const])),
  ),
]

const HEAD_BYTES = 10 * 1024
const TAIL_BYTES = 40 * 1024
const encoder = new TextEncoder()

const fitting = (lines: readonly string[], budget: number) => {
  let used = 0
  return lines.findIndex((line) => {
    used += encoder.encode(line).length + 1
    return used > budget
  })
}

const counted = (lines: number) => (lines === 1 ? "1 line" : `${lines} lines`)

export const trimmedText = (text: string) => {
  const lines = text.split("\n")
  while (lines.length > 0 && (lines.at(-1) ?? "").trim() === "") lines.pop()
  const fits = (from: readonly string[], budget: number) => {
    const over = fitting(from, budget)
    return over === -1 ? from.length : over
  }
  const head = fits(lines, HEAD_BYTES)
  const rest = lines.slice(head)
  const tail = fits([...rest].reverse(), TAIL_BYTES)
  const middle = rest.slice(0, rest.length - tail)
  const first = middle[0]
  const last = middle.at(-1)
  if (first === undefined || last === undefined) return lines.join("\n")
  return [
    ...lines.slice(0, head),
    ...(head === 0 ? [`${first.slice(0, HEAD_BYTES)}…`] : []),
    `… ${counted(middle.length)} cut …`,
    ...(tail === 0 ? [`…${last.slice(-TAIL_BYTES)}`] : []),
    ...rest.slice(rest.length - tail),
  ].join("\n")
}

export const pageSelection = (panel: string, about: string, url: string, title: string, text: string): Selection => ({
  ...bareSelection(panel, about),
  url,
  title: title === "" ? null : title,
  text,
})

const PREVIEW_LINES = 4

const fileName = (path: string) => path.split("/").filter(Boolean).at(-1) ?? path

const linesOf = (first: number | null, last: number | null) => {
  if (first !== null && last !== null && first !== last) return `lines ${first}–${last}`
  const line = first ?? last
  return line === null ? null : `line ${line}`
}

const hostOf = (url: string) => {
  try {
    return new URL(url).host || url
  } catch {
    return url
  }
}

const shownText = (text: string) => text.replace(/\s+$/, "")

export const headingOf = (selection: Selection): Heading | null => {
  const { path, url, title, entry, text } = selection
  if (path !== null) return { name: fileName(path), detail: linesOf(selection.firstLine, selection.lastLine) }
  if (url !== null) return title ? { name: title, detail: hostOf(url) } : { name: hostOf(url), detail: null }
  if (entry !== null && title) return { name: title, detail: null }
  const lines = shownText(text).split("\n").length
  if (text.trim() !== "") return { name: "Selected text", detail: lines > 1 ? counted(lines) : null }
  return title ? { name: title, detail: null } : null
}

export const headingText = ({ name, detail }: Heading) => (detail === null ? name : `${name} · ${detail}`)

export const previewOf = (selection: Selection) => {
  const lines = shownText(selection.text).split("\n")
  if (selection.text.trim() === "") return null
  const shown = lines.slice(0, PREVIEW_LINES)
  return lines.length > PREVIEW_LINES ? [...shown, "…"].join("\n") : shown.join("\n")
}
