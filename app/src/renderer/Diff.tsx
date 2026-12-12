import { useAtomValue } from "@effect/atom-react"
import { Cause } from "effect"
import { AsyncResult } from "effect/reactivity"
import { Fragment, useEffect, useLayoutEffect, useRef, useState } from "react"
import type { DiffView as Shown } from "../generated/mozaic_canvas.ts"
import type { Diff } from "../generated/mozaic_ui.ts"
import { lookAtom, textAtom } from "./atoms.ts"
import { type DiffLine, hunks, type Pair, pairs, shownPath, unchangedBefore } from "./diff.ts"
import { highlightedHunk } from "./highlighting.ts"
import { canColor, describePath, preload } from "./languages.ts"
import { sanitized } from "./markdown.ts"

type Colored = ReadonlyMap<DiffLine, string> | null

const marks: Record<DiffLine["kind"], string> = { context: " ", add: "+", remove: "−" }

export function Counts({ added, removed }: { added: number; removed: number }) {
  return (
    <span className="diff-counts">
      <span className="added">+{added}</span> <span className="removed">−{removed}</span>
    </span>
  )
}

export function DiffView({ diff }: { diff: Diff }) {
  const text = useAtomValue(textAtom(diff.patch))
  const { diffView: view, bracketsByDepth } = useAtomValue(lookAtom)
  return (
    <div className="tool-section diff">
      <div className="diff-file">
        <span className="diff-path">{diff.folder === null ? diff.path : shownPath(diff.path, diff.folder)}</span>
        <Counts added={diff.added} removed={diff.removed} />
      </div>
      {AsyncResult.match(text, {
        onInitial: () => null,
        onFailure: (failure) => <pre>{Cause.pretty(failure.cause)}</pre>,
        onSuccess: ({ value }) =>
          value === null ? (
            <p className="tool-label">This was cleared from storage.</p>
          ) : (
            <Hunks
              patch={value}
              exact={diff.exact}
              view={view}
              language={describePath(diff.path)?.name ?? null}
              brackets={bracketsByDepth}
            />
          ),
      })}
    </div>
  )
}

function Hunks({
  patch,
  exact,
  view,
  language,
  brackets,
}: {
  patch: string
  exact: boolean
  view: Shown
  language: string | null
  brackets: boolean
}) {
  const parsed = hunks(patch)
  const [, loaded] = useState(0)
  const ready = language ? canColor(language) : false
  useEffect(() => {
    if (language && !ready)
      void preload([language]).then(
        () => loaded((count) => count + 1),
        () => undefined,
      )
  }, [language, ready])
  return (
    <div className={`diff-body ${view}`}>
      {parsed.map((hunk, index) => {
        const colored = language ? highlightedHunk(hunk.lines, language, brackets) : null
        const unchanged = exact ? unchangedBefore(parsed, index) : 0
        return (
          <Fragment key={`${hunk.oldStart}:${hunk.newStart}`}>
            {unchanged > 0 && (
              <div className="diff-gap">
                ⋯ {unchanged} unchanged {unchanged === 1 ? "line" : "lines"}
              </div>
            )}
            {view === "split"
              ? pairs(hunk.lines).map((pair) => (
                  <SplitRow
                    key={`${pair.left?.old ?? ""}:${pair.right?.new ?? ""}`}
                    pair={pair}
                    exact={exact}
                    colored={colored}
                  />
                ))
              : hunk.lines.map((line) => (
                  <div key={`${line.old ?? ""}:${line.new ?? ""}`} className={`diff-line ${line.kind}`}>
                    <span className="diff-number">{exact ? line.old : null}</span>
                    <span className="diff-number">{exact ? line.new : null}</span>
                    <span className="diff-mark">{marks[line.kind]}</span>
                    <Code line={line} colored={colored} />
                  </div>
                ))}
          </Fragment>
        )
      })}
    </div>
  )
}

function SplitRow({ pair, exact, colored }: { pair: Pair; exact: boolean; colored: Colored }) {
  return (
    <div className="diff-pair">
      <Side line={pair.left} number={exact ? pair.left?.old : null} colored={colored} />
      <Side line={pair.right} number={exact ? pair.right?.new : null} colored={colored} />
    </div>
  )
}

function Side({
  line,
  number,
  colored,
}: {
  line: DiffLine | null
  number: number | null | undefined
  colored: Colored
}) {
  if (!line) return <div className="diff-line empty" />
  return (
    <div className={`diff-line ${line.kind}`}>
      <span className="diff-number">{number ?? null}</span>
      <span className="diff-mark">{marks[line.kind]}</span>
      <Code line={line} colored={colored} />
    </div>
  )
}

function Code({ line, colored }: { line: DiffLine; colored: Colored }) {
  const holder = useRef<HTMLSpanElement>(null)
  const html = colored?.get(line)
  useLayoutEffect(() => {
    if (html !== undefined) holder.current?.replaceChildren(sanitized(html))
  }, [html])
  return (
    <span ref={holder} className="diff-code">
      {html === undefined ? line.text : null}
    </span>
  )
}
