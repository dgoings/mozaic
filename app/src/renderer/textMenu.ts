import type { Selection } from "../generated/mozaic_ui.ts"
import type { Edit } from "../main/edits.ts"
import { bareSelection } from "./selections.ts"

type Point = { readonly x: number; readonly y: number }

export type TargetText = { readonly key: string; readonly text: () => Promise<string> }

export type MenuAction = {
  readonly label: string
  readonly run: () => void
  readonly icon?: string | null
  readonly description?: string | null
  readonly current?: boolean
  readonly target?: TargetText
}

export type Heading = { readonly name: string; readonly detail: string | null }

export type MenuGroup = {
  readonly label: string
  readonly choices: readonly MenuAction[]
  readonly heading?: Heading | null
}

export type MenuChoice = MenuAction | MenuGroup

export type MenuRule = { readonly rule: true }

export const RULE: MenuRule = { rule: true }

export type MenuEntry = MenuChoice | MenuRule

export const isRule = (entry: MenuEntry): entry is MenuRule => "rule" in entry

export type GroupedAction = MenuAction & { readonly group: string | null }

export type Item =
  | {
      readonly kind: "edit"
      readonly edit: Edit
      readonly label: string
      readonly keys: string
      readonly enabled: boolean
    }
  | (MenuAction & { readonly kind: "action"; readonly enabled?: boolean })
  | { readonly kind: "separator"; readonly name: string }
  | {
      readonly kind: "submenu"
      readonly label: string
      readonly items: readonly Item[]
      readonly heading?: Heading | null
    }

export type TextMenu = {
  readonly at: Point
  readonly label: string
  readonly items: readonly Item[]
  readonly edit?: (edit: Edit) => void
}

export const grouped = (actions: readonly GroupedAction[], heading: Heading | null = null): readonly MenuChoice[] => {
  const groups = new Map<string, MenuAction[]>()
  const loose: MenuAction[] = []
  for (const { group, ...action } of actions) {
    if (group === null) loose.push(action)
    else groups.set(group, [...(groups.get(group) ?? []), action])
  }
  return [...loose, ...[...groups].map(([label, choices]) => ({ label, choices, heading }))]
}

const actionItem = (action: MenuAction): Item => ({ kind: "action", ...action })

export const choiceItems = (choices: readonly MenuChoice[]): readonly Item[] =>
  choices.map((choice) =>
    "choices" in choice
      ? { kind: "submenu", label: choice.label, items: choice.choices.map(actionItem), heading: choice.heading }
      : actionItem(choice),
  )

export const iconed = (items: readonly (Item | MenuAction)[]) =>
  items.some((item) => "icon" in item && item.icon != null)

const TARGET = "{target}"

export const wantsTarget = (description: string) => description.includes(TARGET)

export const filledDescription = (description: string, target: string) => description.replaceAll(TARGET, target)

export const separated = (name: string, items: readonly Item[]): readonly Item[] =>
  items.length > 0 ? [{ kind: "separator", name }, ...items] : []

export type Editable = { readonly [edit in Edit]: boolean }

export const editItems = (can: Editable): readonly Item[] => [
  { kind: "edit", edit: "cut", label: "Cut", keys: "⌘X", enabled: can.cut },
  { kind: "edit", edit: "copy", label: "Copy", keys: "⌘C", enabled: can.copy },
  { kind: "edit", edit: "paste", label: "Paste", keys: "⌘V", enabled: can.paste },
  { kind: "separator", name: "all" },
  { kind: "edit", edit: "selectAll", label: "Select All", keys: "⌘A", enabled: can.selectAll },
]

type Offered = { readonly editable: boolean; readonly selected: boolean; readonly choices: readonly MenuChoice[] }

export const textMenuItems = ({ editable, selected, choices }: Offered): readonly Item[] => [
  ...editItems({ cut: editable && selected, copy: selected, paste: editable, selectAll: true }),
  ...separated("actions", choiceItems(choices)),
]

type Viewport = {
  readonly innerWidth: number
  readonly innerHeight: number
  readonly outerHeight: number
  readonly screenX: number
  readonly screenY: number
  readonly available: { readonly left: number; readonly top: number; readonly width: number; readonly height: number }
}

export const visibleEdges = ({ innerWidth, innerHeight, outerHeight, screenX, screenY, available }: Viewport) => ({
  right: Math.min(innerWidth, available.left + available.width - screenX),
  bottom: Math.min(innerHeight, available.top + available.height - screenY - (outerHeight - innerHeight)),
})

export const pageMenuAt = (clicked: Point, zoom: number): Point => ({ x: clicked.x / zoom, y: clicked.y / zoom })

export const itemKey = (item: Item) => {
  if (item.kind === "edit") return item.edit
  if (item.kind === "separator") return `separator:${item.name}`
  return `${item.kind}:${item.label}`
}

export const usable = (item: Item) =>
  item.kind === "submenu" ||
  (item.kind === "action" && item.enabled !== false) ||
  (item.kind === "edit" && item.enabled)

export const step = (items: readonly Item[], from: number | null, by: 1 | -1) => {
  const count = items.length
  for (let moved = 1; moved <= count; moved++) {
    const at = ((from ?? (by === 1 ? -1 : count)) + by * moved + count * 2) % count
    if (usable(items[at] as Item)) return at
  }
  return null
}

const EDITABLE = "input, textarea, [contenteditable=''], [contenteditable='true']"

export const inEditable = (target: EventTarget) => target instanceof Element && target.closest(EDITABLE) !== null

const selectedIn = (target: Element) => {
  if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) {
    return target.selectionStart !== target.selectionEnd
  }
  return (getSelection()?.toString() ?? "") !== ""
}

export const panelOf = (target: Element) => target.closest<HTMLElement>("[data-panel]")?.dataset.panel ?? null

export const aboutOf = (target: Element) => target.closest<HTMLElement>("[data-about]")?.dataset.about ?? null

const LABEL_LENGTH = 80

const shortText = (element: Element) => {
  const text = (element.textContent ?? "").replace(/\s+/g, " ").trim()
  return text === "" || text.length > LABEL_LENGTH ? null : text
}

export const labelOf = (target: Element) =>
  shortText(target) ?? target.closest("[aria-label]")?.getAttribute("aria-label") ?? null

const tabOf = (target: Element) => target.closest<HTMLElement>("[data-tab]")?.dataset.tab ?? null

const pathOf = (target: Element) =>
  (
    target.closest<HTMLElement>("[data-path]") ??
    target.closest("[data-panel]")?.querySelector<HTMLElement>("[data-path]")
  )?.dataset.path ?? null

const threadKeyOf = (target: Element) => target.closest<HTMLElement>("[data-thread]")?.dataset.thread ?? null

export const clickedSelection = (target: Element, workspace: string | null): Selection | null => {
  const panel = panelOf(target) ?? tabOf(target) ?? workspace
  return panel === null
    ? null
    : {
        ...bareSelection(panel, aboutOf(target)),
        path: pathOf(target),
        title: labelOf(target),
        key: threadKeyOf(target),
      }
}

export const notOffered = (clicked: readonly MenuChoice[], offered: readonly MenuChoice[]) =>
  clicked.filter((choice) => !offered.some((each) => each.label === choice.label))

export const selectedInPanel = (target: Element): Selection | null => {
  const panel = panelOf(target)
  const text = getSelection()?.toString() ?? ""
  if (panel === null || target.closest(EDITABLE) || text.trim() === "") return null
  return { ...bareSelection(panel, aboutOf(target)), text, key: threadKeyOf(target) }
}

type ActionsFor = (selection: Selection) => readonly MenuChoice[]

const bareMenu = (clicked: Selection | null, at: Point, actionsFor: ActionsFor): TextMenu | null => {
  const choices = clicked === null ? [] : actionsFor(clicked)
  if (clicked === null || choices.length === 0) return null
  return { at, label: clicked.title === null ? "Actions" : `Actions for ${clicked.title}`, items: choiceItems(choices) }
}

const withSelected = (clicked: Selection, editable: boolean): Selection => {
  const text = editable ? "" : (getSelection()?.toString() ?? "")
  return text.trim() === "" ? clicked : { ...clicked, text }
}

export const plainMenu = (event: MouseEvent, workspace: string | null, actionsFor: ActionsFor): TextMenu | null => {
  if (event.defaultPrevented || !(event.target instanceof Element)) return null
  const at = { x: event.clientX, y: event.clientY }
  const editable = event.target.closest(EDITABLE) !== null
  const selected = selectedIn(event.target)
  const clicked = clickedSelection(event.target, workspace)
  if (!editable && !selected) return bareMenu(clicked, at, actionsFor)
  const choices = clicked === null ? [] : actionsFor(withSelected(clicked, editable))
  return { at, label: "Text", items: textMenuItems({ editable, selected, choices }) }
}

type Keyed = {
  readonly key: string
  readonly shiftKey: boolean
  readonly metaKey: boolean
  readonly altKey: boolean
  readonly ctrlKey: boolean
}

export const opensMenu = ({ key, shiftKey, metaKey, altKey, ctrlKey }: Keyed) =>
  key === "ContextMenu" || (key === "F10" && shiftKey && !metaKey && !altKey && !ctrlKey)

export const keyedMenuAt = (active: Element | null, selected: globalThis.Selection | null) => {
  const range = selected?.rangeCount ? selected.getRangeAt(0) : null
  if ((active === null || active === document.body) && range && !range.collapsed) {
    const node = range.commonAncestorContainer
    const target = node instanceof Element ? node : node.parentElement
    const box = range.getBoundingClientRect()
    return target ? { target, at: { x: box.left, y: box.bottom } } : null
  }
  if (active === null) return null
  const box = active.getBoundingClientRect()
  return { target: active, at: { x: box.left + 8, y: box.bottom } }
}
