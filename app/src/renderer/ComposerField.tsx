import { useAtom, useAtomSet, useAtomValue } from "@effect/atom-react"
import { toJson } from "@mozaic/wit-json"
import { Schema } from "effect"
import { AsyncResult, Atom } from "effect/reactivity"
import { type ClipboardEvent, type KeyboardEvent, useContext, useEffect, useEffectEvent, useRef, useState } from "react"
import { type FieldAttachment, type InputMode, MenuGroup, Selection } from "../generated/mozaic_ui.ts"
import {
  type Answered,
  aboutAtom,
  attachedAtom,
  copiedAtom,
  historyAtom,
  lastAskedAtom,
  listed,
  unsentAtom,
} from "./atoms.ts"
import { attachAll, dropped, dropWords, hasFiles, type Offered, pasted, picturesIn } from "./attachPictures.ts"
import type { Connection } from "./connection.ts"
import { useHeld } from "./held.ts"
import { keepsFocus } from "./keys.ts"
import { PictureChip } from "./PictureChip.tsx"
import { Problem } from "./Problem.tsx"
import { Focused } from "./panel.ts"
import { onFirstLine, onLastLine, recalled, unsentAfterSending } from "./prompts.ts"
import { answered, failure, requested } from "./requests.ts"
import { MENU_ID, optionId, SkillMenu } from "./SkillMenu.tsx"
import { pastedSelection } from "./selections.ts"
import {
  afterFolding,
  arrowsFold,
  type Chosen,
  chosen,
  type Folds,
  foldingAll,
  hintAfter,
  isFolded,
  itemAt,
  itemCount,
  type MenuSection,
  menuWanted,
  readFolds,
  saveFolds,
  searching,
  sectioned,
  stepped,
} from "./skillMenu.ts"

const NOTHING_SENT = Atom.make(AsyncResult.success<Answered<readonly string[]>>({ value: [] }))
const NOTHING_ATTACHED = Atom.make(AsyncResult.success<Answered<readonly FieldAttachment[]>>({ value: [] }))
const encodeSelection = Schema.encodeSync(Selection)
const decodeMenu = Schema.decodeUnknownSync(Schema.Array(MenuGroup))
const NO_MENU: readonly MenuGroup[] = []

type Props = {
  connection: Connection
  stream: string
  pkg: string
  mode: InputMode
  onSent: () => void
  onShell: () => void
}

export function ComposerField({ connection, stream, pkg, mode, onSent, onShell }: Props) {
  const field = useRef<HTMLTextAreaElement>(null)
  const row = useRef<HTMLDivElement>(null)
  const sending = useRef(false)
  const [unsent, setUnsent] = useAtom(unsentAtom(stream))
  const [at, setAt] = useState<number>()
  const [problem, setProblem] = useState<string>()
  const [menu, setMenu] = useState(NO_MENU)
  const [active, setActive] = useState(0)
  const [folds, setFolds] = useState<Folds>(() => readFolds(localStorage))
  const [closedAt, setClosedAt] = useState<string>()
  const [last, setLast] = useState<Chosen>()
  const [dropping, setDropping] = useState(false)
  const focused = useContext(Focused)
  const cwd = useAtomValue(aboutAtom).get(stream)?.cwd ?? undefined
  const history = mode.history === null ? NOTHING_SENT : historyAtom(`${pkg}/${mode.history}`, stream)
  const sent = listed(useHeld(useAtomValue(history)))
  const attached = mode.attached === null ? NOTHING_ATTACHED : attachedAtom(`${pkg}/${mode.attached}`, stream, "{}")
  const context = listed(useHeld(useAtomValue(attached)))
  const copied = useAtomValue(copiedAtom)
  const setLastAsked = useAtomSet(lastAskedAtom)
  const answering = { connection, stream }
  const text = at === undefined ? unsent : (sent[at] ?? "")

  const menuRequest = mode.menu
  const typing = at === undefined ? unsent : undefined
  const asked = menuRequest !== null && cwd && typing !== undefined && menuWanted(typing) ? typing : undefined
  useEffect(() => {
    if (asked === undefined || menuRequest === null || !cwd) {
      setMenu(NO_MENU)
      return
    }
    let current = true
    answered({ connection, stream }, `${pkg}/${menuRequest}`, toJson({ text: asked, cwd })).then(
      (groups) => {
        if (!current) return
        setMenu(decodeMenu(groups))
        setActive(0)
      },
      (error: unknown) => current && setProblem(failure(error)),
    )
    return () => {
      current = false
    }
  }, [connection, stream, pkg, menuRequest, cwd, asked])

  const sections = sectioned(menu, folds, asked !== undefined && searching(asked))
  const menuOpen = asked !== undefined && asked !== closedAt && menu.length > 0
  const hint = hintAfter(text, last)

  const opened = mode.opened
  useEffect(() => {
    if (cwd && opened) requested({ connection, stream }, `${pkg}/${opened}`, toJson({ cwd })).then(setProblem)
  }, [connection, stream, pkg, opened, cwd])

  const onWindowKey = useEffectEvent((event: globalThis.KeyboardEvent) => {
    const typing = field.current
    if (!focused || !typing || !(event.target instanceof Element)) return
    if (event.target.closest("a, button, input, select, textarea")) return
    if (!keepsFocus(event)) typing.focus({ preventScroll: true })
  })

  useEffect(() => {
    if (focused) field.current?.focus({ preventScroll: true })
  }, [focused])

  useEffect(() => {
    addEventListener("keydown", onWindowKey)
    return () => removeEventListener("keydown", onWindowKey)
  }, [])

  const recall = (step: 1 | -1) => setAt(recalled(sent, at, step))

  const send = () => {
    const said = text.trim()
    if (!cwd || sending.current || (!said && context.length === 0)) return
    sending.current = true
    setProblem(undefined)
    setUnsent(text)
    setAt(undefined)
    requested(answering, `${pkg}/${mode.request}`, toJson({ text: said, cwd, excerpts: [] })).then((problem) => {
      sending.current = false
      setProblem(problem)
      if (problem === undefined) setUnsent((now) => unsentAfterSending(now, text))
    })
    setLastAsked(stream)
    onSent()
  }

  const detach = ({ key }: FieldAttachment) => {
    if (mode.detach !== null) requested(answering, `${pkg}/${mode.detach}`, toJson({ key })).then(setProblem)
  }

  const attachPictures = (offered: readonly Offered[]) => {
    const request = mode.attachPicture
    if (request === null) return
    attachAll(offered, (path, name) => requested(answering, `${pkg}/${request}`, toJson({ path, name }))).then(
      setProblem,
    )
  }

  const onPaste = (event: ClipboardEvent<HTMLTextAreaElement>) => {
    const pictures = picturesIn(event.clipboardData.files)
    if (pictures.length > 0 && mode.attachPicture !== null && event.clipboardData.getData("text/plain") === "") {
      event.preventDefault()
      attachPictures(pictures.map(pasted))
      return
    }
    const selection = pastedSelection(copied, event.clipboardData.getData("text/plain"))
    if (!selection || mode.attach === null) return
    event.preventDefault()
    const payload = toJson({ selection: encodeSelection(selection) })
    requested(answering, `${pkg}/${mode.attach}`, payload).then(setProblem)
  }

  const takesDrop = (event: globalThis.DragEvent) => mode.attachPicture !== null && hasFiles(event.dataTransfer?.types)

  const onDragOver = useEffectEvent((event: globalThis.DragEvent) => {
    if (!takesDrop(event)) return
    event.preventDefault()
    setDropping(true)
  })

  const onDragLeave = useEffectEvent((event: globalThis.DragEvent) => {
    if (!row.current?.contains(event.relatedTarget as Node | null)) setDropping(false)
  })

  const onDrop = useEffectEvent((event: globalThis.DragEvent) => {
    if (!takesDrop(event)) return
    event.preventDefault()
    setDropping(false)
    const pictures = picturesIn(event.dataTransfer?.files ?? [])
    if (pictures.length === 0) setProblem("Drop a PNG, JPEG, or GIF picture")
    else attachPictures(pictures.map(dropped))
  })

  useEffect(() => {
    const held = row.current
    if (!held) return
    const listeners = [
      ["dragenter", onDragOver],
      ["dragover", onDragOver],
      ["dragleave", onDragLeave],
      ["drop", onDrop],
    ] as const
    for (const [name, listener] of listeners) held.addEventListener(name, listener)
    return () => {
      for (const [name, listener] of listeners) held.removeEventListener(name, listener)
    }
  }, [])

  const changeFolds = (next: Folds, at: number) => {
    saveFolds(localStorage, next)
    setFolds(next)
    setActive(at)
  }

  const fold = (title: string, folded: boolean) => {
    const next = afterFolding(folds, menu, title, folded)
    changeFolds(next.folds, next.at)
  }

  const toggle = ({ group, folded, collapsible }: MenuSection, all: boolean) => {
    if (!collapsible) return
    if (all) changeFolds(foldingAll(menu, folds), 0)
    else fold(group.title, !folded)
  }

  const pick = (at: number) => {
    const item = itemAt(sections, at)
    if (item?.kind === "group") fold(item.group.title, !isFolded(folds, item.group.title))
    if (item?.kind !== "row") return
    const next = chosen(item.entry)
    setLast(next)
    setUnsent(next.text)
    setAt(undefined)
  }

  const onFoldKey = (key: string) => {
    const item = itemAt(sections, active)
    const section = sections.find((each) => each.group.title === item?.group.title)
    if (!section?.collapsible) return
    if (key === "ArrowLeft" && !section.folded) fold(section.group.title, true)
    else if (key === "ArrowRight" && section.folded) fold(section.group.title, false)
  }

  const onMenuKey = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    const count = itemCount(sections)
    const arrowsFolding = arrowsFold(text, event.currentTarget.selectionStart, event.currentTarget.selectionEnd)
    if (event.key === "ArrowUp" || event.key === "ArrowDown")
      setActive((now) => stepped(now, event.key === "ArrowUp" ? -1 : 1, count))
    else if ((event.key === "ArrowLeft" || event.key === "ArrowRight") && arrowsFolding) onFoldKey(event.key)
    else if (event.key === "Enter" || event.key === "Tab") pick(active)
    else if (event.key === "Escape") setClosedAt(text)
    else return false
    event.preventDefault()
    return true
  }

  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing) return
    if (menuOpen && !event.shiftKey && onMenuKey(event)) return
    const { selectionStart, selectionEnd } = event.currentTarget
    const caret = selectionStart === selectionEnd
    if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault()
      send()
    } else if (event.key === "Escape" || (event.key === "Backspace" && text === "")) {
      event.preventDefault()
      onShell()
    } else if (event.key === "ArrowUp" && caret && onFirstLine(text, selectionStart)) {
      event.preventDefault()
      recall(1)
    } else if (event.key === "ArrowDown" && caret && onLastLine(text, selectionEnd)) {
      event.preventDefault()
      recall(-1)
    }
  }

  return (
    <div className="agent-input" data-dropping={dropping || undefined} ref={row}>
      {dropping && (
        <span className="drop-target" role="status">
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path d="M8 2.5a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11zM8 5.5v5M5.5 8h5" />
          </svg>
          {dropWords(mode.title)}
        </span>
      )}
      {menuOpen && (
        <SkillMenu
          sections={sections}
          active={active}
          label={`${mode.title} skills`}
          onPick={({ at }) => pick(at)}
          onToggle={toggle}
        />
      )}
      <span className="at">
        {mode.prefix} {mode.title}
      </span>
      {context.map((attachment) =>
        attachment.image === null ? (
          <span key={attachment.key} className="context-chip">
            {attachment.label}
            <button type="button" aria-label={`Remove ${attachment.label}`} onClick={() => detach(attachment)}>
              ×
            </button>
          </span>
        ) : (
          <PictureChip
            key={attachment.key}
            connection={connection}
            label={attachment.label}
            image={attachment.image}
            onRemove={() => detach(attachment)}
          />
        ),
      )}
      <span className="field-text">
        <textarea
          ref={field}
          rows={1}
          value={text}
          aria-label={mode.title}
          aria-controls={menuOpen ? MENU_ID : undefined}
          aria-activedescendant={menuOpen ? optionId(active) : undefined}
          placeholder={mode.placeholder}
          onChange={(event) => {
            setUnsent(event.currentTarget.value)
            setAt(undefined)
          }}
          onKeyDown={onKeyDown}
          onPaste={onPaste}
        />
        {hint !== null && (
          <span className="field-hint" aria-hidden="true">
            <span className="field-hint-typed">{text}</span>
            {hint}
          </span>
        )}
      </span>
      {problem && <Problem text={problem} inline />}
    </div>
  )
}
