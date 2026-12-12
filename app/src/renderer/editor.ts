import { closeBrackets, closeBracketsKeymap } from "@codemirror/autocomplete"
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands"
import { bracketMatching, indentOnInput, syntaxHighlighting } from "@codemirror/language"
import { highlightSelectionMatches, searchKeymap } from "@codemirror/search"
import { Compartment, EditorSelection, EditorState, RangeSet, StateEffect, StateField } from "@codemirror/state"
import {
  Decoration,
  type DecorationSet,
  drawSelection,
  EditorView,
  GutterMarker,
  gutter,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
  WidgetType,
} from "@codemirror/view"
import type { Mark } from "../generated/mozaic_ui.ts"
import { type Glyph, glyphsByLine } from "./diagnostics.ts"
import { type Aim, aimed, type Excerpt, excerptExtensions, excerpted } from "./excerpt.ts"
import { type Findable, type Match, matchesIn } from "./find.ts"
import { mozaicHighlighter } from "./highlighting.ts"
import { describePath, grammarFor } from "./languages.ts"
import type { Cursor } from "./panelMemory.ts"
import { fileLines, type Picked } from "./selections.ts"
import { loadGrammar } from "./textmate.ts"
import { textmateColors } from "./textmateView.ts"

export type EditorTuning = {
  readonly wrapLines: boolean
  readonly lineNumbers: boolean
  readonly closeBrackets: boolean
  readonly fontSize: number
  readonly bracketsByDepth?: boolean
}

export const BASE_FONT_SIZE = 13

const tuned = (tuning: EditorTuning) => [
  tuning.lineNumbers ? [lineNumbers(), highlightActiveLineGutter()] : [],
  tuning.closeBrackets ? [closeBrackets(), keymap.of(closeBracketsKeymap)] : [],
  tuning.wrapLines ? EditorView.lineWrapping : [],
  EditorView.theme({ "&": { fontSize: `${tuning.fontSize}px` } }),
]

const theme = EditorView.theme(
  {
    "&": { height: "100%", backgroundColor: "var(--term-bg)", color: "var(--fg)" },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": { fontFamily: "var(--font-mono)", lineHeight: "1.5" },
    ".cm-content": { caretColor: "var(--accent)" },
    ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--accent)" },
    "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection":
      {
        backgroundColor: "var(--selection)",
      },
    ".cm-gutters": { backgroundColor: "var(--term-bg)", color: "var(--muted)", border: "none" },
    ".cm-activeLine": { backgroundColor: "color-mix(in srgb, var(--surface) 45%, transparent)" },
    ".cm-activeLineGutter": { backgroundColor: "transparent", color: "var(--muted)" },
    ".cm-matchingBracket": { backgroundColor: "var(--accent-soft)", color: "var(--fg)" },
    ".cm-selectionMatch": { backgroundColor: "color-mix(in srgb, var(--selection) 50%, transparent)" },
    ".cm-searchMatch, .cm-find-match": { backgroundColor: "color-mix(in srgb, var(--yellow) 30%, transparent)" },
    ".cm-find-current": { backgroundColor: "color-mix(in srgb, var(--yellow) 70%, transparent)", color: "var(--bg)" },
    ".cm-mark": { textDecoration: "underline wavy", textDecorationSkipInk: "none", textUnderlineOffset: "3px" },
    ".cm-mark.cm-mark-bad": { textDecorationColor: "var(--bad)" },
    ".cm-mark.cm-mark-warn": { textDecorationColor: "var(--warn)" },
    ".cm-mark.cm-mark-ok": { textDecorationColor: "var(--ok)" },
    ".cm-mark.cm-mark-info": { textDecorationColor: "var(--accent)" },
    ".cm-mark.cm-mark-idle": { textDecorationColor: "var(--faint)" },
    ".cm-problem-gutter .cm-gutterElement": {
      display: "flex",
      alignItems: "center",
      justifyContent: "center",
      padding: "0 3px 0 5px",
    },
    ".cm-problem-glyph": { fontSize: "9px", lineHeight: "1" },
    ".cm-problem-bad": { color: "var(--bad)" },
    ".cm-problem-warn": { color: "var(--warn)" },
    ".cm-mark-line.cm-mark-bad": { backgroundColor: "color-mix(in srgb, var(--bad) 10%, transparent)" },
    ".cm-mark-line.cm-mark-warn": { backgroundColor: "color-mix(in srgb, var(--warn) 10%, transparent)" },
    ".cm-line.cm-excerpt-line, .cm-gutterElement.cm-excerpt-line": {
      backgroundColor: "color-mix(in srgb, var(--accent) 16%, transparent)",
    },
    ".cm-excerpt-bar": {
      display: "flex",
      alignItems: "center",
      gap: "8px",
      width: "100%",
      padding: "4px 12px",
      border: "none",
      borderRadius: "0",
      font: "inherit",
      fontSize: "12px",
      textAlign: "left",
      color: "var(--muted)",
      cursor: "pointer",
      backgroundColor: "color-mix(in srgb, var(--surface) 70%, var(--term-bg))",
    },
    ".cm-excerpt-bar:hover, .cm-excerpt-bar:focus-visible": { color: "var(--fg)" },
    ".cm-excerpt-hint": { marginLeft: "auto", visibility: "hidden" },
    ".cm-excerpt-bar:hover .cm-excerpt-hint, .cm-excerpt-bar:focus-visible .cm-excerpt-hint": { visibility: "visible" },
    ".cm-panels": { backgroundColor: "var(--surface)", color: "var(--fg)" },
  },
  { dark: true },
)

const FIND_KEYS = new Set(["Mod-f", "F3", "Mod-g"])

const keptSearchKeys = searchKeymap.filter(({ key }) => key === undefined || !FIND_KEYS.has(key))

const matchedText = Decoration.mark({ class: "cm-find-match" })

const current = Decoration.mark({ class: "cm-find-current" })

const decorated = () => {
  const set = StateEffect.define<DecorationSet>()
  const field = StateField.define<DecorationSet>({
    create: () => Decoration.none,
    update: (shown, transaction) =>
      transaction.effects.reduce(
        (next, effect) => (effect.is(set) ? effect.value : next),
        shown.map(transaction.changes),
      ),
    provide: (shown) => EditorView.decorations.from(shown),
  })
  return { set, field }
}

const found = decorated()

const marked = decorated()

const markRanges = (state: EditorState, marks: readonly Mark[]) =>
  Decoration.set(
    marks.flatMap(({ line, column, tone, message }) => {
      if (line < 1 || line > state.doc.lines) return []
      const at = state.doc.line(line)
      const attributes = { title: message }
      const shown = Decoration.line({ class: `cm-mark-line cm-mark-${tone}`, attributes }).range(at.from)
      const start = column === null ? at.from : Math.min(at.from + column - 1, at.to)
      const word = column === null ? null : state.wordAt(start)
      const from = word?.from ?? start
      const to = word?.to ?? (column === null ? at.to : Math.min(start + 1, at.to))
      if (from >= to) return [shown]
      return [shown, Decoration.mark({ class: `cm-mark cm-mark-${tone}`, attributes }).range(from, to)]
    }),
    true,
  )

export type ThreadSpot = {
  readonly threads: readonly string[]
  readonly from: number
  readonly to: number
  readonly count: number
  readonly open: boolean
}

type ThreadClicked = (threads: readonly string[], anchor: DOMRect) => void

class ThreadMarker extends GutterMarker {
  constructor(
    private readonly spot: ThreadSpot,
    private readonly clicked: ThreadClicked,
  ) {
    super()
  }

  override eq(other: GutterMarker) {
    return (
      other instanceof ThreadMarker &&
      other.spot.count === this.spot.count &&
      other.spot.threads.join() === this.spot.threads.join()
    )
  }

  override toDOM() {
    const button = document.createElement("button")
    button.type = "button"
    button.className = "gutter-thread"
    button.textContent = `💬${this.spot.count}`
    button.setAttribute("aria-label", `Open thread · ${this.spot.count} comments`)
    button.addEventListener("click", () => this.clicked(this.spot.threads, button.getBoundingClientRect()))
    return button
  }
}

const threadTint = (spot: ThreadSpot) =>
  Decoration.mark({ class: spot.open ? "cm-thread cm-thread-open" : "cm-thread" }).range(spot.from, spot.to)

const threadTints = decorated()

const gutterMarkers = () => {
  const set = StateEffect.define<RangeSet<GutterMarker>>()
  const field = StateField.define<RangeSet<GutterMarker>>({
    create: () => RangeSet.empty,
    update: (shown, transaction) =>
      transaction.effects.reduce(
        (next, effect) => (effect.is(set) ? effect.value : next),
        shown.map(transaction.changes),
      ),
  })
  return { set, field }
}

const threadMarkers = gutterMarkers()

const problemMarkers = gutterMarkers()

class ProblemMarker extends GutterMarker {
  constructor(private readonly glyph: Glyph) {
    super()
  }

  override eq(other: GutterMarker) {
    return (
      other instanceof ProblemMarker &&
      other.glyph.tone === this.glyph.tone &&
      other.glyph.message === this.glyph.message
    )
  }

  override toDOM() {
    const error = this.glyph.tone === "bad"
    const shape = document.createElement("span")
    shape.className = `cm-problem-glyph cm-problem-${this.glyph.tone}`
    shape.setAttribute("role", "img")
    shape.setAttribute("aria-label", error ? "Error" : "Warning")
    shape.title = this.glyph.message
    shape.textContent = error ? "■" : "▲"
    return shape
  }
}

const problemGlyphs = (state: EditorState, marks: readonly Mark[]) =>
  RangeSet.of(
    [...glyphsByLine(marks)]
      .filter(([line]) => line >= 1 && line <= state.doc.lines)
      .map(([line, glyph]) => new ProblemMarker(glyph).range(state.doc.line(line).from)),
    true,
  )

const threadMarkersFor = (state: EditorState, spots: readonly ThreadSpot[], clicked: ThreadClicked) =>
  RangeSet.of(
    spots.map((spot) => new ThreadMarker(spot, clicked).range(state.doc.lineAt(spot.from).from)),
    true,
  )

export type ThreadBlockHome = {
  readonly attach: (element: HTMLElement, threads: readonly string[]) => void
  readonly detach: (element: HTMLElement, threads: readonly string[]) => void
}

const BLOCK_HEIGHT = 140

class ThreadBlock extends WidgetType {
  constructor(
    private readonly threads: readonly string[],
    private readonly home: ThreadBlockHome,
  ) {
    super()
  }

  override eq(other: WidgetType) {
    return other instanceof ThreadBlock && other.threads.join() === this.threads.join()
  }

  override get estimatedHeight() {
    return BLOCK_HEIGHT
  }

  override toDOM() {
    const element = document.createElement("div")
    element.className = "cm-thread-block"
    this.home.attach(element, this.threads)
    return element
  }

  override destroy(element: HTMLElement) {
    this.home.detach(element, this.threads)
  }
}

const threadBlocks = decorated()

export const threadBlocksFor = (state: EditorState, spots: readonly ThreadSpot[], home: ThreadBlockHome) =>
  Decoration.set(
    spots
      .filter((spot) => spot.open)
      .map((spot) =>
        Decoration.widget({ widget: new ThreadBlock(spot.threads, home), block: true, side: 1 }).range(
          state.doc.lineAt(spot.from).to,
        ),
      ),
    true,
  )

export type Editor = {
  readonly findable: Findable
  readonly mark: (marks: readonly Mark[]) => void
  readonly threads: (spots: readonly ThreadSpot[]) => void
  readonly focus: () => void
  readonly scroller: HTMLElement
  readonly picked: (panel: string, path: string) => Picked | null
  readonly goTo: (line: number) => void
  readonly aim: (aim: Aim | null) => void
  readonly text: () => string
  readonly replace: (text: string) => void
  readonly tune: (tuning: EditorTuning) => void
  readonly destroy: () => void
}

type Handlers = {
  readonly changed: (text: string) => void
  readonly moved: (cursor: Omit<Cursor, "path">) => void
  readonly save: () => void
  readonly thread: ThreadClicked
  readonly blocks: ThreadBlockHome
}

const selectionAt = (cursor: Cursor | undefined, length: number) =>
  cursor && EditorSelection.single(Math.min(cursor.anchor, length), Math.min(cursor.head, length))

export const editor = (
  parent: HTMLElement,
  text: string,
  path: string,
  handlers: Handlers,
  tuning: EditorTuning,
  cursor?: Cursor,
): Editor => {
  const language = new Compartment()
  const coloring = new Compartment()
  const tunable = new Compartment()
  const view = new EditorView({
    parent,
    state: EditorState.create({
      doc: text,
      selection: selectionAt(cursor, text.length),
      extensions: [
        problemMarkers.field,
        gutter({
          class: "cm-problem-gutter",
          markers: (view) => view.state.field(problemMarkers.field),
          initialSpacer: () => new ProblemMarker({ tone: "bad", message: "" }),
        }),
        tunable.of(tuned(tuning)),
        history(),
        drawSelection(),
        indentOnInput(),
        bracketMatching(),
        highlightActiveLine(),
        highlightSelectionMatches(),
        excerptExtensions,
        found.field,
        marked.field,
        threadTints.field,
        threadBlocks.field,
        threadMarkers.field,
        gutter({
          class: "cm-thread-gutter",
          markers: (view) => view.state.field(threadMarkers.field),
        }),
        coloring.of(syntaxHighlighting(mozaicHighlighter)),
        theme,
        language.of([]),
        keymap.of([
          {
            key: "Mod-s",
            preventDefault: true,
            run: () => {
              handlers.save()
              return true
            },
          },
          indentWithTab,
          ...defaultKeymap,
          ...keptSearchKeys,
          ...historyKeymap,
        ]),
        EditorView.updateListener.of((update) => {
          if (update.docChanged) handlers.changed(update.state.doc.toString())
          if (update.selectionSet) {
            const { anchor, head } = update.state.selection.main
            handlers.moved({ anchor, head })
          }
        }),
      ],
    }),
  })
  let aim: Aim | null = null
  let first: Excerpt | null = null
  const described = describePath(path)
  described?.load().then((support) => {
    const untouched = aim !== null && view.state.field(excerpted) === first
    view.dispatch({ effects: [language.reconfigure(support), ...(untouched ? [aimed.of(aim)] : [])] })
    first = view.state.field(excerpted)
  })
  let destroyed = false
  let grammarId: string | null = null
  let byDepth = tuning.bracketsByDepth === true
  const grammar = described ? grammarFor(described.name) : null
  const colored = () => {
    if (grammarId && !destroyed) view.dispatch({ effects: coloring.reconfigure(textmateColors(grammarId, byDepth)) })
  }
  if (grammar)
    void loadGrammar(grammar).then(
      () => {
        grammarId = grammar
        colored()
      },
      () => undefined,
    )
  let matches: readonly Match[] = []
  const paint = (at: number | null) =>
    view.dispatch({
      effects: found.set.of(
        Decoration.set(matches.map(({ from, to }, index) => (index === at ? current : matchedText).range(from, to))),
      ),
    })
  return {
    findable: {
      find: (query, matchCase) => {
        matches = matchesIn(view.state.doc.toString(), query, matchCase)
        paint(null)
        return matches.length
      },
      show: (at) => {
        const match = matches[at]
        if (!match) return
        paint(at)
        view.dispatch({
          selection: { anchor: match.from, head: match.to },
          effects: EditorView.scrollIntoView(match.from, { y: "center" }),
        })
      },
      clear: () => {
        matches = []
        paint(null)
      },
      selected: () => {
        const { from, to } = view.state.selection.main
        return view.state.sliceDoc(from, to)
      },
      focus: () => view.focus(),
    },
    mark: (marks) =>
      view.dispatch({
        effects: [
          marked.set.of(markRanges(view.state, marks)),
          problemMarkers.set.of(problemGlyphs(view.state, marks)),
        ],
      }),
    threads: (spots) =>
      view.dispatch({
        effects: [
          threadTints.set.of(Decoration.set(spots.map(threadTint), true)),
          threadBlocks.set.of(threadBlocksFor(view.state, spots, handlers.blocks)),
          threadMarkers.set.of(threadMarkersFor(view.state, spots, handlers.thread)),
        ],
      }),
    focus: () => view.focus(),
    scroller: view.scrollDOM,
    goTo: (line) => {
      const at = view.state.doc.line(Math.min(Math.max(line, 1), view.state.doc.lines)).from
      view.dispatch({ selection: { anchor: at }, effects: EditorView.scrollIntoView(at, { y: "center" }) })
    },
    aim: (next) => {
      aim = next
      view.dispatch({ effects: aimed.of(next) })
      first = view.state.field(excerpted)
    },
    picked: (panel, path) => {
      const range = view.state.selection.main
      const at = view.coordsAtPos(range.from)
      if (range.empty || !at) return null
      const { doc } = view.state
      const end = doc.lineAt(range.to)
      const last = range.to === end.from ? end.number - 1 : end.number
      const firstLine = doc.lineAt(range.from).number
      const text = view.state.sliceDoc(range.from, range.to)
      const selection = fileLines(panel, path, text, firstLine, Math.max(firstLine, last))
      return { selection, at: { x: at.left, y: at.top } }
    },
    text: () => view.state.doc.toString(),
    replace: (next) => view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: next } }),
    tune: (next) => {
      view.dispatch({ effects: tunable.reconfigure(tuned(next)) })
      const depth = next.bracketsByDepth === true
      if (depth === byDepth) return
      byDepth = depth
      colored()
    },
    destroy: () => {
      destroyed = true
      view.destroy()
    },
  }
}
