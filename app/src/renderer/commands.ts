import { Schema } from "effect"
import { Command, type Sheet } from "../generated/mozaic_ui.ts"
import type { OfferedContribution } from "../generated/mozaic_window.ts"
import type { HelpItem } from "../main/help.ts"
import { decodedTables } from "./contributions.ts"
import { askSheet, runSheet } from "./scratch.ts"

export type Step =
  | {
      readonly kind: "ask"
      readonly placeholder: string
      readonly finish: (text: string) => Promise<string | undefined>
    }
  | { readonly kind: "choices"; readonly entries: readonly Entry[] }

export type Entry = {
  readonly key: string
  readonly group: string
  readonly label: string
  readonly detail: string
  readonly pkg?: string
  readonly alternate?: string
  readonly enter?: string
  readonly marks?: { readonly label: readonly number[]; readonly detail: readonly number[] }
  readonly run: (alternate: boolean) => unknown
  readonly next?: () => Promise<Step>
}

const COMMAND = "command/"

export const commandKey = (pkg: string, id: string) => `${COMMAND}${pkg}/${id}`

export const isCommandKey = (key: string) => key.startsWith(COMMAND)

const decodeCommand = Schema.decodeUnknownSync(Command)

export type Offered = { readonly pkg: string; readonly command: Command }

export const offeredCommands = (tables: readonly OfferedContribution[]): readonly Offered[] =>
  decodedTables(tables, decodeCommand).map(({ pkg, value }) => ({ pkg, command: value }))

export const helpItems = (offered: readonly Offered[]): readonly HelpItem[] =>
  offered
    .filter(({ command }) => command.help === true)
    .map(({ pkg, command }) => ({ command: commandKey(pkg, command.id), label: command.label }))

export const commandPayload = (command: Command, here: string, fields: Readonly<Record<string, unknown>>): string =>
  JSON.stringify({
    ...JSON.parse(command.payload ?? "{}"),
    ...(command.here ? JSON.parse(here) : {}),
    ...fields,
  })

export const ASK_OR_RUN = "Ask or run"

const RUN_KEY = "ask-or-run/run"

export const askingEntries = (
  text: string,
  folder: string,
  shown: string,
  open: (sheet: Sheet, keeping: boolean) => unknown,
): readonly Entry[] => [
  {
    key: "ask-or-run/ask",
    group: ASK_OR_RUN,
    label: `Ask your agent: ${text}`,
    detail: shown,
    enter: "asks your agent",
    alternate: "keeps the answer as a panel",
    run: (keeping) => open(askSheet(text, folder), keeping),
  },
  {
    key: RUN_KEY,
    group: ASK_OR_RUN,
    label: `Run in a shell: ${text}`,
    detail: shown,
    alternate: "keeps it as a panel",
    run: (keeping) => open(runSheet(text, folder), keeping),
  },
]

export const fileQuery = (text: string): string | null => {
  const said = text.trim()
  return said.startsWith("/") ? said.slice(1) : null
}

export const filesWithAsking = (files: readonly Entry[], asking: readonly Entry[], text: string): readonly Entry[] => {
  const running = text.trim().length > 1 ? asking.filter(({ key }) => key === RUN_KEY) : []
  return [...files, ...running]
}

export const matching = (entries: readonly Entry[], query: string) => {
  const wanted = query.trim().toLowerCase()
  if (wanted === "") return entries
  return entries.filter(({ label, detail }) => `${label} ${detail}`.toLowerCase().includes(wanted))
}

export const grouped = (entries: readonly Entry[]) => {
  const groups = new Map<string, Entry[]>()
  for (const entry of entries) {
    const group = groups.get(entry.group)
    if (group) group.push(entry)
    else groups.set(entry.group, [entry])
  }
  return [...groups].map(([group, entries]) => ({ group, entries }))
}
