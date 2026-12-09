import { RegistryContext, useAtomValue } from "@effect/atom-react"
import { type KeyboardEvent, useContext, useEffect, useRef, useState } from "react"
import { createPortal } from "react-dom"
import { ranAtom } from "./atoms.ts"
import type { Connection } from "./connection.ts"
import { CardForm } from "./FormView.tsx"
import { useAnchored } from "./fitted.ts"
import { useReturnsFocus } from "./focus.ts"
import { useClosesFirst } from "./menu.ts"
import { Problem } from "./Problem.tsx"
import { panelType } from "./panelTypes.tsx"
import { headingOf, headingText } from "./selections.ts"
import { endPanelSheet, type PanelSheet, panelSheetAtom } from "./sheets.ts"

type CardProps = { connection: Connection; shown: PanelSheet; onDismiss: () => void }

const FIELDS = "input, textarea, select"

const focusIn = (card: HTMLElement) => {
  const active = document.activeElement
  if (active === null || active === document.body || active === card)
    (card.querySelector<HTMLElement>(FIELDS) ?? card).focus()
}

const useFocusedCard = (held: { readonly current: HTMLElement | null }) =>
  useEffect(() => {
    const card = held.current
    if (card === null) return
    if (!card.contains(document.activeElement)) card.focus()
    focusIn(card)
    const watch = new MutationObserver(() => focusIn(card))
    watch.observe(card, { childList: true, subtree: true })
    return () => watch.disconnect()
  }, [held])

function PanelCard({ connection, shown, onDismiss }: CardProps) {
  const held = useRef<HTMLElement>(null)
  const [slot, setSlot] = useState<HTMLElement | null>(null)
  const ran = useAtomValue(ranAtom)
  const anchored = shown.beside !== null && ran?.selection.panel === shown.beside ? ran : null
  const style = useAnchored(held, anchored?.anchor ?? null)
  const heading = anchored === null ? null : headingOf(anchored.selection)
  const { title } = shown.offered.panel
  const type = panelType(shown.offered.kind)
  useClosesFirst(onDismiss)
  useReturnsFocus()
  useFocusedCard(held)

  const escaped = (event: KeyboardEvent) => {
    if (event.key !== "Escape" || event.defaultPrevented) return
    event.preventDefault()
    event.stopPropagation()
    onDismiss()
  }

  return createPortal(
    <section
      ref={held}
      className={anchored === null ? "panel-card docked" : "panel-card"}
      role="dialog"
      tabIndex={-1}
      aria-label={title}
      data-panel={shown.panel ?? undefined}
      style={style}
      onKeyDown={escaped}
    >
      <header className="panel-card-head">
        <b>{title}</b>
        <span className="grow" />
        <span ref={setSlot} className="panel-card-slot" />
        <button type="button" className="tp-close" aria-label="Dismiss" title="Dismiss (Esc)" onClick={onDismiss}>
          ×
        </button>
      </header>
      {shown.panel ? (
        <CardForm.Provider value={{ slot, named: heading === null ? null : headingText(heading) }}>
          <div className="panel-card-body">
            <type.Body connection={connection} panel={shown.panel} kind={shown.offered.kind} focused={true} />
          </div>
        </CardForm.Provider>
      ) : (
        !shown.problem && <p className="hint panel-card-note">Starting…</p>
      )}
      {shown.problem && <Problem text={shown.problem} className="panel-card-note" />}
    </section>,
    document.body,
  )
}

export function PanelSheetHost({ connection }: { connection: Connection }) {
  const shown = useAtomValue(panelSheetAtom)
  const registry = useContext(RegistryContext)
  if (shown === null) return null
  return (
    <PanelCard
      key={shown.panel ?? "starting"}
      connection={connection}
      shown={shown}
      onDismiss={() => endPanelSheet(connection, registry)}
    />
  )
}
