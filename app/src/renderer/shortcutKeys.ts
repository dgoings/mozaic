import { isShortcuts, keysFor, type MenuCommand, type Shortcuts, SPLITS } from "../main/shortcuts.ts"
import { type Pressed, plainKeyOf } from "./keys.ts"

const MODIFIERS: readonly (readonly [string, string, readonly string[]])[] = [
  ["Ctrl", "⌃", ["Ctrl", "Control"]],
  ["Alt", "⌥", ["Alt", "Option"]],
  ["Shift", "⇧", ["Shift"]],
  ["CmdOrCtrl", "⌘", ["CmdOrCtrl", "CommandOrControl", "Cmd", "Command", "Meta"]],
]

const NAMED: Readonly<Record<string, string>> = {
  Left: "←",
  Right: "→",
  Up: "↑",
  Down: "↓",
  Tab: "⇥",
  Return: "↩",
  Space: "Space",
  Backspace: "⌫",
  Delete: "⌦",
}

const CODES: Readonly<Record<string, string>> = {
  ArrowLeft: "Left",
  ArrowRight: "Right",
  ArrowUp: "Up",
  ArrowDown: "Down",
  Tab: "Tab",
  Enter: "Return",
  Space: "Space",
  Backspace: "Backspace",
  Delete: "Delete",
}

const parts = (keys: string) => {
  const all = keys.split("+").filter(Boolean)
  const key = all.at(-1) ?? ""
  const held = new Set(
    all.slice(0, -1).flatMap((part) => MODIFIERS.filter(([, , names]) => names.includes(part)).map(([name]) => name)),
  )
  return { key, held }
}

export const shownKeys = (keys: string) => {
  if (keys === "") return "None"
  const { key, held } = parts(keys)
  return `${MODIFIERS.flatMap(([name, symbol]) => (held.has(name) ? [symbol] : [])).join("")}${NAMED[key] ?? key}`
}

export const sameKeys = (one: string, other: string) => one !== "" && shownKeys(one) === shownKeys(other)

export const recorded = (event: Pick<Pressed, "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">) => {
  const functionKey = /^F[0-9]{1,2}$/.test(event.code)
  const key = CODES[event.code] ?? plainKeyOf(event.code) ?? (functionKey ? event.code : undefined)
  if (key === undefined) return null
  const held = [
    event.ctrlKey && "Ctrl",
    event.altKey && "Alt",
    event.shiftKey && "Shift",
    event.metaKey && "CmdOrCtrl",
  ].filter((part) => typeof part === "string")
  const commanding = event.ctrlKey || event.altKey || event.metaKey || functionKey
  return commanding ? [...held, key].join("+") : null
}

export const clashes = (commands: readonly MenuCommand[], chosen: Shortcuts, command: MenuCommand) => {
  const keys = keysFor(command, chosen)
  return commands.filter((other) => other !== command && sameKeys(keysFor(other, chosen), keys))
}

export const shortcutsIn = (values: unknown): Shortcuts => {
  const held = typeof values === "object" && values !== null && "shortcuts" in values ? values.shortcuts : undefined
  return isShortcuts(held) ? held : {}
}

export const stilled = (commands: readonly MenuCommand[]): Shortcuts =>
  Object.fromEntries(commands.map(({ command }) => [command, ""]))

export const splitKeysIn = (chosen: Shortcuts): Readonly<Record<string, string>> =>
  Object.fromEntries(
    SPLITS.map((each) => [each.command, keysFor(each, chosen) === "" ? "" : shownKeys(keysFor(each, chosen))]),
  )

export const withKeys = (name: string, keys: string | undefined) => (keys ? `${name} (${keys})` : name)
