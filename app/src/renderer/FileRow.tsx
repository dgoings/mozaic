import { Schema } from "effect"
import { type CSSProperties, type MouseEvent, useEffect, useEffectEvent, useRef, useState } from "react"
import { type Branch, TreeNode } from "../generated/mozaic_ui.ts"
import type { Point } from "./canvas.ts"
import type { Connection } from "./connection.ts"
import { FileIcon, FolderIcon, LinkMark } from "./fileIcons.tsx"
import { type Folding, goneFrom, isOpen, nodeKey, type Relisting, shown, timesChanged } from "./fileTree.ts"
import { type Answering, answered, failure } from "./requests.ts"

const decodeNodes = Schema.decodeUnknownSync(Schema.Array(TreeNode))

export type Rows = {
  readonly connection: Connection
  readonly stream: string
  readonly folding: Folding
  readonly hidden: boolean
  readonly empty: string | null
  readonly selected: string | null
  readonly relisting: Relisting
  readonly revealed: string | null
  readonly focusing: string | null
  readonly onFocused: () => void
  readonly onClick: (node: TreeNode, clicks: number) => void
  readonly onOpen: (node: TreeNode) => void
  readonly onMenu: (node: TreeNode, at: Point) => void
  readonly onGone: (paths: readonly string[]) => void
}

const indented = (depth: number) => ({ "--depth": depth }) as CSSProperties

type RowProps = { node: TreeNode; depth: number; open: boolean; rows: Rows }

export function FileRow({ node, depth, open, rows }: RowProps) {
  const row = useRef<HTMLButtonElement>(null)
  const folder = node.branch !== null
  const revealed = rows.revealed !== null && rows.revealed === node.path
  const focusing = rows.focusing !== null && rows.focusing === node.path
  const focused = useEffectEvent(() => rows.onFocused())
  useEffect(() => {
    if (revealed) row.current?.scrollIntoView?.({ block: "nearest" })
    if (focusing) {
      row.current?.focus()
      focused()
    }
  }, [revealed, focusing])
  const classes = [
    "tree-entry",
    folder && "branch",
    node.hidden === true && "dotfile",
    rows.selected !== null && rows.selected === node.path && "selected",
  ]
  return (
    <button
      ref={row}
      type="button"
      role="treeitem"
      aria-level={depth + 2}
      aria-expanded={folder ? open : undefined}
      aria-selected={rows.selected === node.path}
      className={classes.filter(Boolean).join(" ")}
      style={indented(depth)}
      title={node.path ?? undefined}
      onClick={(event) => rows.onClick(node, event.detail)}
      onDoubleClick={() => rows.onOpen(node)}
      onContextMenu={(event: MouseEvent) => {
        if (node.path === null) return
        event.preventDefault()
        rows.onMenu(node, { x: event.clientX, y: event.clientY })
      }}
    >
      <span className="tree-mark" aria-hidden="true" />
      {folder ? <FolderIcon open={open} /> : <FileIcon name={node.label} />}
      <span className="tree-name">{node.label}</span>
      {node.link === true && <LinkMark />}
    </button>
  )
}

function Entry({ node, depth, rows }: { node: TreeNode; depth: number; rows: Rows }) {
  if (node.path === null && node.action === null && node.branch === null)
    return (
      <p className="hint tree-more" style={indented(depth)}>
        {node.label}
      </p>
    )
  const open = node.branch !== null && node.path !== null && isOpen(rows.folding, node.path, false)
  return (
    <>
      <FileRow node={node} depth={depth} open={open} rows={rows} />
      {open && node.branch && <Folder branch={node.branch} depth={depth + 1} rows={rows} />}
    </>
  )
}

export function Folder({ branch, depth, rows }: { branch: Branch; depth: number; rows: Rows }) {
  const { connection, stream } = rows
  const { request, payload, lists } = branch
  const [nodes, setNodes] = useState<readonly TreeNode[]>()
  const [problem, setProblem] = useState<string>()
  const asked = useRef(0)
  const listed = useRef<readonly TreeNode[]>(undefined)
  const changed = timesChanged(rows.relisting, lists)
  const heard = useRef(changed)

  const list = useEffectEvent((answering: Answering, request: string, payload: string) => {
    asked.current += 1
    const mine = asked.current
    answered(answering, request, payload).then(
      (reply) => {
        if (mine !== asked.current) return
        const after = decodeNodes(reply)
        const left = listed.current === undefined ? [] : goneFrom(listed.current, after)
        if (left.length > 0) rows.onGone(left)
        listed.current = after
        setProblem(undefined)
        setNodes(after)
      },
      (error: unknown) => {
        if (mine === asked.current) setProblem(failure(error))
      },
    )
  })
  const again = useEffectEvent(() => list({ connection, stream }, request, payload))

  useEffect(() => list({ connection, stream }, request, payload), [connection, stream, request, payload])

  useEffect(() => {
    if (changed === heard.current) return
    heard.current = changed
    again()
  }, [changed])

  if (problem)
    return (
      <p className="hint tree-empty" style={indented(depth)}>
        {problem}
      </p>
    )
  if (!nodes) return null
  const visible = shown(nodes, rows.hidden)
  if (visible.length === 0)
    return rows.empty === null ? null : (
      <p className="hint tree-empty" style={indented(depth)}>
        {rows.empty}
      </p>
    )
  return visible.map((node) => <Entry key={nodeKey(node)} node={node} depth={depth} rows={rows} />)
}
