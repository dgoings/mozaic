import { type Extension, RangeSetBuilder, StateEffect, type Text } from "@codemirror/state"
import { Decoration, type DecorationSet, type EditorView, ViewPlugin, type ViewUpdate } from "@codemirror/view"
import { depthClass, depthRuns } from "./brackets.ts"
import type { Role } from "./syntaxRoles.ts"
import { type LineState, type Run, sameState, tokenizedLine } from "./textmate.ts"

type Depthed = Run & { readonly depth?: number | null }

type Colored = {
  readonly text: string
  readonly start: LineState | null
  readonly end: LineState
  readonly depth: number
  readonly after: number
  readonly runs: readonly Depthed[]
}

type Stop = (next: number) => boolean

const SLICE_MS = 5

const marks = new Map<string, Decoration>()

const markFor = (role: Role | null, depth: number | null | undefined) => {
  const classes = [role ? `tok-${role}` : "", depth === null || depth === undefined ? "" : depthClass(depth)]
    .filter(Boolean)
    .join(" ")
  const known = marks.get(classes)
  if (known) return known
  const made = Decoration.mark({ class: classes })
  marks.set(classes, made)
  return made
}

const refreshed = StateEffect.define<null>()

const whenIdle = (run: () => void) =>
  typeof requestIdleCallback === "function" ? requestIdleCallback(run) : window.setTimeout(run, 16)

const through =
  (last: number): Stop =>
  (next) =>
    next > last

const forMilliseconds = (limit: number): Stop => {
  const started = performance.now()
  return () => performance.now() - started > limit
}

class Coloring {
  lines: (Colored | undefined)[]
  frontier = 0
  trusted = -1
  decorations: DecorationSet = Decoration.none
  scheduled = false
  gone = false

  constructor(
    readonly view: EditorView,
    readonly id: string,
    readonly byDepth: boolean,
  ) {
    this.lines = new Array<Colored | undefined>(view.state.doc.lines).fill(undefined)
    this.catchUp(view.state.doc)
    this.decorations = this.decorate(view.state.doc)
    this.schedule()
  }

  update(update: ViewUpdate) {
    const doc = update.state.doc
    if (update.docChanged) this.edited(update)
    if (update.docChanged || update.viewportChanged) this.catchUp(doc)
    const asked = update.transactions.some((transaction) => transaction.effects.some((effect) => effect.is(refreshed)))
    if (update.docChanged || update.viewportChanged || asked) this.decorations = this.decorate(doc)
    this.schedule()
  }

  destroy() {
    this.gone = true
  }

  lastVisible(doc: Text) {
    const end = this.view.visibleRanges.at(-1)?.to ?? 0
    return doc.lineAt(Math.min(end, doc.length)).number - 1
  }

  catchUp(doc: Text) {
    const last = this.lastVisible(doc)
    if (this.frontier <= last) this.advance(doc, through(last))
  }

  edited(update: ViewUpdate) {
    const before = update.startState.doc
    const after = update.state.doc
    let first = Number.POSITIVE_INFINITY
    let lastOld = -1
    let lastNew = -1
    update.changes.iterChangedRanges((fromA, toA, _fromB, toB) => {
      first = Math.min(first, before.lineAt(fromA).number - 1)
      lastOld = Math.max(lastOld, before.lineAt(toA).number - 1)
      lastNew = Math.max(lastNew, after.lineAt(toB).number - 1)
    })
    if (first === Number.POSITIVE_INFINITY) return
    this.trusted = this.frontier > lastOld ? this.frontier + (after.lines - before.lines) : -1
    this.lines = [
      ...this.lines.slice(0, first),
      ...new Array<Colored | undefined>(lastNew - first + 1).fill(undefined),
      ...this.lines.slice(lastOld + 1),
    ]
    this.frontier = Math.min(this.frontier, first)
    this.advance(after, through(Math.max(lastNew, this.lastVisible(after))))
  }

  advance(doc: Text, stop: Stop) {
    let at = this.frontier
    let start = at === 0 ? null : (this.lines[at - 1]?.end ?? null)
    let depth = at === 0 ? 0 : (this.lines[at - 1]?.after ?? 0)
    while (at < doc.lines) {
      const text = doc.line(at + 1).text
      const known = this.lines[at]
      if (at < this.trusted && known && known.text === text && sameState(known.start, start) && known.depth === depth) {
        at = this.trusted
        break
      }
      const made = tokenizedLine(this.id, text, start)
      if (!made) break
      const shown = this.byDepth ? depthRuns(made.runs, depth) : { runs: made.runs, end: depth }
      this.lines[at] = { text, start, end: made.end, depth, after: shown.end, runs: shown.runs }
      start = made.end
      depth = shown.end
      at += 1
      if (stop(at)) break
    }
    this.frontier = Math.max(this.frontier, at)
    if (this.frontier >= this.trusted) this.trusted = -1
  }

  schedule() {
    if (this.scheduled || this.gone || this.frontier >= this.view.state.doc.lines) return
    this.scheduled = true
    whenIdle(() => {
      this.scheduled = false
      if (this.gone) return
      this.advance(this.view.state.doc, forMilliseconds(SLICE_MS))
      this.view.dispatch({ effects: refreshed.of(null) })
    })
  }

  decorate(doc: Text) {
    const builder = new RangeSetBuilder<Decoration>()
    let done = -1
    for (const { from, to } of this.view.visibleRanges) {
      const last = doc.lineAt(Math.min(to, doc.length)).number - 1
      for (let at = Math.max(doc.lineAt(Math.min(from, doc.length)).number - 1, done + 1); at <= last; at++) {
        this.paint(builder, doc, at)
        done = at
      }
    }
    return builder.finish()
  }

  paint(builder: RangeSetBuilder<Decoration>, doc: Text, at: number) {
    const line = doc.line(at + 1)
    const colored = this.lines[at]
    if (!colored || colored.text !== line.text) return
    let offset = line.from
    for (const { text, role, depth } of colored.runs) {
      if (role || depth !== null) builder.add(offset, offset + text.length, markFor(role, depth))
      offset += text.length
    }
  }
}

export const textmateColors = (id: string, byDepth = false): Extension =>
  ViewPlugin.define((view) => new Coloring(view, id, byDepth), { decorations: (plugin) => plugin.decorations })
