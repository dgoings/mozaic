import { kept, useTextScale } from "./panelsKept.ts"
import { percentOf } from "./textSize.ts"

export function TextSizeChip({ panel }: { panel: string }) {
  const scale = useTextScale(panel)
  if (scale === 1) return null
  const size = percentOf(scale)
  return (
    <button
      type="button"
      className="text-size-chip hover-only"
      aria-label={`Text size ${size}, reset to 100%`}
      title={`Text size ${size}. Click to reset (⌘0)`}
      onClick={() => kept.remember(panel, { scale: 1 })}
    >
      {size}
    </button>
  )
}
