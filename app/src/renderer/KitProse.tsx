import { useAtomValue } from "@effect/atom-react"
import { useContext, useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from "react"
import type { Code, Prose, Table } from "../generated/mozaic_ui.ts"
import { lookAtom } from "./atoms.ts"
import { ChoiceMenu } from "./ChoiceMenu.tsx"
import type { Point } from "./canvas.ts"
import type { Connection } from "./connection.ts"
import { diffLanguage } from "./detection.ts"
import { codeSpot, fileName, inFolder, linkedText, type Spot } from "./files.ts"
import { diffParts, isDiff } from "./highlighting.ts"
import { home, nameOf } from "./home.ts"
import { drawWhenLoaded } from "./languages.ts"
import { codeFragment, markdown } from "./markdown.ts"
import { OpenBeside } from "./panel.ts"
import { landing, missing, pathsFound, shownFolder } from "./pathLinks.ts"
import { failure } from "./requests.ts"
import { useStreamed } from "./streaming.ts"

export function MarkdownView({ text, language = null }: { text: string; language?: string | null }) {
  const holder = useRef<HTMLDivElement>(null)
  const { codeColors, bracketsByDepth } = useAtomValue(lookAtom)

  useLayoutEffect(
    () => drawWhenLoaded(() => holder.current?.replaceChildren(markdown(text, language, codeColors, bracketsByDepth))),
    [text, language, codeColors, bracketsByDepth],
  )

  useEffect(() => {
    const shown = holder.current
    const follow = (event: MouseEvent) => {
      const link = event.target instanceof Element ? event.target.closest("a[href]") : null
      if (!link) return
      event.preventDefault()
      window.open(link.getAttribute("href") ?? "")
    }
    shown?.addEventListener("click", follow)
    return () => shown?.removeEventListener("click", follow)
  }, [])

  return <div ref={holder} className="markdown kit-markdown" />
}

export function CodeView({ code }: { code: Code }) {
  const holder = useRef<HTMLElement>(null)
  const { codeColors, bracketsByDepth } = useAtomValue(lookAtom)
  const { fence, inner: named } = diffParts(code.language)
  const inner = isDiff(fence) ? (named ?? diffLanguage(code.text, codeColors === "full")) : null
  useLayoutEffect(
    () => drawWhenLoaded(() => holder.current?.replaceChildren(codeFragment(code.text, fence, inner, bracketsByDepth))),
    [code.text, fence, inner, bracketsByDepth],
  )
  return (
    <pre className="kit-code">
      <code ref={holder} />
    </pre>
  )
}

export function TableView({ table }: { table: Table }) {
  const cell = (value: string, at: number) => {
    const key = `${at}:${value}`
    return <td key={key}>{value}</td>
  }
  return (
    <div className="kit-table-frame">
      <table className="kit-table">
        <thead>
          <tr>
            {table.columns.map((column, at) => {
              const key = `${at}:${column}`
              return (
                <th key={key} scope="col">
                  {column}
                </th>
              )
            })}
          </tr>
        </thead>
        <tbody>
          {table.rows.map((row, line) => {
            const key = `${line}:${row[0] ?? ""}`
            return <tr key={key}>{row.map(cell)}</tr>
          })}
        </tbody>
      </table>
    </div>
  )
}

type ProseProps = {
  connection: Connection
  stream: string
  pkg: string
  prose: Prose
  onProblem?: (problem: string | undefined) => void
}

type Picking = { readonly at: Point; readonly paths: readonly string[]; readonly line: number | null }

export function ProseView({ connection, stream, pkg, prose, onProblem }: ProseProps) {
  const holder = useRef<HTMLDivElement>(null)
  const openBeside = useContext(OpenBeside)
  const { codeColors, bracketsByDepth, openFiles } = useAtomValue(lookAtom)
  const [picking, setPicking] = useState<Picking>()
  const folder = prose.folder ?? "/"
  const text = prose.text + useStreamed(connection, stream, pkg, prose.streaming)
  useLayoutEffect(
    () =>
      drawWhenLoaded(() =>
        holder.current?.replaceChildren(markdown(text, prose.language, codeColors, bracketsByDepth)),
      ),
    [text, prose.language, codeColors, bracketsByDepth],
  )

  const open = (path: string, line: number | null, second: boolean) => openBeside(path, stream, { line, second })

  const openFound = async (spot: Spot, at: Point, second: boolean) => {
    const { opens } = prose
    if (!opens) return open(inFolder(spot, folder).path, spot.line, second)
    onProblem?.(undefined)
    try {
      const found = await pathsFound({ connection, stream }, pkg, opens, spot.path, folder)
      const landed = landing(found, openFiles.several)
      if (landed.kind === "missing") return onProblem?.(missing(spot.path, nameOf(folder)))
      if (landed.kind === "pick") return setPicking({ at, paths: landed.paths, line: spot.line })
      for (const [index, path] of landed.paths.entries()) open(path, spot.line, second || index > 0)
    } catch (error) {
      onProblem?.(failure(error))
    }
  }

  const follow = useEffectEvent((event: MouseEvent) => {
    if (!(event.target instanceof Element)) return
    const link = event.target.closest("a[href]")
    const href = link?.getAttribute("href") ?? ""
    const linked = link && openFiles.markdownLinks ? linkedText(href) : null
    const code = openFiles.codePaths ? event.target.closest("code.path") : null
    const spot = linked === null ? code && codeSpot(code.textContent ?? "", home) : { path: linked, line: null }
    if (spot) {
      event.preventDefault()
      openFound(spot, { x: event.clientX, y: event.clientY }, event.metaKey)
    } else if (link) {
      event.preventDefault()
      window.open(href)
    }
  })

  useEffect(() => {
    const held = holder.current
    if (!held) return
    held.addEventListener("click", follow)
    return () => held.removeEventListener("click", follow)
  }, [])

  return (
    <>
      <div
        ref={holder}
        className={`agent-text markdown code-${codeColors}`}
        data-paths={openFiles.codePaths || undefined}
      />
      {picking && (
        <ChoiceMenu
          at={picking.at}
          label="Open which file?"
          choices={picking.paths.map((path) => ({
            label: fileName(path),
            description: shownFolder(path, home),
            run: () => open(path, picking.line, false),
          }))}
          onClose={() => setPicking(undefined)}
        />
      )}
    </>
  )
}
