import { type MouseEvent, useEffect, useRef } from "react"
import { type MenuRow, type MenuSection, shownName } from "./skillMenu.ts"

type Props = {
  sections: readonly MenuSection[]
  active: number
  label: string
  onPick: (row: MenuRow) => void
  onToggle: (section: MenuSection, all: boolean) => void
}

export const optionId = (at: number) => `skill-menu-${at}`

export const MENU_ID = "skill-menu"

export function SkillMenu({ sections, active, label, onPick, onToggle }: Props) {
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => {
    box.current?.querySelector(`#${optionId(active)}`)?.scrollIntoView({ block: "nearest" })
  }, [active])
  return (
    <div className="skill-menu" id={MENU_ID} role="listbox" aria-label={label} ref={box}>
      <div className="skill-menu-list">
        {sections.map((section) => {
          const { group, rows, folded, collapsible, count, headAt } = section
          const toggling = {
            "data-collapsible": collapsible || undefined,
            onMouseDown: (event: MouseEvent) => {
              event.preventDefault()
              onToggle(section, event.altKey)
            },
          }
          const head = (
            <>
              {collapsible && (
                <svg className="skill-chevron" viewBox="0 0 16 16" aria-hidden="true">
                  <path d="M6 4l4 4-4 4" />
                </svg>
              )}
              <b>{group.title}</b>
              {group.detail !== null && <span> · {group.detail}</span>}
              <span className="skill-count">{count}</span>
            </>
          )
          return (
            <div key={group.title} className="skill-group">
              {headAt === undefined ? (
                <div className="skill-group-head" data-open={collapsible || undefined} aria-hidden="true" {...toggling}>
                  {head}
                </div>
              ) : (
                <div
                  id={optionId(headAt)}
                  role="option"
                  aria-label={`${group.title}, ${count} skills, folded`}
                  aria-selected={headAt === active}
                  tabIndex={-1}
                  className="skill-group-head"
                  {...toggling}
                >
                  {head}
                </div>
              )}
              {rows.map((row) => (
                <div
                  key={row.entry.name}
                  id={optionId(row.at)}
                  role="option"
                  aria-label={`${row.entry.name} ${row.entry.hint ?? ""}, ${row.entry.description}, ${group.title}`}
                  aria-selected={row.at === active}
                  tabIndex={-1}
                  className="skill-row"
                  onMouseDown={(event) => {
                    event.preventDefault()
                    onPick(row)
                  }}
                >
                  <code className="skill-name">{shownName(group, row.entry)}</code>
                  {row.entry.hint !== null && <span className="skill-hint">{row.entry.hint}</span>}
                  <span className="skill-about">{row.entry.description}</span>
                </div>
              ))}
            </div>
          )
        })}
      </div>
      <div className="skill-keys" aria-hidden="true">
        <kbd>↑↓</kbd> pick · <kbd>←→</kbd> fold · <kbd>⇥</kbd> or <kbd>↩</kbd> puts it in the field · <kbd>Esc</kbd>
      </div>
    </div>
  )
}
