import { RegistryContext, useAtomSet, useAtomValue } from "@effect/atom-react"
import { type KeyboardEvent, type ReactNode, useContext, useEffect, useRef, useState } from "react"
import { createPortal } from "react-dom"
import {
  inFoldersAtom,
  lastAskedAtom,
  noteDraftAtom,
  noteKindsAtom,
  offeredPanelsAtom,
  pathWantedAtom,
  type ScratchState,
  scratchAtom,
  windowHooksAtom,
} from "./atoms.ts"
import { CommandPalette } from "./CommandPalette.tsx"
import type { Connection } from "./connection.ts"
import { useReturnsFocus } from "./focus.ts"
import { home } from "./home.ts"
import { useClosesFirst, useMenuCommands } from "./menu.ts"
import { tilde } from "./output.ts"
import { Problem } from "./Problem.tsx"
import { Here } from "./panel.ts"
import { panelType } from "./panelTypes.tsx"
import { answered, failure, requested } from "./requests.ts"
import { noted } from "./scratch.ts"
import { dismissSheet, keepSheet } from "./sheets.ts"
import { hooksAt, type Sent } from "./windowHooks.ts"

type Shown = Extract<ScratchState, { stage: "sheet" }>

const useFocusedPanel = () => {
  const [focused, setFocused] = useState<string>()
  useEffect(() => {
    const noted = (event: FocusEvent) => {
      const panel = event.target instanceof Element ? event.target.closest<HTMLElement>("[data-panel]") : null
      if (panel?.dataset.panel) setFocused(panel.dataset.panel)
    }
    addEventListener("focusin", noted)
    return () => removeEventListener("focusin", noted)
  }, [])
  return focused
}

const useHereCwd = () => {
  const workspace = useContext(Here)
  const inFolders = useAtomValue(inFoldersAtom(workspace?.workspace ?? ""))
  const lastAsked = useAtomValue(lastAskedAtom)
  const focused = useFocusedPanel()
  const cwdOf = (panel: string | undefined) => inFolders.find((each) => each.panel === panel)?.cwd
  return cwdOf(focused) ?? cwdOf(lastAsked) ?? inFolders.find(({ cwd }) => cwd)?.cwd ?? home
}

const useWindowHooks = (connection: Connection, seat: string) => {
  const hooks = useAtomValue(windowHooksAtom)
  const started = useRef(new Set<string>())
  useEffect(() => {
    for (const { stream, request } of hooksAt(hooks, "started")) {
      if (started.current.has(request)) continue
      started.current.add(request)
      void requested({ connection, stream }, request, "{}")
    }
  }, [connection, hooks])
  const folderChanged = JSON.stringify(hooksAt(hooks, "folderChanged"))
  useEffect(() => {
    const sent: readonly Sent[] = JSON.parse(folderChanged)
    for (const { stream, request } of sent)
      void requested({ connection, stream }, request, JSON.stringify({ cwd: seat }))
  }, [connection, folderChanged, seat])
}

type HostProps = { connection: Connection; onShowApp: (app: string) => void }

export function ScratchHost({ connection, onShowApp }: HostProps) {
  const state = useAtomValue(scratchAtom)
  const setState = useAtomSet(scratchAtom)
  const cwd = useHereCwd()
  const [seat, setSeat] = useState(cwd)
  useWindowHooks(connection, seat)
  const opening = state !== null

  useEffect(() => {
    if (opening) setSeat(cwd)
  }, [opening, cwd])

  useEffect(() => {
    const summoned = (event: globalThis.KeyboardEvent) => {
      if (!event.metaKey || event.code !== "KeyP") return
      event.preventDefault()
      event.stopPropagation()
      setState((now) => (now?.stage === "picking" ? null : { stage: "picking" }))
    }
    addEventListener("keydown", summoned, true)
    return () => removeEventListener("keydown", summoned, true)
  }, [setState])

  useMenuCommands((command) => {
    if (command === "open-file") setState({ stage: "picking", query: "/" })
  })

  if (state === null) return null
  if (state.stage === "picking")
    return (
      <CommandPalette
        key={state.query ?? ""}
        connection={connection}
        onShowApp={onShowApp}
        folder={seat}
        start={state.start}
        query={state.query}
      />
    )
  if (state.stage === "note") return <NoteSheet connection={connection} title={state.title} />
  return <SheetView connection={connection} shown={state} />
}

type SheetProps = { connection: Connection; shown: Shown }

function SheetView({ connection, shown }: SheetProps) {
  const setState = useAtomSet(scratchAtom)
  const workspace = useContext(Here)
  const registry = useContext(RegistryContext)
  const [problem, setProblem] = useState(shown.problem)
  const { pkg, sheet, panel } = shown
  const offered = useAtomValue(offeredPanelsAtom).get(sheet.panel)

  const dismiss = () => {
    if (panel) dismissSheet(connection, pkg, sheet, panel, offered)
    setState(null)
  }

  const keep = (panel: string) =>
    keepSheet(connection, registry, pkg, sheet, panel, workspace?.workspace).then(
      () => setState(null),
      (error: unknown) => setProblem(failure(error)),
    )

  return (
    <SheetFrame
      connection={connection}
      title={sheet.title}
      kind={sheet.panel}
      panel={panel}
      problem={problem}
      shell={sheet.input === null}
      onDismiss={dismiss}
    >
      {panel && (
        <button type="button" className="btn sm ghost" onClick={() => keep(panel)}>
          Keep in {workspace?.name ?? "this workspace"}
        </button>
      )}
    </SheetFrame>
  )
}

type FrameProps = {
  connection: Connection
  title: string
  kind: string
  panel: string | null
  problem: string | undefined
  shell: boolean
  onDismiss: () => void
  children?: ReactNode
}

function SheetFrame({ connection, title, kind, panel, problem, shell, onDismiss, children }: FrameProps) {
  const type = panelType(kind)
  useClosesFirst(onDismiss)
  useReturnsFocus()
  const escaped = (event: KeyboardEvent) => {
    if (event.key !== "Escape" || shell || event.defaultPrevented) return
    event.preventDefault()
    event.stopPropagation()
    onDismiss()
  }

  return createPortal(
    <section className="scratch-sheet" role="dialog" aria-label={title} onKeyDownCapture={escaped}>
      <header className="scratch-head">
        <b>{title}</b>
        <span className="grow" />
        {children}
        <button type="button" className="btn sm ghost" onClick={onDismiss}>
          Dismiss <kbd>{shell ? "⌘W" : "Esc"}</kbd>
        </button>
      </header>
      {panel ? (
        <div className="scratch-out">
          <type.Body connection={connection} panel={panel} kind={kind} focused={true} />
        </div>
      ) : (
        !problem && <p className="hint scratch-empty">Starting…</p>
      )}
      {problem && <Problem text={problem} className="scratch-keys" />}
    </section>,
    document.body,
  )
}

function NoteSheet({ connection, title }: { connection: Connection; title: string }) {
  const setState = useAtomSet(scratchAtom)
  const kinds = useAtomValue(noteKindsAtom)
  const kind = kinds.find(({ value }) => value.name === title) ?? kinds[0]
  const openPath = useAtomSet(pathWantedAtom)
  const text = useAtomValue(noteDraftAtom)
  const setText = useAtomSet(noteDraftAtom)
  useClosesFirst(() => setState(null))
  useReturnsFocus()
  const [problem, setProblem] = useState<string>()
  const [path, setPath] = useState<string>()
  const pkg = kind?.pkg
  const savesTo = kind?.value.savesTo ?? null
  useEffect(() => {
    if (pkg === undefined || savesTo === null) return
    answered({ connection, stream: pkg }, `${pkg}/${savesTo}`, "{}").then(
      (at) => setPath(String(at)),
      (error: unknown) => setProblem(failure(error)),
    )
  }, [connection, pkg, savesTo])

  const save = async (opening: boolean) => {
    if (text.trim() === "") return
    if (!kind) return setProblem("No installed extension saves notes")
    setProblem(undefined)
    try {
      const saved = await answered(
        { connection, stream: kind.pkg },
        `${kind.pkg}/${kind.value.save}`,
        JSON.stringify({ text: noted(text, new Date()) }),
      )
      if (opening) openPath({ path: String(saved) })
      setText("")
      setState(null)
    } catch (error) {
      setProblem(failure(error))
    }
  }

  return createPortal(
    <section
      className="scratch-sheet"
      role="dialog"
      aria-label={title}
      onKeyDownCapture={(event) => {
        if (event.key !== "Escape") return
        event.preventDefault()
        event.stopPropagation()
        setState(null)
      }}
    >
      <header className="scratch-head">
        <b>{title}</b>
        {path && <span className="hint">adds to {tilde(path, home)}</span>}
        <span className="grow" />
        <button type="button" className="btn sm ghost" onClick={() => setState(null)}>
          Dismiss <kbd>Esc</kbd>
        </button>
      </header>
      <textarea
        ref={(field) => field?.focus()}
        className="note-field"
        aria-label="Note"
        placeholder="Jot it down before you lose it"
        value={text}
        onChange={(event) => setText(event.currentTarget.value)}
        onKeyDown={(event) => {
          if (event.key !== "Enter" || !event.metaKey) return
          event.preventDefault()
          save(event.shiftKey)
        }}
      />
      <footer className="note-actions">
        {problem && <Problem text={problem} inline />}
        <span className="grow" />
        <button type="button" className="btn sm" disabled={text.trim() === ""} onClick={() => save(true)}>
          Save and open notes <kbd>⇧⌘⏎</kbd>
        </button>
        <button type="button" className="btn sm primary" disabled={text.trim() === ""} onClick={() => save(false)}>
          Save <kbd>⌘⏎</kbd>
        </button>
      </footer>
    </section>,
    document.body,
  )
}
