import { useAtom, useAtomSet, useAtomValue } from "@effect/atom-react"
import { toJson } from "@mozaic/wit-json"
import { Effect, Schema } from "effect"
import { useContext, useEffect, useEffectEvent, useLayoutEffect, useMemo, useRef, useState } from "react"
import { ContentRef } from "../generated/mozaic_common.ts"
import { Content, type Editor as EditorBlockData, type TextView } from "../generated/mozaic_ui.ts"
import {
  draftAtom,
  draftBaseAtom,
  editorTextAtom,
  excerptAtom,
  lineAtom,
  lookAtom,
  marksAtom,
  type OfferedViewer,
  openThreadsAtom,
  panelSubjectsAtom,
  pickedAtom,
  resolvedShownAtom,
  settingOnAtom,
  textMenuAtom,
  threadBlocksAtom,
  threadsOfAtom,
  viewAtom,
  viewerAtom,
} from "./atoms.ts"
import type { Connection } from "./connection.ts"
import { useDescribes } from "./described.ts"
import { EditorProblems } from "./EditorProblems.tsx"
import { BASE_FONT_SIZE, type Editor, type EditorTuning, editor as makeEditor } from "./editor.ts"
import type { Aim } from "./excerpt.ts"
import { useFinding } from "./FindBar.tsx"
import { fileName, folderOf, linkedPath } from "./files.ts"
import { type Findable, textFinder } from "./find.ts"
import { imageUrl } from "./images.ts"
import { KitBlocks } from "./KitBlocks.tsx"
import { keepScroll } from "./keptScroll.ts"
import { drawWhenLoaded } from "./languages.ts"
import { markdown } from "./markdown.ts"
import { Problem } from "./Problem.tsx"
import { Focused, KeepPreview, OpenBeside } from "./panel.ts"
import type { Cursor } from "./panelMemory.ts"
import { kept, useTextScale } from "./panelsKept.ts"
import { answered, argued, requested } from "./requests.ts"
import { useSelectionMenu, WholeFile } from "./Selections.tsx"
import { useSaver } from "./saving.ts"
import { fileLines, type Picked, wholeFile } from "./selections.ts"
import { textMenuItems } from "./textMenu.ts"
import { scaledSize, scaledStyle } from "./textSize.ts"
import { threadSpots } from "./threads.ts"

const decodeText = Schema.decodeUnknownSync(Schema.Struct({ content: ContentRef }))
const encodeSave = Schema.encodeSync(Schema.Struct({ content: ContentRef, base: Schema.NullOr(Schema.String) }))
const encodeViewed = Schema.encodeSync(Schema.Struct({ path: Schema.String, content: ContentRef }))
const decodeBlocks = Schema.decodeUnknownSync(Content)
const VIEW_AFTER_MS = 300
const SAVED_SHOWN_MS = 1500

type Trouble = "changed" | "conflict"

type Props = { connection: Connection; stream: string; pkg: string; editor: EditorBlockData }

const useView = (stream: string, editor: EditorBlockData) => {
  const offered = useAtomValue(viewerAtom(editor.path))
  const chosen = useAtomValue(viewAtom(stream))
  const view: TextView = offered === null ? "edit" : editor.setView === null ? editor.view : (chosen ?? editor.view)
  return { offered, view }
}

const useTuning = (pkg: string, stream: string, editor: EditorBlockData): EditorTuning => {
  const on = useAtomValue(settingOnAtom(pkg))
  const scale = useTextScale(stream)
  const { bracketsByDepth } = useAtomValue(lookAtom)
  const setting = (name: string | null, otherwise: boolean) => (name === null ? otherwise : on(name, otherwise))
  return {
    wrapLines: setting(editor.wrapLines, false),
    lineNumbers: setting(editor.lineNumbers, true),
    closeBrackets: setting(editor.closeBrackets, true),
    fontSize: scaledSize(BASE_FONT_SIZE, scale),
    bracketsByDepth,
  }
}

const useSwitch = ({ connection, stream, pkg, editor }: Props) => {
  const choose = useAtomSet(viewAtom(stream))
  return (next: TextView) => {
    if (editor.setView === null) return
    choose(next)
    void requested({ connection, stream }, `${pkg}/${editor.setView}`, toJson({ view: next }))
  }
}

const useExcerpt = (stream: string, path: string) => {
  const [excerpt, setExcerpt] = useAtom(excerptAtom(stream))
  const here = excerpt?.path === path ? excerpt : null
  return { excerpt: here, setWhole: (whole: boolean) => here && setExcerpt({ ...here, whole }) }
}

export function EditorSwitch(props: Props) {
  const { connection, stream, editor } = props
  const { offered, view } = useView(stream, editor)
  const pick = useSwitch(props)
  const { excerpt, setWhole } = useExcerpt(stream, editor.path)
  return (
    <>
      {excerpt && view === "edit" && (
        <button type="button" className="ask-button excerpt-whole" onClick={() => setWhole(!excerpt.whole)}>
          {excerpt.whole ? "Excerpt" : "Whole file"}
        </button>
      )}
      <EditorProblems connection={connection} path={editor.path} />
      <WholeFile connection={connection} panel={stream} path={editor.path} />
      {editor.setView !== null && offered && (
        <fieldset className="view-switch" aria-label="View">
          <button type="button" aria-pressed={view === "read"} onClick={() => pick("read")}>
            {offered.viewer.title}
          </button>
          <button type="button" aria-pressed={view === "edit"} onClick={() => pick("edit")}>
            Edit
          </button>
        </fieldset>
      )}
    </>
  )
}

export function EditorBlock(props: Props) {
  const { connection, stream, pkg, editor } = props
  const focused = useContext(Focused)
  useDescribes(stream, () => wholeFile(stream, editor.path, pkg))
  const { offered, view } = useView(stream, editor)
  const pick = useSwitch(props)
  const line = useAtomValue(lineAtom(stream))
  const { excerpt } = useExcerpt(stream, editor.path)
  const tuning = useTuning(pkg, stream, editor)
  const loaded = useAtomValue(editorTextAtom(stream))
  const setLoaded = useAtomSet(editorTextAtom(stream))
  const draft = useAtomValue(draftAtom(stream))
  const setDraft = useAtomSet(draftAtom(stream))
  const draftBase = useAtomValue(draftBaseAtom(stream))
  const [trouble, setTrouble] = useState<Trouble>()
  const [problem, setProblem] = useState<string>()
  const [saved, setSaved] = useState<number>()
  const setPicked = useAtomSet(pickedAtom)
  const setMenu = useAtomSet(textMenuAtom)
  const actionsFor = useSelectionMenu(connection)
  const menuFor = (editable: boolean) => (chosen: Picked, at: { x: number; y: number }) =>
    setMenu({
      at,
      label: "Text",
      items: textMenuItems({ editable, selected: true, choices: actionsFor(chosen.selection, chosen.at) }),
    })
  const finding = useFinding("Find in this file")
  const answering = { connection, stream }
  const request = (name: string) => `${pkg}/${name}`
  const failed = (error: unknown) => setProblem(error instanceof Error ? error.message : String(error))
  const fresh = () =>
    answered(answering, request(editor.load), argued(editor.args, "{}")).then((reply) => decodeText(reply).content)

  const load = useEffectEvent((keeping: boolean) => {
    fresh()
      .then(async (content) => {
        const text = (await Effect.runPromise(connection.read(content.hash))) ?? ""
        const was = loaded?.base ?? draftBase
        const moved = was !== undefined && was !== content.hash
        setLoaded({ text, base: content.hash })
        if (keeping && draft !== undefined) {
          if (moved) setTrouble("changed")
          return
        }
        setDraft(undefined)
        setTrouble(undefined)
      })
      .catch(failed)
  })

  const save = useEffectEvent((over: boolean): Promise<boolean> => {
    const text = draft ?? loaded?.text
    if (text === undefined || editor.save === null) return Promise.resolve(false)
    const base = over ? null : (loaded?.base ?? null)
    setProblem(undefined)
    return Effect.runPromise(connection.put(editor.contentKind, text))
      .then((content) =>
        answered(answering, request(editor.save ?? ""), argued(editor.args, toJson(encodeSave({ content, base })))),
      )
      .then((reply) => {
        setLoaded({ text, base: decodeText(reply).content.hash })
        setDraft(undefined)
        setTrouble(undefined)
        setSaved(Date.now())
        return true
      })
      .catch(async (error: unknown) => {
        const now = base === null ? undefined : await fresh().catch(() => undefined)
        if (now !== undefined && now.hash !== base) setTrouble("conflict")
        else failed(error)
        return false
      })
  })
  useSaver(stream, () => save(false))

  useEffect(() => {
    if (saved === undefined) return
    const fading = setTimeout(() => setSaved(undefined), SAVED_SHOWN_MS)
    return () => clearTimeout(fading)
  }, [saved])

  const path = editor.path
  useEffect(() => {
    if (path) load(true)
  }, [path])

  const changed = editor.changed === null ? null : request(editor.changed)
  useEffect(
    () =>
      connection.listen((message) => {
        if (message._tag === "live" && message.strm === stream && message.typ === changed) load(true)
      }),
    [connection, stream, changed],
  )

  const toLine = useEffectEvent(() => {
    if (view === "read") pick("edit")
  })

  useEffect(() => {
    if (line !== null) toLine()
  }, [line])

  const keepPreview = useContext(KeepPreview)
  const edited = (next: string) => {
    if (draft === undefined && next !== loaded?.text) keepPreview(stream)
    setDraft(next === loaded?.text ? undefined : next)
  }
  const text = draft ?? loaded?.text

  const refind = useEffectEvent(() => finding.refind())
  useEffect(() => {
    if (text !== undefined) refind()
  }, [text])

  return (
    <div className="editor" data-path={editor.path} onKeyDownCapture={finding.keyed}>
      {finding.bar}
      {saved !== undefined && (
        <p className="editor-saved" role="status">
          Saved
        </p>
      )}
      {trouble && (
        <p className="editor-trouble" role="alert">
          {trouble === "changed" ? "This changed on disk." : "This changed on disk since you started editing."}
          <button type="button" className="btn sm" onClick={() => load(false)}>
            Reload
          </button>
          <button
            type="button"
            className="btn sm ghost"
            onClick={() => (trouble === "conflict" ? save(true) : setTrouble(undefined))}
          >
            {trouble === "conflict" ? "Save mine" : "Keep mine"}
          </button>
        </p>
      )}
      {problem && <Problem text={problem} />}
      {text !== undefined &&
        (offered && view === "read" && offered.viewer.request !== null ? (
          <Viewed
            connection={connection}
            stream={stream}
            path={path}
            text={text}
            kind={editor.contentKind}
            offered={offered}
            focused={focused}
            onFindable={finding.register}
            onDrawn={finding.refind}
          />
        ) : view === "read" ? (
          <Reading
            connection={connection}
            text={text}
            path={path}
            stream={stream}
            image={editor.image === null ? null : request(editor.image)}
            focused={focused}
            onFindable={finding.register}
            onPicked={setPicked}
            onMenu={menuFor(false)}
          />
        ) : (
          <Editing
            stream={stream}
            path={path}
            text={text}
            focused={focused}
            tuning={tuning}
            aim={excerpt && { line: excerpt.line, whole: excerpt.whole }}
            onEdit={edited}
            onSave={() => save(false)}
            onFindable={finding.register}
            onPicked={setPicked}
            onMenu={menuFor(true)}
          />
        ))}
    </div>
  )
}

type Picking = {
  onFindable: (findable: Findable | null) => void
  onPicked: (picked: Picked | null) => void
  onMenu: (picked: Picked, at: { x: number; y: number }) => void
}

type ViewedProps = {
  connection: Connection
  stream: string
  path: string
  text: string
  kind: string
  offered: OfferedViewer
  focused: boolean
  onFindable: (findable: Findable | null) => void
  onDrawn: () => void
}

function Viewed({ connection, stream, path, text, kind, offered, focused, onFindable, onDrawn }: ViewedProps) {
  const holder = useRef<HTMLDivElement>(null)
  const [blocks, setBlocks] = useState<Content>()
  const [problem, setProblem] = useState<string>()
  const findable = useEffectEvent(onFindable)
  const drawn = useEffectEvent(onDrawn)
  const { pkg, viewer } = offered
  const scale = useTextScale(stream)

  const view = useEffectEvent(async (asked: string, shown: string) => {
    const content = await Effect.runPromise(connection.put(kind, shown))
    const reply = await answered(
      { connection, stream },
      `${pkg}/${viewer.request}`,
      toJson(encodeViewed({ path: asked, content })),
    )
    return decodeBlocks(reply)
  })

  const started = blocks !== undefined
  useEffect(() => {
    let current = true
    const asked = setTimeout(
      () =>
        view(path, text).then(
          (next) => {
            if (!current) return
            setBlocks(next)
            setProblem(undefined)
          },
          (error: unknown) => {
            if (current) setProblem(error instanceof Error ? error.message : String(error))
          },
        ),
      started ? VIEW_AFTER_MS : 0,
    )
    return () => {
      current = false
      clearTimeout(asked)
    }
  }, [path, text, started])

  useEffect(() => {
    const held = holder.current
    if (!held) return
    findable(textFinder(held))
    return () => findable(null)
  }, [])

  useEffect(() => {
    if (blocks) drawn()
  }, [blocks])

  useEffect(() => {
    if (focused) holder.current?.focus({ preventScroll: true })
  }, [focused])

  useEffect(() => (holder.current ? keepScroll(stream, "read", holder.current) : undefined), [stream])

  return (
    <div ref={holder} className="editor-read" tabIndex={-1} style={scaledStyle(scale)}>
      {problem && <Problem text={problem} />}
      {blocks === undefined ? (
        <p className="hint">Loading…</p>
      ) : (
        <KitBlocks connection={connection} stream={stream} pkg={pkg} blocks={blocks} />
      )}
    </div>
  )
}

type ReadingProps = Picking & {
  connection: Connection
  text: string
  path: string
  stream: string
  image: string | null
  focused: boolean
}

function Reading({ connection, text, path, stream, image, focused, onFindable, onPicked, onMenu }: ReadingProps) {
  const holder = useRef<HTMLDivElement>(null)
  const openBeside = useContext(OpenBeside)
  const picked = useEffectEvent(onPicked)
  const findable = useEffectEvent(onFindable)
  const scale = useTextScale(stream)
  const { bracketsByDepth } = useAtomValue(lookAtom)

  useEffect(() => {
    const held = holder.current
    if (!held) return
    findable(textFinder(held))
    return () => findable(null)
  }, [])

  useEffect(() => (holder.current ? keepScroll(stream, "read", holder.current) : undefined), [stream])

  useEffect(() => {
    if (focused) holder.current?.focus({ preventScroll: true })
  }, [focused])

  const showImages = useEffectEvent((doc: DocumentFragment) => {
    for (const shown of doc.querySelectorAll("img")) {
      const local = linkedPath(shown.getAttribute("src") ?? "", folderOf(path))
      if (!local) continue
      shown.removeAttribute("src")
      const missing = (reason: string) => {
        const note = document.createElement("span")
        note.className = "missing-image"
        note.textContent = `Couldn't show ${fileName(local)}`
        note.title = reason
        shown.replaceWith(note)
      }
      if (image === null) {
        missing("This view can't show images")
        continue
      }
      imageUrl(connection, stream, image, local).then(
        (url) => shown.setAttribute("src", url),
        (error: unknown) => missing(error instanceof Error ? error.message : String(error)),
      )
    }
  })

  useLayoutEffect(
    () =>
      drawWhenLoaded(() => {
        const doc = markdown(text, null, "full", bracketsByDepth)
        showImages(doc)
        holder.current?.replaceChildren(doc)
      }),
    [text, bracketsByDepth],
  )

  const follow = useEffectEvent((event: MouseEvent) => {
    const link = event.target instanceof Element ? event.target.closest("a[href]") : null
    const target = link && linkedPath(link.getAttribute("href") ?? "", folderOf(path))
    if (!target) return
    event.preventDefault()
    openBeside(target, stream, { second: event.metaKey })
  })

  const chosen = (): Picked | null => {
    const selected = getSelection()
    const text = selected?.toString() ?? ""
    if (!selected?.rangeCount || !text.trim() || !holder.current?.contains(selected.anchorNode)) return null
    const box = selected.getRangeAt(0).getBoundingClientRect()
    const selection = fileLines(stream, path, text, null, null)
    return { selection, at: { x: box.left, y: box.top } }
  }

  const select = useEffectEvent(() => picked(chosen()))

  const menu = useEffectEvent((event: MouseEvent) => {
    const now = chosen()
    if (!now) return
    event.preventDefault()
    onMenu(now, { x: event.clientX, y: event.clientY })
  })

  useEffect(() => {
    const held = holder.current
    if (!held) return
    held.addEventListener("click", follow)
    held.addEventListener("mouseup", select)
    held.addEventListener("contextmenu", menu)
    return () => {
      held.removeEventListener("click", follow)
      held.removeEventListener("mouseup", select)
      held.removeEventListener("contextmenu", menu)
    }
  }, [])

  return <div ref={holder} className="editor-read markdown" data-picks tabIndex={-1} style={scaledStyle(scale)} />
}

type EditingProps = {
  stream: string
  path: string
  text: string
  focused: boolean
  tuning: EditorTuning
  aim: Aim | null
  onEdit: (text: string) => void
  onSave: () => void
} & Picking

function Editing({
  stream,
  path,
  text,
  focused,
  tuning,
  aim,
  onEdit,
  onSave,
  onFindable,
  onPicked,
  onMenu,
}: EditingProps) {
  const holder = useRef<HTMLDivElement>(null)
  const open = useRef<Editor>(undefined)
  const marks = useAtomValue(marksAtom(path))
  const subject = useAtomValue(panelSubjectsAtom).get(stream)
  const threads = useAtomValue(threadsOfAtom(subject ?? ""))
  const resolved = useAtomValue(resolvedShownAtom(stream))
  const openThreads = useAtomValue(openThreadsAtom)
  const setOpenThreads = useAtomSet(openThreadsAtom)
  const spots = useMemo(
    () => threadSpots(text, threads, resolved, openThreads?.panel === stream ? openThreads.threads : []),
    [text, threads, resolved, openThreads, stream],
  )
  const setBlocks = useAtomSet(threadBlocksAtom(stream))
  const threadClicked = useEffectEvent((ids: readonly string[], anchor: DOMRect) => {
    if (subject === undefined) return
    if (openThreads?.panel === stream && openThreads.threads.join() === ids.join()) return setOpenThreads(null)
    const { left, top, bottom } = anchor
    setOpenThreads({ panel: stream, subject, threads: ids, anchor: { left, top, bottom }, inline: true })
  })
  const attached = useEffectEvent((element: HTMLElement, threads: readonly string[]) =>
    setBlocks((held) => [...held.filter((slot) => slot.element !== element), { element, threads }]),
  )
  const detached = useEffectEvent((element: HTMLElement) =>
    setBlocks((held) => held.filter((slot) => slot.element !== element)),
  )
  const inlineOpen = openThreads?.panel === stream && openThreads.inline === true ? openThreads.threads.join() : null
  const foldedAway =
    inlineOpen !== null &&
    !resolved &&
    inlineOpen.split(",").every((id) => threads.some((thread) => thread.id === id && thread.resolved))
  useEffect(() => {
    if (foldedAway) setOpenThreads(null)
  }, [foldedAway, setOpenThreads])
  const findable = useEffectEvent(onFindable)
  const edit = useEffectEvent(onEdit)
  const save = useEffectEvent(onSave)
  const picked = useEffectEvent(() => onPicked(open.current?.picked(stream, path) ?? null))
  const menu = useEffectEvent((event: MouseEvent) => {
    const now = open.current?.picked(stream, path)
    if (!now) return
    event.preventDefault()
    onMenu(now, { x: event.clientX, y: event.clientY })
  })
  const starting = useEffectEvent(() => text)
  const startingTuning = useEffectEvent(() => tuning)
  const startingAim = useEffectEvent(() => aim)
  const line = useAtomValue(lineAtom(stream))
  const setLine = useAtomSet(lineAtom(stream))
  const startingLine = useEffectEvent(() => line)
  const moved = useEffectEvent((cursor: Omit<Cursor, "path">) => kept.remember(stream, { cursor: { path, ...cursor } }))

  useEffect(() => {
    const parent = holder.current
    if (!parent) return
    const placing = startingAim() === null && startingLine() === null
    if (kept.recall(stream).cursor?.path !== path)
      kept.remember(stream, { cursor: { path, anchor: 0, head: 0 }, scrolls: { edit: { top: 0, left: 0 } } })
    const made = makeEditor(
      parent,
      starting(),
      path,
      { changed: edit, moved, save, thread: threadClicked, blocks: { attach: attached, detach: detached } },
      startingTuning(),
      placing ? kept.recall(stream).cursor : undefined,
    )
    open.current = made
    const keeping = placing ? keepScroll(stream, "edit", made.scroller) : undefined
    made.aim(startingAim())
    findable(made.findable)
    parent.addEventListener("mouseup", picked)
    parent.addEventListener("keyup", picked)
    parent.addEventListener("contextmenu", menu)
    return () => {
      parent.removeEventListener("mouseup", picked)
      parent.removeEventListener("keyup", picked)
      parent.removeEventListener("contextmenu", menu)
      findable(null)
      keeping?.()
      made.destroy()
    }
  }, [path, stream])

  useEffect(() => {
    const made = open.current
    if (made && made.text() !== text) made.replace(text)
  }, [text])

  useEffect(() => {
    if (focused) open.current?.focus()
  }, [focused])

  useEffect(() => open.current?.mark(marks), [marks])

  useEffect(() => open.current?.threads(spots), [spots])

  const { wrapLines, lineNumbers, closeBrackets, fontSize, bracketsByDepth } = tuning
  useEffect(
    () => open.current?.tune({ wrapLines, lineNumbers, closeBrackets, fontSize, bracketsByDepth }),
    [wrapLines, lineNumbers, closeBrackets, fontSize, bracketsByDepth],
  )

  const aimLine = aim?.line
  const aimWhole = aim?.whole
  useEffect(() => {
    open.current?.aim(aimLine === undefined ? null : { line: aimLine, whole: aimWhole === true })
  }, [aimLine, aimWhole])

  useEffect(() => {
    if (line === null || !open.current) return
    open.current.goTo(line)
    setLine(null)
  }, [line, setLine])

  return <div ref={holder} className="editor-edit" data-picks />
}
