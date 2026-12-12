import type { Checklist } from "../generated/mozaic_ui.ts"
import { RunMark } from "./RunMark.tsx"
import { CHECK_STATES } from "./section.ts"

export function ChecklistView({ checklist }: { checklist: Checklist }) {
  return (
    <ul className="kit-checklist">
      {checklist.checks.map(({ tone, label, detail, chips }) => (
        <li key={label} className={`kit-check ${tone}`}>
          <RunMark state={CHECK_STATES[tone]} said />
          <span className="kit-check-text">
            <span>{label}</span>
            {detail !== null && <span className="kit-check-detail">{detail}</span>}
          </span>
          {chips.length > 0 && (
            <span className="kit-check-chips">
              {chips.map((chip) => (
                <span key={chip} className="kit-badge" title={chip}>
                  {chip}
                </span>
              ))}
            </span>
          )}
        </li>
      ))}
    </ul>
  )
}
