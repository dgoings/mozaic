import { useAtomValue } from "@effect/atom-react"
import { Schema } from "effect"
import { useEffect, useState } from "react"
import { Repo } from "../generated/mozaic_git.ts"
import { keysAtom, linkedTerminalAtom, terminalRepoAtom } from "./atoms.ts"
import { branched } from "./branchChip.ts"
import type { Connection } from "./connection.ts"
import { GIT_REPO_OF } from "./hosts.ts"
import { FILE } from "./kinds.ts"
import { answered } from "./requests.ts"

const decodeRepo = Schema.decodeUnknownSync(Schema.NullOr(Repo))

type Props = { connection: Connection; panel: string; kind: string }

type Asked = { connection: Connection; path: string; terminal: string; there: Repo | null }

function Branch({ connection, path, terminal, there }: Asked) {
  const [repo, setRepo] = useState<Repo | null>(null)

  useEffect(() => {
    let current = true
    answered({ connection, stream: terminal }, GIT_REPO_OF, JSON.stringify({ path })).then(
      (found) => current && setRepo(decodeRepo(found)),
      () => current && setRepo(null),
    )
    return () => {
      current = false
    }
  }, [connection, path, terminal])

  const shown = branched(repo, there)
  return shown === null ? null : (
    <span className="branch-chip" role="img" aria-label={shown.title} title={shown.title}>
      ⎇ {shown.branch}
    </span>
  )
}

function FileBranch({ connection, panel }: Omit<Props, "kind">) {
  const path = useAtomValue(keysAtom).get(panel) ?? null
  const terminal = useAtomValue(linkedTerminalAtom(panel))
  const there = useAtomValue(terminalRepoAtom(terminal ?? ""))
  if (path === null || terminal === null) return null
  const standing = there === null ? "" : `${there.root}\n${there.branch}`
  return <Branch key={standing} connection={connection} path={path} terminal={terminal} there={there} />
}

export function BranchChip({ connection, panel, kind }: Props) {
  return kind === FILE ? <FileBranch connection={connection} panel={panel} /> : null
}
