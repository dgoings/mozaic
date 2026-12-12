import { RegistryContext, useAtomSet, useAtomValue } from "@effect/atom-react"
import { toJson } from "@mozaic/wit-json"
import { Option, Schema } from "effect"
import { type CSSProperties, type RefObject, useContext, useEffect, useEffectEvent, useRef, useState } from "react"
import { createPortal } from "react-dom"
import { Item, Selection } from "../generated/mozaic_ui.ts"
import {
  askBoxAtom,
  copiedAtom,
  panelNoteAtom,
  panelSubjectsAtom,
  pickedAtom,
  ranAtom,
  selectingAtom,
  selectionActionsAtom,
} from "./atoms.ts"
import { useAway } from "./away.ts"
import { discardPicture } from "./bridge.ts"
import { ChoiceMenu } from "./ChoiceMenu.tsx"
import type { Connection } from "./connection.ts"
import { useEntries } from "./entries.ts"
import { type Anchor, useAnchored } from "./fitted.ts"
import { useMenuCommands } from "./menu.ts"
import { foldingOf } from "./options.ts"
import { filled, takePicture } from "./panelPicture.ts"
import { answered, failure, requested } from "./requests.ts"
import { revealChoice } from "./revealInFiles.ts"
import { Segment } from "./Segment.tsx"
import {
  type AskBox,
  headingOf,
  headingText,
  type OfferedAction,
  offeredFor,
  type Picked,
  previewOf,
  targetsOf,
  threadStarter,
  wholeFile,
} from "./selections.ts"
import { grouped, type MenuChoice, selectedInPanel, type TargetText } from "./textMenu.ts"
import { subjectOf } from "./threads.ts"
import { useRevealInFiles } from "./useRevealInFiles.ts"

const NOTE_MS = 3000
const CARD_WIDTH = 420
const PICKS = "[data-picks]"
const encodeSelection = Schema.encodeSync(Selection)
const decodeItem = Schema.decodeUnknownOption(Item)

type Point = Picked["at"]

const sentTo = async (connection: Connection, offered: OfferedAction, selection: Selection, text: string) => {
  const { pkg, value } = offered
  const picture = value.captures === true ? await takePicture(selection.panel) : null
  try {
    return await answered(
      { connection, stream: selection.panel },
      `${pkg}/${value.request}`,
      toJson({ selection: encodeSelection({ ...selection, picture }), text }),
    )
  } finally {
    if (picture !== null) discardPicture(picture)
  }
}

const useSend = (connection: Connection) => {
  const subjects = useAtomValue(panelSubjectsAtom)
  const setNote = useAtomSet(panelNoteAtom)
  const setCopied = useAtomSet(copiedAtom)
  const said = (panel: string, answer: unknown) =>
    setNote(typeof answer === "string" && answer !== "" ? { panel, text: answer } : null)
  const copied = (selection: Selection, answer: unknown) => {
    const text = String(answer)
    return navigator.clipboard.writeText(text).then(() => setCopied({ text, selection }))
  }
  return (offered: OfferedAction, selection: Selection, text: string) => {
    const { panel } = selection
    sentTo(connection, offered, { ...selection, key: subjectOf(selection, subjects.get(panel)) }, text)
      .then((answer) => (offered.value.copies === true ? copied(selection, answer) : said(panel, answer)))
      .catch((error: unknown) => setNote({ panel, text: failure(error) }))
  }
}

const selectedWithin = (panel: string): Anchor | null => {
  const selected = getSelection()
  const range = selected?.rangeCount ? selected.getRangeAt(0) : null
  if (range === null || range.collapsed) return null
  const node = range.commonAncestorContainer
  const element = node instanceof Element ? node : node.parentElement
  if (element?.closest("[data-panel]")?.getAttribute("data-panel") !== panel) return null
  const { left, top, bottom } = range.getBoundingClientRect()
  return { left, top, bottom }
}

const pointAt = ({ x, y }: Point): Anchor => ({ left: x, top: y, bottom: y })

const useRun = (connection: Connection) => {
  const setBox = useAtomSet(askBoxAtom)
  const setRan = useAtomSet(ranAtom)
  const send = useSend(connection)
  return (offered: OfferedAction, selection: Selection, at: Point | Anchor) => {
    const anchor = "x" in at ? (selectedWithin(selection.panel) ?? pointAt(at)) : at
    setRan({ selection, anchor })
    if (offered.value.asks === null) send(offered, selection, "")
    else setBox({ offered, selection, anchor })
  }
}

const targetText = (connection: Connection, panel: string, request: string): TargetText => ({
  key: `${request} ${panel}`,
  text: () => targetOf(connection, panel, request).then((item) => item?.text ?? ""),
})

export const useSelectionMenu = (connection: Connection, { reveals = true } = {}) => {
  const offered = useAtomValue(selectionActionsAtom)
  const run = useRun(connection)
  const revealInFiles = useRevealInFiles()
  return (selection: Selection, at: Point): readonly MenuChoice[] => {
    const revealing = reveals ? revealChoice(revealInFiles, selection.path) : null
    return grouped(
      [
        ...offeredFor(offered, selection).map((each) => {
          const { label, group, icon, description, target } = each.value
          return {
            label,
            group,
            icon,
            description: description === null ? description : filled(description, selection.title),
            target: target === null ? undefined : targetText(connection, selection.panel, `${each.pkg}/${target}`),
            run: () => run(each, selection, at),
          }
        }),
        ...(revealing === null ? [] : [{ ...revealing, group: null }]),
      ],
      headingOf(selection),
    )
  }
}

export function WholeFile({ connection, panel, path }: { connection: Connection; panel: string; path: string }) {
  const offered = useAtomValue(selectionActionsAtom).filter(({ value }) => value.wholeFile !== null)
  const run = useRun(connection)
  return offered.map((each) => (
    <button
      key={`${each.pkg}/${each.value.request}`}
      type="button"
      className="ask-button"
      aria-label={each.value.label}
      title={each.value.label}
      onClick={(event) => {
        const { right, top, bottom } = event.currentTarget.getBoundingClientRect()
        run(each, wholeFile(panel, path), { left: right - CARD_WIDTH, top, bottom })
      }}
    >
      {each.value.wholeFile}
    </button>
  ))
}

const START_THREAD_COMMAND = "start-thread"

const liveSelection = (picked: Picked | null): Picked | null => {
  const range = getSelection()?.rangeCount ? getSelection()?.getRangeAt(0) : null
  const node = range?.commonAncestorContainer
  const target = node instanceof Element ? node : node?.parentElement
  const live = target ? selectedInPanel(target) : null
  if (live !== null && range)
    return { selection: live, at: { x: range.getBoundingClientRect().left, y: range.getBoundingClientRect().top } }
  return picked
}

export function SelectionHost({ connection }: { connection: Connection }) {
  const picked = useAtomValue(pickedAtom)
  const setPicked = useAtomSet(pickedAtom)
  const box = useAtomValue(askBoxAtom)
  const { bar } = useAtomValue(selectingAtom)
  const offered = useAtomValue(selectionActionsAtom)
  const run = useRun(connection)

  useMenuCommands((command) => {
    if (command !== START_THREAD_COMMAND) return
    const chosen = liveSelection(picked)
    const starter = chosen && threadStarter(offered, chosen.selection)
    if (chosen && starter) run(starter, chosen.selection, chosen.at)
  })

  const pick = useEffectEvent((event: MouseEvent) => {
    if (!(event.target instanceof Element) || event.target.closest(PICKS)) return
    const selection = selectedInPanel(event.target)
    const range = getSelection()?.rangeCount ? getSelection()?.getRangeAt(0).getBoundingClientRect() : undefined
    setPicked(selection && range ? { selection, at: { x: range.left, y: range.top } } : null)
  })

  useEffect(() => {
    addEventListener("mouseup", pick)
    return () => removeEventListener("mouseup", pick)
  }, [])

  return (
    <>
      {bar && picked && offered.length > 0 && (
        <SelectionBar connection={connection} picked={picked} onDone={() => setPicked(null)} />
      )}
      {box && <AskCard key={`${box.anchor.left}:${box.anchor.bottom}`} connection={connection} box={box} />}
      <Note />
    </>
  )
}

function SelectionBar({ connection, picked, onDone }: { connection: Connection; picked: Picked; onDone: () => void }) {
  const offered = offeredFor(useAtomValue(selectionActionsAtom), picked.selection)
  const choices = useSelectionMenu(connection, { reveals: false })(picked.selection, picked.at)
  const [opened, setOpened] = useState<{ readonly label: string; readonly at: Point }>()
  const bar = useRef<HTMLDivElement>(null)
  useAway(bar, onDone)

  useEffect(() => {
    const held = bar.current
    const keep = (event: MouseEvent) => event.preventDefault()
    held?.addEventListener("mousedown", keep)
    return () => held?.removeEventListener("mousedown", keep)
  }, [])

  return createPortal(
    <div
      ref={bar}
      className="sel-bar"
      data-picks
      role="toolbar"
      aria-label="Selected text"
      style={{ left: Math.max(8, picked.at.x), top: Math.max(8, picked.at.y - 40) }}
    >
      {choices.map((choice) =>
        "choices" in choice ? (
          <button
            key={`group:${choice.label}`}
            type="button"
            aria-haspopup="menu"
            aria-expanded={opened?.label === choice.label}
            onClick={(event) => {
              const box = event.currentTarget.getBoundingClientRect()
              setOpened({ label: choice.label, at: { x: box.left, y: box.bottom + 4 } })
            }}
          >
            {choice.label} ▾
          </button>
        ) : (
          <button
            key={choice.label}
            type="button"
            onClick={() => {
              choice.run()
              onDone()
            }}
          >
            {choice.label}
          </button>
        ),
      )}
      {targetsOf(offered).map(([request, pkg]) => (
        <Target key={request} connection={connection} panel={picked.selection.panel} pkg={pkg} request={request} />
      ))}
      {opened && (
        <ChoiceMenu
          at={opened.at}
          label={opened.label}
          heading={headingOf(picked.selection)}
          choices={choices.flatMap((choice) =>
            "choices" in choice && choice.label === opened.label
              ? choice.choices.map((action) => ({
                  ...action,
                  run: () => {
                    action.run()
                    onDone()
                  },
                }))
              : [],
          )}
          onClose={() => setOpened(undefined)}
        />
      )}
    </div>,
    document.body,
  )
}

type TargetProps = { connection: Connection; panel: string; pkg: string; request: string }

const targetOf = (connection: Connection, panel: string, request: string) =>
  answered({ connection, stream: panel }, request, toJson({ panel })).then((answer) =>
    Option.getOrUndefined(decodeItem(answer)),
  )

function Target({ connection, panel, pkg, request }: TargetProps) {
  const [item, setItem] = useState<Item>()
  const [problem, setProblem] = useState<string>()
  const { run } = useEntries({ connection, stream: panel, pkg, onProblem: setProblem, onAsk: () => {} })
  const fetched = (promise: Promise<Item | undefined>) =>
    promise.then(
      (shown) => {
        setItem(shown)
        setProblem(undefined)
      },
      (error: unknown) => setProblem(failure(error)),
    )

  useEffect(() => {
    targetOf(connection, panel, request).then(
      (shown) => {
        setItem(shown)
        setProblem(undefined)
      },
      (error: unknown) => setProblem(failure(error)),
    )
  }, [connection, panel, request])

  if (problem) return <span className="hint">{problem}</span>
  if (!item) return null
  const choices = item.menu.map((entry) => ({
    label: entry.label,
    description: entry.description,
    current: entry.current,
    ...foldingOf(entry),
    run: () => {
      const { does } = entry
      if (does._tag !== "request") return run(entry)
      requested({ connection, stream: panel }, `${pkg}/${does.request}`, does.payload).then((refused) =>
        refused ? setProblem(refused) : fetched(targetOf(connection, panel, request)),
      )
    },
  }))
  return (
    <span className="ask-target">
      <Segment text={item.text} detail={item.detail} title={item.text} tone={item.tone} choices={choices} />
    </span>
  )
}

const focusOnce = (field: HTMLTextAreaElement | null) => field?.focus({ preventScroll: true })

const useCardPlace = (held: RefObject<HTMLElement | null>, box: AskBox, askBox: string): CSSProperties => {
  const frame = document.querySelector(`[data-panel="${CSS.escape(box.selection.panel)}"]`)?.getBoundingClientRect()
  const docked = askBox === "footer" && frame !== undefined
  const placed = useAnchored(held, docked ? null : box.anchor)
  if (!docked) return { ...placed, width: CARD_WIDTH }
  return { left: frame.left + 8, bottom: innerHeight - frame.bottom + 8, width: frame.width - 16 }
}

function AskCard({ connection, box }: { connection: Connection; box: AskBox }) {
  const { askBox } = useAtomValue(selectingAtom)
  const setBox = useAtomSet(askBoxAtom)
  const send = useSend(connection)
  const held = useRef<HTMLDivElement>(null)
  const [text, setText] = useState("")
  const { offered, selection } = box
  const style = useCardPlace(held, box, askBox)
  const heading = headingOf(selection)
  const preview = previewOf(selection)
  const close = () => setBox(null)
  const sent = () => {
    if (text.trim() === "") return
    send(offered, selection, text.trim())
    close()
  }
  useAway(held, () => {
    if (text.trim() === "") close()
  })

  const target = offered.value.target === null ? null : `${offered.pkg}/${offered.value.target}`

  return createPortal(
    <div ref={held} className="ask-card" role="dialog" aria-label={offered.value.label} data-picks style={style}>
      {heading !== null && (
        <div className="ask-card-top">
          <span className="context-chip">
            <span className="chip-name">{headingText(heading)}</span>
          </span>
        </div>
      )}
      {preview !== null && <pre className="ask-card-quote">{preview}</pre>}
      <textarea
        ref={focusOnce}
        className="ask-card-field"
        aria-label={offered.value.label}
        placeholder={offered.value.asks ?? ""}
        rows={2}
        value={text}
        onChange={(event) => setText(event.currentTarget.value)}
        onKeyDown={(event) => {
          if (event.key === "Escape") close()
          if (event.key !== "Enter" || !event.metaKey || event.nativeEvent.isComposing) return
          event.preventDefault()
          sent()
        }}
      />
      <div className="ask-card-foot">
        {target && <Target connection={connection} panel={selection.panel} pkg={offered.pkg} request={target} />}
        <span className="grow" />
        <span className="hint">↩ new line · Esc</span>
        {offered.value.button !== null && (
          <button type="button" className="btn sm" onClick={close}>
            Cancel
          </button>
        )}
        <button type="button" className="btn sm primary" disabled={text.trim() === ""} onClick={sent}>
          {offered.value.button ?? "Send"} ⌘↩
        </button>
      </div>
    </div>,
    document.body,
  )
}

function Note() {
  const note = useAtomValue(panelNoteAtom)
  const registry = useContext(RegistryContext)

  useEffect(() => {
    if (note === null) return
    const timer = setTimeout(() => registry.set(panelNoteAtom, null), NOTE_MS)
    return () => clearTimeout(timer)
  }, [note, registry])

  if (note === null) return null
  const frame = document.querySelector(`[data-panel="${CSS.escape(note.panel)}"]`)?.getBoundingClientRect()
  const style = frame
    ? { right: innerWidth - frame.right + 10, bottom: innerHeight - frame.bottom + 10 }
    : { right: 16, bottom: 16 }
  return createPortal(
    <p className="ask-note" role="status" style={style}>
      {note.text}
    </p>,
    document.body,
  )
}
