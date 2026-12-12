import { RegistryContext, useAtomSet, useAtomValue } from "@effect/atom-react"
import { Effect, Option } from "effect"
import { AsyncResult } from "effect/reactivity"
import { type KeyboardEvent, useContext, useEffect, useEffectEvent, useId, useRef, useState } from "react"
import { createPortal } from "react-dom"
import type { Command, Entry as MenuEntry } from "../generated/mozaic_ui.ts"
import { PALETTE } from "./apps.ts"
import {
  aboutAtom,
  choicesAtom,
  commandTablesAtom,
  focusedPanelAtom,
  frontAtom,
  keysAtom,
  listed,
  offeredPanelsAtom,
  openedAtom,
  presetsAtom,
  revealAtom,
  type SettingsPlace,
  scratchAtom,
  settingsDialogAtom,
  settingsTabTablesAtom,
  themeChoiceAtom,
  themesAtom,
  workspacesAtom,
} from "./atoms.ts"
import { chooseFile } from "./bridge.ts"
import {
  askingEntries,
  commandKey,
  commandPayload,
  type Entry,
  fileQuery,
  filesWithAsking,
  grouped,
  matching,
  offeredCommands,
  type Step,
} from "./commands.ts"
import type { Connection } from "./connection.ts"
import { useReturnsFocus } from "./focus.ts"
import { useHeld } from "./held.ts"
import { frontOf } from "./here.ts"
import { home } from "./home.ts"
import { CANVAS, WORKSPACE } from "./kinds.ts"
import { Marked } from "./Marked.tsx"
import { tilde } from "./output.ts"
import { useShowPanel } from "./PanelChip.tsx"
import { applyPreset } from "./Presets.tsx"
import { Problem } from "./Problem.tsx"
import { Here } from "./panel.ts"
import { hereFor, newOfferedPanel, newPanelLabel, openPayload, openWorkspace, useLaying } from "./panels.ts"
import { kindName, panelTitle } from "./panelTypes.tsx"
import { merged } from "./places.ts"
import { answered, entriesAnswered, failure, requested, settingsSaved } from "./requests.ts"
import { frontFile, REVEAL_IN_FILES } from "./revealInFiles.ts"
import { useCatalog } from "./Sidebar.tsx"
import { ASK_AND_RUN } from "./scratch.ts"
import { tabTitle } from "./settingsPage.ts"
import { openPanelSheet, openSheet } from "./sheets.ts"
import { useFileEntries } from "./useFileEntries.ts"
import { useHere } from "./useHere.ts"
import { useRevealInFiles } from "./useRevealInFiles.ts"

const DIALOGS: ReadonlyArray<readonly [string, SettingsPlace, string]> = [
  ["all", {}, "Settings…"],
  ["types", { query: "new panel" }, "Panel types…"],
  ["tiling", { tab: WORKSPACE }, "Tab layout…"],
  ["rail", { tab: WORKSPACE, query: "rail" }, "Rail buttons…"],
]

const useCurrentWorkspace = () => {
  const opened = useHeld(useAtomValue(openedAtom))
  return opened && "value" in opened ? opened.value : null
}

const useCommandEntries = (connection: Connection, onShowApp: (app: string) => void): readonly Entry[] => {
  const laying = useLaying(connection)
  const registry = useContext(RegistryContext)
  const here = useContext(Here)
  const workspaces = listed(useHeld(useAtomValue(workspacesAtom)))
  const current = useCurrentWorkspace()
  const abouts = useAtomValue(aboutAtom)
  const catalog = useCatalog()
  const front = useAtomValue(frontAtom)
  const focused = useAtomValue(focusedPanelAtom)
  const themes = useAtomValue(themesAtom)
  const presets = useAtomValue(presetsAtom)
  const tabTables = useAtomValue(settingsTabTablesAtom)
  const choice = useAtomValue(themeChoiceAtom)

  const workspace = workspaces.find((each) => each.workspace === current)
  const where = useHere(workspace)
  const showPanel = useShowPanel(connection, () => undefined)

  const reachable = offeredCommands(useAtomValue(commandTablesAtom)).flatMap(({ pkg, command }) => {
    const stream =
      command.front === null ? (command.strm ?? pkg) : frontOf(workspace?.panels ?? [], front, command.front, focused)
    return stream === null ? [] : [{ pkg, command, stream }]
  })
  const inline = reachable.filter(({ command }) => command.inline === true && command.choices !== null)
  const asking = JSON.stringify(inline.map(({ pkg, command, stream }) => [stream, `${pkg}/${command.choices}`]))
  const lists = Option.getOrUndefined(AsyncResult.value(useAtomValue(choicesAtom(asking)))) ?? []

  const chosen =
    (pkg: string, stream: string, command: Command, group: string) =>
    ({ label, description, does }: MenuEntry, index: number): Entry => {
      const base = { key: `choice/${pkg}/${command.id}/${index}`, group, label, detail: description ?? "", pkg }
      const send = (request: string, payload: string) => requested({ connection, stream }, `${pkg}/${request}`, payload)
      if (does._tag === "request") return { ...base, run: () => send(does.request, does.payload) }
      if (does._tag === "ask")
        return {
          ...base,
          run: () => undefined,
          next: async () => ({
            kind: "ask",
            placeholder: does.placeholder,
            finish: (text) => send(does.request, merged(does.payload, does.field, text)),
          }),
        }
      if (does._tag === "link") return { ...base, run: () => void window.open(does.value) }
      if (does._tag === "copy") return { ...base, run: () => void navigator.clipboard.writeText(does.value) }
      if (does._tag === "copyAnswer")
        return {
          ...base,
          run: () =>
            answered({ connection, stream }, `${pkg}/${does.request}`, does.payload).then((text) =>
              navigator.clipboard.writeText(String(text)),
            ),
        }
      if (does._tag === "setting") return { ...base, run: () => settingsSaved(connection, pkg, does.value) }
      if (does._tag === "sheet")
        return {
          ...base,
          alternate: "keeps it as a panel",
          run: (keeping) => openSheet(connection, registry, pkg, does, keeping, current ?? undefined),
        }
      if (does._tag === "note")
        return { ...base, run: () => registry.set(scratchAtom, { stage: "note", title: does.value }) }
      if (does._tag === "panel") return { ...base, run: () => showPanel(does.value) }
      return { ...base, run: () => {} }
    }

  const offered = (reached: (typeof reachable)[number]): Entry[] => {
    const { pkg, command, stream } = reached
    const listing = inline.indexOf(reached)
    if (listing >= 0) return (lists[listing] ?? []).map(chosen(pkg, stream, command, command.group))
    const base = {
      key: commandKey(pkg, command.id),
      group: command.group,
      label: command.label,
      detail: command.detail ?? "",
      pkg,
    }
    const send = (fields: Readonly<Record<string, unknown>>) =>
      requested({ connection, stream }, `${pkg}/${command.request ?? ""}`, commandPayload(command, where, fields))
    const { ask, choices } = command
    if (choices !== null)
      return [
        {
          ...base,
          run: () => undefined,
          next: async () => ({
            kind: "choices",
            entries: (await entriesAnswered({ connection, stream }, `${pkg}/${choices}`)).map(
              chosen(pkg, stream, command, command.label),
            ),
          }),
        },
      ]
    if (ask !== null)
      return [
        {
          ...base,
          run: () => undefined,
          next: async () => ({
            kind: "ask",
            placeholder: ask.placeholder,
            finish: (text) => send({ [ask.field]: text }),
          }),
        },
      ]
    return [{ ...base, run: () => send({}) }]
  }

  const places: Entry[] = [
    ...workspaces.map((workspace) => ({
      key: `workspace/${workspace.workspace}`,
      group: "Workspaces",
      label: workspace.name,
      detail: workspace.workspace === current ? "Open now" : "Workspace",
      run: () => void openWorkspace(connection, workspace.workspace).catch(() => undefined),
    })),
  ]

  const offeredPanels = useAtomValue(offeredPanelsAtom)
  const panels: Entry[] = (here?.panels ?? []).map(({ panel, kind }) => ({
    key: `panel/${panel}`,
    group: `Panels in ${here?.name ?? "this workspace"}`,
    label: panelTitle(kind, abouts.get(panel)),
    detail: kindName(offeredPanels, kind),
    alternate: "opens it as a tab",
    run: (alternate) => registry.set(revealAtom, { panel, tab: alternate }),
  }))

  const making: Entry[] =
    current === null
      ? []
      : [...offeredPanels.values()].map((offered): Entry => {
          const base = {
            key: `new/${offered.kind}`,
            group: "New panel",
            label: newPanelLabel(offered.panel),
            detail: "",
          }
          const make = (answer: string | null) =>
            newOfferedPanel(laying, current, offered, openPayload(offered, answer, hereFor(offered, where))).then(
              (panel) => {
                registry.set(revealAtom, { panel, tab: false })
                return undefined
              },
              failure,
            )
          if (offered.panel.sheet === true)
            return {
              ...base,
              run: () =>
                void openPanelSheet(
                  connection,
                  registry,
                  offered,
                  openPayload(offered, null, hereFor(offered, where)),
                  null,
                ),
            }
          const { ask } = offered.panel
          if (ask === null) return { ...base, run: () => make(null) }
          const { pick } = ask
          if (pick !== null)
            return { ...base, run: () => chooseFile(pick).then((path) => (path === null ? undefined : make(path))) }
          return {
            ...base,
            run: () => undefined,
            next: async () => ({ kind: "ask", placeholder: ask.placeholder, finish: make }),
          }
        })

  const rails: Entry[] = [...catalog].flatMap(([key, item]): Entry[] => {
    if (key === PALETTE) return []
    if (item.kind === "action") {
      const detail = item.pressed === undefined ? "" : item.pressed ? "On" : "Off"
      return [{ key: `rail/${key}`, group: "Actions", label: item.title, detail, run: () => item.run(connection) }]
    }
    return [
      {
        key: `rail/${key}`,
        group: "Sidebar",
        label: `Show ${item.title}`,
        detail: "",
        run: () => onShowApp(key),
      },
    ]
  })

  const revealInFiles = useRevealInFiles()
  const focusedFile = frontFile(here?.panels ?? [], useAtomValue(focusedPanelAtom), useAtomValue(keysAtom))
  const revealing: Entry[] =
    revealInFiles === null || focusedFile === null
      ? []
      : [
          {
            key: "reveal-in-files",
            group: "Actions",
            label: REVEAL_IN_FILES,
            detail: tilde(focusedFile, home),
            run: () => revealInFiles(focusedFile),
          },
        ]

  const dialogs: Entry[] = DIALOGS.map(([key, place, label]) => ({
    key: `dialog/${key}`,
    group: "Actions",
    label,
    detail: "Settings",
    run: () => registry.set(settingsDialogAtom, place),
  }))

  const choose = (theme: string) => () =>
    void Effect.runPromise(connection.saveSetting(CANVAS, ["theme"], theme)).catch(() => undefined)
  const theming: Entry[] = [
    ...themes.map((theme) => ({
      key: `theme/${theme.id}`,
      group: "Themes",
      label: theme.name,
      detail: choice.theme === theme.id ? "In use" : theme.appearance === "dark" ? "Dark" : "Light",
      run: choose(theme.id),
    })),
    {
      key: "theme/system",
      group: "Themes",
      label: "Follow macOS",
      detail: choice.theme === "system" ? "In use" : `${choice.light} when light, ${choice.dark} when dark`,
      run: choose("system"),
    },
  ]

  const presetting: Entry[] = presets.map(({ pkg, preset }) => ({
    key: `preset/${pkg}/${preset.id}`,
    group: "Presets",
    label: preset.name,
    detail: [tabTitle(tabTables, pkg), preset.description ?? (preset.yours ? "Yours" : "")].filter(Boolean).join(" · "),
    run: () => void applyPreset(connection, pkg, preset.id),
  }))

  const sidebar = rails.filter(({ group }) => group === "Sidebar")
  const actions = rails.filter(({ group }) => group !== "Sidebar")
  const leading = reachable.filter(({ command }) => command.first === true).flatMap(offered)
  const extended = reachable.filter(({ command }) => command.first !== true).flatMap(offered)
  return [
    ...leading,
    ...places,
    ...panels,
    ...making,
    ...extended,
    ...sidebar,
    ...actions,
    ...revealing,
    ...dialogs,
    ...theming,
    ...presetting,
  ]
}

type PaletteProps = {
  readonly connection: Connection
  readonly onShowApp: (app: string) => void
  readonly folder: string
  readonly start?: string
  readonly query?: string
}

export function CommandPalette({ connection, onShowApp, folder, start, query: typed = "" }: PaletteProps) {
  const all = useCommandEntries(connection, onShowApp)
  const setState = useAtomSet(scratchAtom)
  const registry = useContext(RegistryContext)
  const current = useCurrentWorkspace()
  const [query, setQuery] = useState(typed)
  const [at, setAt] = useState(0)
  const [step, setStep] = useState<Step | null>(null)
  const [problem, setProblem] = useState<string>()
  const listing = step?.kind === "choices" ? step.entries : all
  const said = query.trim()
  const asking =
    step === null && said !== ""
      ? askingEntries(said, folder, tilde(folder, home), (sheet, keeping) =>
          openSheet(connection, registry, ASK_AND_RUN, sheet, keeping, current ?? undefined),
        )
      : []
  const wanted = step === null ? fileQuery(query) : null
  const files = useFileEntries(connection, current, wanted)
  const groups =
    step?.kind === "ask"
      ? []
      : grouped(
          wanted === null ? [...matching(listing, query), ...asking] : filesWithAsking(files.entries, asking, said),
        )
  const shown = groups.flatMap(({ entries }) => entries)
  const field = useRef<HTMLInputElement>(null)
  const list = useRef<HTMLDivElement>(null)
  const listId = useId()
  const showsList = step?.kind !== "ask"

  useEffect(() => field.current?.focus(), [])
  useReturnsFocus()

  const started = useRef(false)
  const starting = all.find(({ key }) => key === start)
  const startWith = useEffectEvent((entry: Entry) => run(entry, false))
  useEffect(() => {
    if (!starting || started.current) return
    started.current = true
    startWith(starting)
  }, [starting])

  useEffect(() => {
    if (at < 0) return
    list.current?.querySelector("[aria-selected='true']")?.scrollIntoView({ block: "nearest" })
  }, [at])

  const settle = (result: unknown) => {
    const close = () => setState((now) => (now?.stage === "picking" ? null : now))
    if (!(result instanceof Promise)) return close()
    result.then(
      (failed: unknown) => (typeof failed === "string" ? setProblem(failed) : close()),
      (error: unknown) => setProblem(failure(error)),
    )
  }

  const run = (entry: Entry, alternate: boolean) => {
    setProblem(undefined)
    if (!entry.next) return settle(entry.run(alternate))
    entry.next().then(
      (next) => {
        setStep(next)
        setQuery("")
        setAt(0)
      },
      (error: unknown) => setProblem(failure(error)),
    )
  }

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Escape") {
      if (step) setStep(null)
      else setState(null)
    }
    if (event.key === "ArrowDown") setAt((now) => Math.min(now + 1, shown.length - 1))
    if (event.key === "ArrowUp") setAt((now) => Math.max(now - 1, 0))
    if (event.key === "Enter" && step?.kind === "ask") {
      if (query.trim() !== "") settle(step.finish(query.trim()))
    } else if (event.key === "Enter" && event.metaKey && asking[0]) {
      run(asking[0], event.shiftKey)
    } else {
      const picked = shown[at]
      if (event.key === "Enter" && picked) run(picked, event.shiftKey)
    }
    if (event.key.startsWith("Arrow") || event.key === "Enter" || event.key === "Escape") event.preventDefault()
  }

  const prompt =
    step?.kind === "ask" ? step.placeholder : "Type a command, / and a file name, or a question for your agent"
  return createPortal(
    <div className="scrim" onPointerDown={(event) => event.target === event.currentTarget && setState(null)}>
      <div className="command-palette" role="dialog" aria-label="Command palette">
        <input
          ref={field}
          className="palette-search"
          role="combobox"
          aria-expanded={showsList}
          aria-controls={showsList ? listId : undefined}
          aria-activedescendant={showsList && shown[at] ? `${listId}-${at}` : undefined}
          aria-label={prompt}
          placeholder={prompt}
          value={query}
          onChange={(event) => {
            setQuery(event.currentTarget.value)
            setAt(0)
          }}
          onKeyDown={onKeyDown}
        />
        {showsList && (
          <div ref={list} id={listId} className="palette-list" role="listbox" aria-label="Commands">
            {groups.map(({ group, entries }) => (
              <div key={group} className="palette-group">
                <h3 className="slot-title">{group}</h3>
                {entries.map((entry) => {
                  const index = shown.indexOf(entry)
                  return (
                    <button
                      key={entry.key}
                      id={`${listId}-${index}`}
                      type="button"
                      tabIndex={-1}
                      role="option"
                      aria-selected={index === at}
                      className="palette-item"
                      onMouseEnter={() => setAt(index)}
                      onClick={(event) => run(entry, event.shiftKey)}
                    >
                      <span className="grow">
                        <Marked text={entry.label} marks={entry.marks?.label} />
                      </span>
                      <span className="hint palette-detail" title={entry.detail}>
                        <Marked text={entry.detail} marks={entry.marks?.detail} />
                      </span>
                    </button>
                  )
                })}
              </div>
            ))}
            {shown.length === 0 && (
              <p className="hint">
                {wanted === null
                  ? "Nothing matches. Try fewer letters, or a word for what it does, like terminal or theme."
                  : files.note}
              </p>
            )}
          </div>
        )}
        {problem && <Problem text={problem} className="palette-keys" />}
        <p className="hint palette-keys">
          {step ? (
            <>
              <kbd>⏎</kbd> {step.kind === "ask" ? "sends it" : "picks it"} · <kbd>Esc</kbd> goes back
            </>
          ) : (
            <>
              <kbd>⏎</kbd> {shown[at]?.enter ?? "runs it"}
              {shown[at]?.alternate && (
                <>
                  {" "}
                  · <kbd>⇧⏎</kbd> {shown[at]?.alternate}
                </>
              )}
              {asking[0] && shown[at] !== asking[0] && (
                <>
                  {" "}
                  · <kbd>⌘⏎</kbd> asks your agent instead
                </>
              )}
            </>
          )}
        </p>
      </div>
    </div>,
    document.body,
  )
}
