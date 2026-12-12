import { useAtomValue } from "@effect/atom-react"
import { Option } from "effect"
import { type ComponentType, useContext, useEffect, useEffectEvent, useRef } from "react"
import { appOfPanel } from "./apps.ts"
import {
  aboutAtom,
  draftAtom,
  type OfferedPanel,
  offeredPanelsAtom,
  panelRunningAtom,
  previewingAtom,
  sectionContentAtom,
  sizeAtom,
} from "./atoms.ts"
import type { Connection } from "./connection.ts"
import { EditorBlock, EditorSwitch } from "./EditorBlock.tsx"
import { FileTreeView } from "./FileTree.tsx"
import { useHeld } from "./held.ts"
import { KitBlocks } from "./KitBlocks.tsx"
import { useKeptScroll } from "./keptScroll.ts"
import { APP } from "./kinds.ts"
import { Problem } from "./Problem.tsx"
import { Focused, Here, KeepPreview } from "./panel.ts"
import { useTextScale } from "./panelsKept.ts"
import type { About } from "./pool.ts"
import { requested } from "./requests.ts"
import { useCatalog } from "./Sidebar.tsx"
import { StreamView } from "./StreamView.tsx"
import { scaledStyle } from "./textSize.ts"
import { useHere } from "./useHere.ts"
import { WebView } from "./WebView.tsx"

export type Named = { panel: string; kind: string }

export type BodyProps = Named & { connection: Connection; focused: boolean }

export type ToolsProps = Named & { connection: Connection }

export type PanelType = {
  readonly name: string
  readonly title: (about: About, kind: string) => string
  readonly Name: ComponentType<Named>
  readonly Body: ComponentType<BodyProps>
  readonly Hint?: ComponentType<{ panel: string }>
  readonly Tools?: ComponentType<ToolsProps>
  readonly useClosing: (panel: string, kind: string) => Closing
  readonly end: (connection: Connection, panel: string, offered: OfferedPanel | undefined) => void
}

function GridSize({ panel }: { panel: string }) {
  const size = useAtomValue(sizeAtom(panel))
  return Option.isSome(size) ? (
    <span className="hint">
      {size.value.columns}×{size.value.rows}
    </span>
  ) : null
}

const useBlocks = (panel: string, query: string, args = "{}") =>
  useHeld(useAtomValue(sectionContentAtom(panel, query, args)))

export type Closing = "running" | "unsaved" | null

const useClosing = (panel: string, kind: string): Closing => {
  const running = useAtomValue(panelRunningAtom(kind, panel))
  const unsaved = useAtomValue(draftAtom(panel)) !== undefined
  if (running) return "running"
  return unsaved ? "unsaved" : null
}

export function Edited({ panel }: { panel: string }) {
  const edited = useAtomValue(draftAtom(panel)) !== undefined
  return edited ? (
    <span className="edited" title="Edited, not saved" role="img" aria-label="Edited, not saved">
      ●
    </span>
  ) : null
}

type Drawn = { connection: Connection; panel: string; pkg: string; query: string; args?: string }

function PanelBlocks({ connection, panel, pkg, query, args, focused }: Drawn & BodyProps) {
  const watched = useBlocks(panel, query, args)
  const keepScroll = useKeptScroll(panel, "page")
  const scale = useTextScale(panel)
  if (watched === undefined) return <p className="hint">Loading…</p>
  if ("unanswered" in watched) return <Problem text={watched.unanswered} />
  const [only] = watched.value
  if (watched.value.length === 1 && only?._tag === "terminal")
    return <StreamView connection={connection} stream={panel} pkg={pkg} view={only} focused={focused} />
  return (
    <Focused value={focused}>
      {watched.value.length === 1 && only?._tag === "editor" ? (
        <EditorBlock connection={connection} stream={panel} pkg={pkg} editor={only} />
      ) : watched.value.length === 1 && only?._tag === "web" ? (
        <WebView connection={connection} stream={panel} pkg={pkg} page={only} />
      ) : watched.value.length === 1 && only?._tag === "fileTree" ? (
        <FileTreeView connection={connection} stream={panel} pkg={pkg} tree={only} />
      ) : (
        <div ref={keepScroll} className="app-panel" style={scaledStyle(scale)}>
          <KitBlocks connection={connection} stream={panel} pkg={pkg} blocks={watched.value} />
        </div>
      )}
    </Focused>
  )
}

function PanelBlockTools({ connection, panel, pkg, query, args }: Drawn) {
  const watched = useBlocks(panel, query, args)
  const [only] = watched !== undefined && "value" in watched ? watched.value : []
  return only?._tag === "editor" ? (
    <EditorSwitch connection={connection} stream={panel} pkg={pkg} editor={only} />
  ) : null
}

const useApp = (panel: string) => useCatalog().get(appOfPanel(panel) ?? "")

function AppName({ panel }: Named) {
  return <>{useApp(panel)?.title ?? "App"}</>
}

function AppBody({ connection, panel }: BodyProps) {
  const item = useApp(panel)
  const keepScroll = useKeptScroll(panel, "page")
  const scale = useTextScale(panel)
  if (item?.kind !== "app") return <p className="status">No installed extension offers this app.</p>
  return (
    <div ref={keepScroll} className="app-panel" data-about={item.about} style={scaledStyle(scale)}>
      {item.draw(connection)}
    </div>
  )
}

const app: PanelType = {
  name: "App",
  title: ({ name }) => name ?? "App",
  Name: AppName,
  Body: AppBody,
  useClosing: () => null,
  end: () => {},
}

function PreviewName({ panel, name }: { panel: string; name: string }) {
  const held = useRef<HTMLElement>(null)
  const keep = useContext(KeepPreview)
  const kept = useEffectEvent(() => keep(panel))
  useEffect(() => {
    const italic = held.current
    italic?.addEventListener("dblclick", kept)
    return () => italic?.removeEventListener("dblclick", kept)
  }, [])
  return (
    <i ref={held} className="previewing" title="A preview: double-click to keep it">
      {name}
    </i>
  )
}

function OfferedName({ panel, kind }: Named) {
  const name = useAtomValue(aboutAtom).get(panel)?.name ?? kind
  const previewing = useAtomValue(previewingAtom).has(panel)
  return previewing ? <PreviewName panel={panel} name={name} /> : name
}

const queryOf = ({ pkg, panel }: OfferedPanel) => `${pkg}/${panel.query}`

const useHereArgs = () => useHere(useContext(Here) ?? undefined)

function HereBlocks(props: Drawn & BodyProps) {
  return <PanelBlocks {...props} args={useHereArgs()} />
}

function HereBlockTools(props: Drawn) {
  return <PanelBlockTools {...props} args={useHereArgs()} />
}

function OfferedBody(props: BodyProps) {
  const offered = useAtomValue(offeredPanelsAtom).get(props.kind)
  if (!offered) return <p className="status">No installed extension draws {props.kind} panels.</p>
  const Blocks = offered.panel.followsHere === true ? HereBlocks : PanelBlocks
  return <Blocks {...props} pkg={offered.pkg} query={queryOf(offered)} />
}

function OfferedTools({ connection, panel, kind }: ToolsProps) {
  const offered = useAtomValue(offeredPanelsAtom).get(kind)
  if (!offered) return null
  const Tools = offered.panel.followsHere === true ? HereBlockTools : PanelBlockTools
  return <Tools connection={connection} panel={panel} pkg={offered.pkg} query={queryOf(offered)} />
}

const offered: PanelType = {
  name: "Panel",
  title: ({ name }, kind) => name ?? kind,
  Name: OfferedName,
  Body: OfferedBody,
  Hint: GridSize,
  Tools: OfferedTools,
  useClosing,
  end: (connection, panel, offered) => {
    const close = offered?.panel.close
    if (offered && close) void requested({ connection, stream: panel }, `${offered.pkg}/${close}`, "{}")
  },
}

const known: Readonly<Record<string, PanelType>> = { [APP]: app }

export const panelType = (kind: string) => known[kind] ?? offered

export const kindName = (offered: ReadonlyMap<string, OfferedPanel>, kind: string) =>
  offered.get(kind)?.panel.title ?? panelType(kind).name

export function TypeTag({ kind }: { kind: string }) {
  return <span className="type-tag">{kindName(useAtomValue(offeredPanelsAtom), kind)}</span>
}

const NOWHERE: About = { cwd: null, key: null, name: null }

export const panelTitle = (kind: string, about: About | undefined) => panelType(kind).title(about ?? NOWHERE, kind)
