import { ensureSyntaxTree } from "@codemirror/language"
import { type EditorState, RangeSet, StateEffect, StateField, type Text } from "@codemirror/state"
import { Decoration, EditorView, GutterMarker, gutterLineClass, WidgetType } from "@codemirror/view"

export const MIN_BLOCK_LINES = 7
export const MAX_BLOCK_LINES = 30
export const AROUND_LINES = 5
export const MORE_LINES = 20
const PARSE_MS = 200

export type Lines = { readonly first: number; readonly last: number }

export type Side = "above" | "below"

export type Excerpt = { readonly anchor: number; readonly from: number; readonly to: number }

export type Aim = { readonly line: number; readonly whole: boolean }

const clamped = (line: number, total: number) => Math.min(Math.max(line, 1), total)

export const around = (line: number, total: number): Lines => ({
  first: Math.max(line - AROUND_LINES, 1),
  last: Math.min(line + AROUND_LINES, total),
})

export const blockAround = (state: EditorState, line: number): Lines | null => {
  const { doc } = state
  const at = doc.line(line)
  const tree = ensureSyntaxTree(state, doc.length, PARSE_MS)
  if (!tree) return null
  const lineOf = (pos: number) => doc.lineAt(pos).number
  const spanOf = ({ from, to }: { from: number; to: number }) => lineOf(to) - lineOf(from) + 1
  const start = at.from + (/^\s*/.exec(at.text)?.[0].length ?? 0)
  let node: ReturnType<typeof tree.resolveInner> | null = tree.resolveInner(Math.min(start, at.to), 1)
  while (node?.parent && spanOf(node) < MIN_BLOCK_LINES) node = node.parent
  if (!node?.parent || spanOf(node) > MAX_BLOCK_LINES) return null
  while (node.parent?.parent && lineOf(node.parent.to) === lineOf(node.to) && spanOf(node.parent) <= MAX_BLOCK_LINES)
    node = node.parent
  return { first: lineOf(node.from), last: lineOf(node.to) }
}

export const excerptLines = (state: EditorState, line: number): Lines => {
  const total = state.doc.lines
  const named = clamped(line, total)
  const block = blockAround(state, named)
  return block && block.first <= named && named <= block.last ? block : around(named, total)
}

export const grownLines = ({ first, last }: Lines, side: Side, more: number | "all", total: number): Lines => {
  if (side === "above") return { first: more === "all" ? 1 : Math.max(first - more, 1), last }
  return { first, last: more === "all" ? total : Math.min(last + more, total) }
}

export const wholeLines = (total: number): Lines => ({ first: 1, last: total })

const toExcerpt = (doc: Text, anchor: number, { first, last }: Lines): Excerpt => ({
  anchor: doc.line(anchor).from,
  from: doc.line(first).from,
  to: doc.line(last).to,
})

const linesOf = (doc: Text, { from, to }: Excerpt): Lines => ({
  first: doc.lineAt(from).number,
  last: doc.lineAt(to).number,
})

export const aimed = StateEffect.define<Aim | null>()

const grew = StateEffect.define<{ side: Side; more: number | "all" }>()

const folded = (state: EditorState, { line, whole }: Aim): Excerpt => {
  const total = state.doc.lines
  const named = clamped(line, total)
  return toExcerpt(state.doc, named, whole ? wholeLines(total) : excerptLines(state, named))
}

const mapped = (value: Excerpt, map: (pos: number, assoc: -1 | 1) => number): Excerpt => ({
  anchor: map(value.anchor, -1),
  from: map(value.from, -1),
  to: map(value.to, 1),
})

export const excerpted = StateField.define<Excerpt | null>({
  create: () => null,
  update: (value, transaction) => {
    let next =
      value && transaction.docChanged ? mapped(value, (pos, assoc) => transaction.changes.mapPos(pos, assoc)) : value
    for (const effect of transaction.effects) {
      if (effect.is(aimed)) next = effect.value && folded(transaction.state, effect.value)
      if (effect.is(grew) && next) {
        const { doc } = transaction.state
        const lines = grownLines(linesOf(doc, next), effect.value.side, effect.value.more, doc.lines)
        next = { ...next, from: doc.line(lines.first).from, to: doc.line(lines.last).to }
      }
    }
    return next
  },
})

export const hiddenAbove = (doc: Text, { from }: Excerpt) => doc.lineAt(from).number - 1

export const hiddenBelow = (doc: Text, { to }: Excerpt) => doc.lines - doc.lineAt(to).number

const countLabel = (count: number, side: Side) => `${count} ${count === 1 ? "line" : "lines"} ${side}`

class Bar extends WidgetType {
  constructor(
    readonly count: number,
    readonly side: Side,
  ) {
    super()
  }

  eq(other: Bar) {
    return other.count === this.count && other.side === this.side
  }

  toDOM(view: EditorView) {
    const bar = document.createElement("button")
    bar.type = "button"
    bar.className = `cm-excerpt-bar cm-excerpt-${this.side}`
    const dots = document.createElement("span")
    dots.className = "cm-excerpt-dots"
    dots.textContent = "⋯"
    const label = document.createElement("span")
    label.className = "cm-excerpt-count"
    label.textContent = countLabel(this.count, this.side)
    const hint = document.createElement("span")
    hint.className = "cm-excerpt-hint"
    hint.textContent = `Click for ${Math.min(MORE_LINES, this.count)} more · ⌥-click for all`
    bar.append(dots, label, hint)
    bar.addEventListener("mousedown", (event) => event.preventDefault())
    bar.addEventListener("click", (event) =>
      view.dispatch({ effects: grew.of({ side: this.side, more: event.altKey ? "all" : MORE_LINES }) }),
    )
    return bar
  }

  ignoreEvent() {
    return true
  }
}

const named = Decoration.line({ class: "cm-excerpt-line" })

const tinted = new (class extends GutterMarker {
  elementClass = "cm-excerpt-line"
})()

const barsAround = (state: EditorState, value: Excerpt) => {
  const { doc } = state
  const above = hiddenAbove(doc, value)
  const below = hiddenBelow(doc, value)
  const ranges = [
    ...(above > 0
      ? [Decoration.replace({ widget: new Bar(above, "above"), block: true }).range(0, value.from - 1)]
      : []),
    named.range(value.anchor),
    ...(below > 0
      ? [Decoration.replace({ widget: new Bar(below, "below"), block: true }).range(value.to + 1, doc.length)]
      : []),
  ]
  return Decoration.set(ranges, true)
}

export const excerptExtensions = [
  excerpted,
  EditorView.decorations.compute([excerpted], (state) => {
    const value = state.field(excerpted)
    return value ? barsAround(state, value) : Decoration.none
  }),
  gutterLineClass.compute([excerpted], (state) => {
    const value = state.field(excerpted)
    return value ? RangeSet.of([tinted.range(value.anchor)]) : RangeSet.empty
  }),
]
