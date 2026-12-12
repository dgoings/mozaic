import { useAtomValue } from "@effect/atom-react"
import { Schema } from "effect"
import { useRef, useState } from "react"
import type { OpenedPanels } from "../generated/mozaic_ui.ts"
import { agentNamed } from "./agentName.ts"
import { aboutAtom, excerptedAtom, listed, offeredPanelsAtom, settingValuesAtom, workspacesAtom } from "./atoms.ts"
import type { Connection } from "./connection.ts"
import { useHeld } from "./held.ts"
import { MenuBox } from "./MenuBox.tsx"
import { type OpenedPanel, openedWords } from "./opened.ts"
import { useShowPanel, useShowPanels } from "./PanelChip.tsx"
import { kindName, panelTitle, TypeTag } from "./panelTypes.tsx"
import { requested } from "./requests.ts"
import { named } from "./settingRows.ts"

type Props = { connection: Connection; stream: string; pkg: string; opened: OpenedPanels }

const STYLE = Schema.Literals(["line", "chip"])

export const useStillOpen = (panels: readonly string[]): readonly OpenedPanel[] => {
  const abouts = useAtomValue(aboutAtom)
  const offered = useAtomValue(offeredPanelsAtom)
  const excerpted = useAtomValue(excerptedAtom(panels.join("\n")))
  const held = listed(useHeld(useAtomValue(workspacesAtom))).flatMap(({ panels: each }) => each)
  return panels.flatMap((panel) => {
    const found = held.find((each) => each.panel === panel)
    if (found === undefined) return []
    return [
      {
        panel,
        kind: found.kind,
        title: panelTitle(found.kind, abouts.get(panel)),
        noun: kindName(offered, found.kind),
        excerpt: excerpted.has(panel),
        line: excerpted.get(panel),
      },
    ]
  })
}

const useStyle = (pkg: string, opened: OpenedPanels) =>
  named(STYLE, useAtomValue(settingValuesAtom(pkg)), opened.style, "line")

export function OpenedView({ connection, stream, pkg, opened }: Props) {
  const style = useStyle(pkg, opened)
  const shown = useStillOpen(opened.panels)
  const [problem, setProblem] = useState<string>()
  const [anchor, setAnchor] = useState<DOMRect | null>(null)
  const trigger = useRef<HTMLButtonElement>(null)
  const showPanel = useShowPanel(connection, setProblem)
  const showPanels = useShowPanels(connection, setProblem)
  const drawn = style === (opened.floating ? "chip" : "line")
  if (!drawn || shown.length === 0) return null

  const ids = shown.map(({ panel }) => panel)
  const clear = () => {
    setAnchor(null)
    requested({ connection, stream }, `${pkg}/${opened.seen.request}`, opened.seen.payload).then(setProblem)
  }
  const goTo = (panel: string) => {
    clear()
    showPanel(panel)
  }
  const goToAll = (canvas: boolean) => {
    clear()
    showPanels(ids, canvas)
  }
  const several = shown.length > 1
  const first = shown[0]
  const agent = agentNamed(opened.agentName)
  const title = several
    ? `Show the ${shown.length} panels ${agent} opened`
    : `Show ${first?.title}, which ${agent} opened`
  const words = openedWords(shown)

  const link = (
    <button
      ref={trigger}
      type="button"
      className={opened.floating ? "segment run-chip opened-chip" : "opened-link"}
      title={title}
      aria-haspopup={several ? "menu" : undefined}
      aria-expanded={several ? anchor !== null : undefined}
      data-menu-trigger="opened"
      onMouseDown={(event) => event.preventDefault()}
      onClick={() =>
        several
          ? setAnchor(anchor ? null : (trigger.current?.getBoundingClientRect() ?? null))
          : first && goTo(first.panel)
      }
    >
      {opened.floating ? (
        <span className="opened-mark" aria-hidden="true" />
      ) : (
        !several && first && <TypeTag kind={first.kind} />
      )}
      <span className="opened-words">
        <b className="opened-what">{words.what}</b> {words.said}
      </span>
      <span aria-hidden="true">{several ? "▾" : "›"}</span>
    </button>
  )

  const menu = anchor && (
    <MenuBox
      label={`Panels ${agent} opened`}
      className="option-menu floating-menu"
      placed={{ below: anchor }}
      keeps='[data-menu-trigger="opened"]'
      onClose={() => setAnchor(null)}
    >
      {shown.map(({ panel, kind, title: name }) => (
        <button key={panel} type="button" role="menuitem" className="option-choice" onClick={() => goTo(panel)}>
          <span className="option-name">
            <TypeTag kind={kind} /> {name}
          </span>
        </button>
      ))}
      <hr className="text-menu-line" />
      <button type="button" role="menuitem" className="option-choice" onClick={() => goToAll(false)}>
        <span className="option-name">Show all {shown.length}</span>
      </button>
      <button type="button" role="menuitem" className="option-choice" onClick={() => goToAll(true)}>
        <span className="option-name">Show in canvas</span>
      </button>
    </MenuBox>
  )

  if (opened.floating) {
    return (
      <div className="opened-float" role="status">
        {link}
        <button type="button" className="tp-close" aria-label="Dismiss" title="Dismiss" onClick={clear}>
          ×
        </button>
        {menu}
        {problem && <span className="hint">{problem}</span>}
      </div>
    )
  }
  return (
    <div className="opened-line" role="status">
      {link}
      {menu}
      {problem && <span className="hint">{problem}</span>}
    </div>
  )
}
