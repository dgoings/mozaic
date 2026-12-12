import { type CSSProperties, useRef, useState } from "react"
import type { Action, Banner, BylinePart, Entry, Fact, Facts, Header, Headline } from "../generated/mozaic_ui.ts"
import { BUSY } from "./AskButton.tsx"
import { Avatar } from "./Avatar.tsx"
import { BadgeView, badgesOf } from "./Badges.tsx"
import { keyed } from "./byline.ts"
import type { Connection } from "./connection.ts"
import { FormView, PagedForm } from "./FormView.tsx"
import { valueClass } from "./facts.ts"
import { draftKey } from "./forms.ts"
import { ItemView } from "./ItemSegment.tsx"
import { NamedIcon } from "./icons.tsx"

export type Acting = { pending: string | undefined; onAct: (action: Action) => void }

function ActionButton({ action, primary = false, pending, onAct }: Acting & { action: Action; primary?: boolean }) {
  const busy = pending === action.label
  return (
    <button
      type="button"
      className={primary ? "btn sm primary" : "btn sm"}
      disabled={busy}
      aria-busy={busy}
      onClick={() => onAct(action)}
    >
      {busy ? BUSY : action.label}
    </button>
  )
}

export const buttons = (primary: Action | null, actions: readonly Action[], acting: Acting) => (
  <>
    {primary && <ActionButton action={primary} primary {...acting} />}
    {actions.map((action) => (
      <ActionButton key={action.label} action={action} {...acting} />
    ))}
  </>
)

type Placed = {
  connection: Connection
  stream: string
  pkg: string
  onProblem: (problem: string) => void
}

function More({ menu, ...placed }: Placed & { menu: readonly Entry[] }) {
  if (menu.length === 0) return null
  return (
    <ItemView
      {...placed}
      item={{ text: "⋯", detail: "More actions", tone: null, menu: [...menu], more: null, placing: null }}
      compact
    />
  )
}

type HeaderProps = Acting & Placed & { header: Header }

export function HeaderView({ connection, stream, pkg, header, onProblem, ...acting }: HeaderProps) {
  const { title, subtitle, description, glyph, color, icon, badges, primary, actions, menu } = header
  return (
    <header className="kit-header">
      {icon !== null ? (
        <span
          className="kit-header-icon"
          aria-hidden="true"
          style={color === null ? undefined : ({ "--c": `var(--${color})` } as CSSProperties)}
        >
          <NamedIcon name={icon} title={title} />
        </span>
      ) : (
        glyph !== null && (
          <span
            className="glyph kit-header-glyph"
            aria-hidden="true"
            style={color === null ? undefined : ({ "--c": `var(--${color})` } as CSSProperties)}
          >
            {glyph}
          </span>
        )
      )}
      <div className="kit-header-text">
        <h2>{title}</h2>
        {subtitle && <p className="meta">{subtitle}</p>}
        {badges.length > 0 && <p className="kit-header-badges">{badgesOf(badges)}</p>}
        {description && <p className="kit-header-description">{description}</p>}
      </div>
      <div className="kit-header-actions">
        {buttons(primary, actions, acting)}
        <More connection={connection} stream={stream} pkg={pkg} menu={menu} onProblem={onProblem} />
      </div>
    </header>
  )
}

function BylinePartView({ part }: { part: BylinePart }) {
  if (part._tag === "text") return <span>{part.value}</span>
  if (part._tag === "code") return <code className="kit-code-name">{part.value}</code>
  if (part._tag === "badge") return <BadgeView badge={part} />
  return (
    <span className="kit-byline-person">
      <Avatar name={part.value} size={20} />
      <b>{part.value}</b>
    </span>
  )
}

type HeadlineProps = Acting & Placed & { headline: Headline }

export function HeadlineView({ connection, stream, pkg, headline, onProblem, ...acting }: HeadlineProps) {
  const { title, number, crumb, icon, state, byline, primary, actions, menu, band } = headline
  return (
    <header className={band ? "kit-headline band" : "kit-headline"}>
      {crumb && <p className="kit-headline-crumb">{crumb}</p>}
      <div className="kit-headline-top">
        {icon !== null && (
          <span className="kit-headline-icon" aria-hidden="true">
            <NamedIcon name={icon} title={title} />
          </span>
        )}
        <h1>
          {title}
          {number && <span className="kit-headline-number"> {number}</span>}
        </h1>
        <div className="kit-header-actions">
          {buttons(primary, actions, acting)}
          <More connection={connection} stream={stream} pkg={pkg} menu={menu} onProblem={onProblem} />
        </div>
      </div>
      {(state !== null || byline.length > 0) && (
        <p className="kit-headline-byline">
          {state !== null && <BadgeView badge={state} className="kit-state" />}
          {keyed(byline).map(({ key, part }) => (
            <BylinePartView key={key} part={part} />
          ))}
        </p>
      )}
    </header>
  )
}

const MARKS = { ok: "✓", warn: "!", bad: "✕", info: "i", idle: "·" } as const

export function BannerView({ banner, ...acting }: Acting & { banner: Banner }) {
  return (
    <div className={`kit-banner ${banner.tone}`} role="status">
      <span className="kit-banner-mark" aria-hidden="true">
        {MARKS[banner.tone]}
      </span>
      <div className="kit-banner-text">
        <b>{banner.title}</b>
        {banner.detail && <span>{banner.detail}</span>}
        {banner.output && <pre className="kit-banner-output">{banner.output}</pre>}
      </div>
      <div className="kit-banner-actions">{buttons(banner.primary, banner.actions, acting)}</div>
    </div>
  )
}

type Changing = {
  stream: string
  block: string
  pending: string | undefined
  onAct: (action: Action) => Promise<boolean>
}

const openedAt = (value: HTMLElement | null) =>
  value?.querySelector<HTMLInputElement>("input:checked, input")?.focus({ preventScroll: true })

function FactRow({ fact, at, stream, block, pending, onAct }: Changing & { fact: Fact; at: number }) {
  const [changing, setChanging] = useState(false)
  const closed = useRef(false)
  const close = () => {
    closed.current = true
    setChanging(false)
  }
  const backAt = (button: HTMLButtonElement | null) => {
    if (button === null || !closed.current) return
    closed.current = false
    button.focus({ preventScroll: true })
  }
  const { change } = fact
  return (
    <div>
      <dt>{fact.label}</dt>
      {changing && change !== null ? (
        <dd className="kit-fact-changing" ref={openedAt}>
          <PagedForm.Provider value={{ onSent: close, onCancel: close }}>
            <FormView
              draft={draftKey(stream, `${block}:${at}`, change)}
              form={change}
              pending={pending}
              onAct={onAct}
            />
          </PagedForm.Provider>
        </dd>
      ) : (
        <dd className={valueClass(fact)}>
          {change !== null && (
            <button
              ref={backAt}
              type="button"
              className="kit-fact-change"
              aria-label={`Change ${fact.label}…`}
              onClick={() => setChanging(true)}
            >
              Change…
            </button>
          )}
          {fact.value}
          {fact.was !== null && (
            <span className="kit-fact-was">
              <span className="sr-only">, was </span>
              <s>{fact.was}</s>
            </span>
          )}
          {fact.detail && (
            <details>
              <summary>{fact.detail.label}</summary>
              {fact.detail.text}
            </details>
          )}
        </dd>
      )}
    </div>
  )
}

export function FactsView({ facts, ...changing }: Changing & { facts: Facts }) {
  return (
    <section className={facts.rows === true ? "kit-facts rows" : "kit-facts"} aria-label={facts.title}>
      <h4>{facts.title}</h4>
      <dl>
        {facts.facts.map((fact, at) => (
          <FactRow key={`${fact.label}:${fact.value}`} fact={fact} at={at} {...changing} />
        ))}
      </dl>
    </section>
  )
}
