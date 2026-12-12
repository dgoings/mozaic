import { useAtomSet, useAtomValue } from "@effect/atom-react"
import { Schema } from "effect"
import { type KeyboardEvent, type MouseEvent, useContext, useEffect, useEffectEvent, useRef, useState } from "react"
import { Repo } from "../generated/mozaic_git.ts"
import type { Action, FileTree, TreeNode, TreeRoot } from "../generated/mozaic_ui.ts"
import { focusedPanelAtom, foldingAtom, keysAtom, placedItemsAtom, revealWantedAtom, settingOnAtom } from "./atoms.ts"
import { badgesOf } from "./Badges.tsx"
import { chooseFile } from "./bridge.ts"
import { type Choice, ChoiceMenu } from "./ChoiceMenu.tsx"
import type { Point } from "./canvas.ts"
import type { Connection } from "./connection.ts"
import { EmptyView } from "./EmptyView.tsx"
import { Folder, type Rows } from "./FileRow.tsx"
import { Glyph } from "./fileIcons.tsx"
import {
  changedIn,
  closedGone,
  collapsed,
  everyFolderAgain,
  folderToAdd,
  foldingFor,
  isOpen,
  NOTHING_RELISTED,
  revealedIn,
  selectionKept,
  toggled,
  within,
} from "./fileTree.ts"
import { GIT_REPO_OF } from "./hosts.ts"
import { ItemSegment } from "./ItemSegment.tsx"
import { useKeptScroll } from "./keptScroll.ts"
import { Problem } from "./Problem.tsx"
import { OpenBeside, type Opening } from "./panel.ts"
import { addFolder, removeFolder } from "./panels.ts"
import { useTextScale } from "./panelsKept.ts"
import { itemsIn } from "./places.ts"
import { RevealOffer } from "./RevealOffer.tsx"
import { answered, failure, requested, settingsSaved } from "./requests.ts"
import { useSelectionMenu } from "./Selections.tsx"
import { wholeFile } from "./selections.ts"
import { scaledStyle } from "./textSize.ts"
import { useTreeKeys } from "./treeKeys.ts"

const COLLAPSE = "M5.5 2.5h8v8M2.5 5.5h8v8h-8zM4.5 9.5h4"
const EYE = "M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8zM8 6a2 2 0 1 0 0 4 2 2 0 0 0 0-4z"
const MORE = "M3.5 8h.01M8 8h.01M12.5 8h.01"
const ADD = "M8 2.5a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11zM8 5.5v5M5.5 8h5"
const ROOT = "M2 4.5h4l1.5 1.5H14v6.5H2z"

type Menu = { readonly at: Point; readonly label: string; readonly choices: readonly Choice[] }

const decodeRepo = Schema.decodeUnknownSync(Schema.NullOr(Repo))

type Offer = { readonly path: string; readonly folder: string }

const decodeChanged = Schema.decodeUnknownSync(
  Schema.fromJsonString(Schema.Struct({ folders: Schema.Array(Schema.String) })),
)

type RootProps = {
  connection: Connection
  root: TreeRoot
  rows: Rows
  onToggle: () => void
  onMenu: (at: Point) => void
  onProblem: (problem: string) => void
}

type NoRootsProps = { title: string | null; icon: string | null; detail: string }

function NoRoots({ title, icon, detail }: NoRootsProps) {
  if (title === null) return <p className="hint explorer-empty">{detail}</p>
  return <EmptyView empty={{ icon, title, detail, action: null }} />
}

function RootView({ connection, root, rows, onToggle, onMenu, onProblem }: RootProps) {
  const placed = itemsIn(useAtomValue(placedItemsAtom), root.place)
  const open = isOpen(rows.folding, root.path, true)
  const menuAt = (event: MouseEvent) => {
    event.preventDefault()
    event.stopPropagation()
    onMenu({ x: event.clientX, y: event.clientY })
  }
  return (
    <>
      <div
        role="treeitem"
        aria-level={1}
        aria-expanded={open}
        tabIndex={-1}
        className="explorer-root"
        aria-label={root.label}
        title={root.path}
        onClick={(event) => {
          if (!(event.target instanceof Element && event.target.closest("button") !== null)) onToggle()
        }}
        onKeyDown={(event: KeyboardEvent) => {
          if (event.target !== event.currentTarget || (event.key !== "Enter" && event.key !== " ")) return
          event.preventDefault()
          onToggle()
        }}
        onContextMenu={menuAt}
      >
        <span className="tree-mark" aria-hidden="true" />
        <span className="root-icon" aria-hidden="true">
          <Glyph d={ROOT} />
        </span>
        <span className="root-name">{root.label}</span>
        {root.detail !== null && <span className="root-detail">{root.detail}</span>}
        {root.strm !== null && placed.length > 0 && (
          <span className="root-items">
            {placed.map((item) => (
              <ItemSegment
                key={`${item.pkg}/${item.query}`}
                connection={connection}
                stream={root.strm ?? ""}
                placed={item}
                lead={false}
                onProblem={onProblem}
              />
            ))}
          </span>
        )}
        <span className="grow" />
        {badgesOf(root.badges)}
        <span className="row-tools">
          <button
            type="button"
            className="row-tool"
            aria-label={`More for ${root.label}`}
            title="More"
            onClick={(event) => {
              event.stopPropagation()
              const box = event.currentTarget.getBoundingClientRect()
              onMenu({ x: box.left, y: box.bottom })
            }}
          >
            <Glyph d={MORE} />
          </button>
        </span>
      </div>
      {open && <Folder branch={root.top} depth={0} rows={rows} />}
    </>
  )
}

type Props = { connection: Connection; stream: string; pkg: string; tree: FileTree }

export function FileTreeView({ connection, stream, pkg, tree }: Props) {
  const holder = useRef<HTMLDivElement>(null)
  useTreeKeys(holder)
  const workspace = tree.workspace
  const folding = useAtomValue(foldingAtom(workspace ?? ""))
  const setFolding = useAtomSet(foldingAtom(workspace ?? ""))
  const settingOn = useAtomValue(settingOnAtom(pkg))
  const hidden = tree.hidden === null ? false : settingOn(tree.hidden, false)
  const [selected, setSelected] = useState<string | null>(null)
  const [menu, setMenu] = useState<Menu>()
  const [problem, setProblem] = useState<string>()
  const [relisting, setRelisting] = useState(NOTHING_RELISTED)
  const [revealed, setRevealed] = useState<string | null>(null)
  const [focusing, setFocusing] = useState<string | null>(null)
  const [offer, setOffer] = useState<Offer | null>(null)
  const wantedReveal = useAtomValue(revealWantedAtom)
  const wantReveal = useAtomSet(revealWantedAtom)
  const focusedPanel = useAtomValue(focusedPanelAtom)
  const focused = useAtomValue(keysAtom).get(focusedPanel ?? "") ?? null
  const actionsFor = useSelectionMenu(connection)
  const roots = tree.roots.map(({ path }) => path)
  const owner = tree.panel ?? stream
  const keepScroll = useKeptScroll(stream, "tree")
  const scale = useTextScale(stream)
  const changed = tree.changed === null ? null : `${pkg}/${tree.changed}`

  useEffect(
    () =>
      connection.listen((message) => {
        if (message._tag === "restarted" && message.value === pkg) setRelisting(everyFolderAgain)
        if (message._tag === "live" && message.strm === stream && message.typ === changed) {
          const { folders } = decodeChanged(message.payload)
          setRelisting((now) => changedIn(now, folders))
        }
      }),
    [connection, stream, pkg, changed],
  )

  const fail = (error: unknown) => setProblem(failure(error))
  const fold = (path: string, root: boolean) => setFolding(foldingFor(toggled(folding, path, root), roots))
  const act = ({ request, payload, strm }: Action) => {
    setProblem(undefined)
    requested({ connection, stream: strm ?? stream }, request, payload).then(setProblem)
  }
  const offered = (path: string, at: Point) => actionsFor(wholeFile(owner, path, pkg), at)

  const openBeside = useContext(OpenBeside)
  const open = (path: string, opening: Opening) => {
    setProblem(undefined)
    openBeside(path, tree.panel, opening)
  }
  const onClick = (node: TreeNode, clicks: number) => {
    setSelected(node.path)
    if (node.branch !== null && node.path !== null) fold(node.path, false)
    else if (node.opens !== null) {
      if (clicks === 1) open(node.opens, { preview: true })
    } else if (node.action) act(node.action)
  }
  const onOpen = (node: TreeNode) => {
    if (node.opens !== null) open(node.opens, {})
  }
  const onMenu = (node: TreeNode, at: Point) => {
    const { action, branch, path, opens: file } = node
    if (path === null) return
    setSelected(path)
    const opens: readonly Choice[] = file
      ? [{ label: "Open", run: () => open(file, {}) }]
      : action
        ? [{ label: "Open", run: () => act(action) }]
        : branch
          ? [{ label: isOpen(folding, path, false) ? "Close folder" : "Open folder", run: () => fold(path, false) }]
          : []
    setMenu({ at, label: node.label, choices: [...opens, ...offered(path, at)] })
  }
  const onRootMenu = (root: TreeRoot, at: Point) => {
    const removes: readonly Choice[] =
      workspace === null
        ? []
        : [
            {
              label: "Remove from Files",
              description: "Takes the folder out of this workspace's Files, leaving it on disk.",
              run: () => removeFolder(connection, workspace, root.path).catch(fail),
            },
          ]
    setMenu({ at, label: root.label, choices: [...removes, ...offered(root.path, at)] })
  }
  const add = async () => {
    if (workspace === null) return
    setProblem(undefined)
    const folder = await chooseFile("folder")
    if (folder !== null) await addFolder(connection, workspace, folder).catch(fail)
  }
  const hide = () => {
    if (tree.hidden === null) return
    setProblem(undefined)
    settingsSaved(connection, pkg, [{ key: [tree.hidden], value: JSON.stringify(!hidden) }]).then(setProblem)
  }

  const reveal = useEffectEvent((path: string) => {
    if (!within(roots, path)) return
    setFolding((now) => revealedIn(now, roots, path))
    setSelected(path)
    setRevealed(path)
  })
  useEffect(() => {
    if (focused !== null) reveal(focused)
  }, [focused])

  const revealTakingFocus = useEffectEvent((path: string) => {
    reveal(path)
    setFocusing(path)
  })
  const offerFolderFor = useEffectEvent((path: string) => {
    const found = (root: string | null) => setOffer({ path, folder: folderToAdd(path, root) })
    answered({ connection, stream }, GIT_REPO_OF, JSON.stringify({ path })).then(
      (repo) => found(decodeRepo(repo)?.root ?? null),
      () => found(null),
    )
  })
  const revealWanted = useEffectEvent((path: string) => {
    if (within(roots, path)) revealTakingFocus(path)
    else if (workspace !== null) offerFolderFor(path)
  })
  useEffect(() => {
    if (wantedReveal === null) return
    wantReveal(null)
    revealWanted(wantedReveal)
  }, [wantedReveal, wantReveal])
  const offerTaken = offer !== null && within(roots, offer.path) ? offer.path : null
  useEffect(() => {
    if (offerTaken === null) return
    setOffer(null)
    revealTakingFocus(offerTaken)
  }, [offerTaken])
  const addOffered = () => {
    if (offer === null || workspace === null) return
    setProblem(undefined)
    addFolder(connection, workspace, offer.folder).catch(fail)
  }

  const onGone = (paths: readonly string[]) => {
    setFolding((now) => closedGone(now, paths))
    setSelected((now) => selectionKept(now, paths))
  }

  const rows: Rows = {
    connection,
    stream,
    folding,
    hidden,
    empty: tree.empty,
    selected,
    relisting,
    revealed,
    focusing,
    onFocused: () => setFocusing(null),
    onClick,
    onOpen,
    onMenu,
    onGone,
  }
  return (
    <div className="explorer">
      <div className="find-bar explorer-bar">
        <span className="grow" />
        <button
          type="button"
          className="zoom-button"
          aria-label="Collapse folders"
          title="Collapse folders"
          onClick={() => setFolding(collapsed(roots))}
        >
          <Glyph d={COLLAPSE} />
        </button>
        {tree.hidden !== null && (
          <button
            type="button"
            className="zoom-button"
            aria-label="Show hidden files"
            title={hidden ? "Hide hidden files" : "Show hidden files"}
            aria-pressed={hidden}
            onClick={hide}
          >
            <Glyph d={EYE} />
          </button>
        )}
      </div>
      <div ref={keepScroll} className="explorer-scroll" style={scaledStyle(scale)}>
        <div ref={holder} className="tree" role="tree" aria-label={tree.label}>
          {tree.roots.map((root) => (
            <RootView
              key={root.path}
              connection={connection}
              root={root}
              rows={rows}
              onToggle={() => fold(root.path, true)}
              onMenu={(at) => onRootMenu(root, at)}
              onProblem={setProblem}
            />
          ))}
        </div>
        {tree.roots.length === 0 && tree.noRoots !== null && (
          <NoRoots title={tree.noRootsTitle} icon={tree.noRootsIcon} detail={tree.noRoots} />
        )}
        {offer !== null && (
          <RevealOffer path={offer.path} folder={offer.folder} onAdd={addOffered} onDismiss={() => setOffer(null)} />
        )}
        {workspace !== null && (
          <button type="button" className="explorer-add" onClick={() => void add()}>
            <Glyph d={ADD} />
            <span>Add a folder…</span>
          </button>
        )}
      </div>
      {problem && <Problem text={problem} />}
      {changed !== null && (
        <div className="explorer-foot">
          <span className="dot ok" aria-hidden="true" />
          <span>Watching for changes</span>
        </div>
      )}
      {menu && <ChoiceMenu {...menu} onClose={() => setMenu(undefined)} />}
    </div>
  )
}
