import { useAtomValue } from "@effect/atom-react"
import { toJson } from "@mozaic/wit-json"
import { useState } from "react"
import { markerChipsAtom, marksAtom } from "./atoms.ts"
import type { Connection } from "./connection.ts"
import { countsLabel, countsOf } from "./diagnostics.ts"
import { ItemSegment } from "./ItemSegment.tsx"
import { Problem } from "./Problem.tsx"

type Props = { connection: Connection; path: string }

function Counts({ path }: { path: string }) {
  const counts = countsOf(useAtomValue(marksAtom(path)))
  if (counts.errors + counts.warnings === 0) return null
  return (
    <span className="editor-problems" role="img" aria-label={countsLabel(counts)} title={countsLabel(counts)}>
      {counts.warnings > 0 && <span className="editor-problems-warn">⚠ {counts.warnings}</span>}
      {counts.warnings > 0 && counts.errors > 0 && <span aria-hidden="true"> · </span>}
      {counts.errors > 0 && <span className="editor-problems-bad">✕ {counts.errors}</span>}
    </span>
  )
}

export function EditorProblems({ connection, path }: Props) {
  const chips = useAtomValue(markerChipsAtom)
  const [problem, setProblem] = useState<string>()
  if (path === "") return null
  return (
    <>
      <Counts path={path} />
      {chips.map((chip) => (
        <span className="editor-chip" key={`${chip.pkg}/${chip.query}`}>
          <ItemSegment
            connection={connection}
            stream={chip.pkg}
            args={toJson({ path })}
            placed={chip}
            lead={false}
            onProblem={setProblem}
          />
        </span>
      ))}
      {problem && <Problem text={problem} />}
    </>
  )
}
