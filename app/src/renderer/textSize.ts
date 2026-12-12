export const TEXT_SIZE_COMMANDS = ["zoom-in", "zoom-out", "zoom-reset"] as const

export type TextSizeCommand = (typeof TEXT_SIZE_COMMANDS)[number]

export const isTextSizeCommand = (command: string): command is TextSizeCommand =>
  TEXT_SIZE_COMMANDS.some((each) => each === command)

export const MIN_SCALE = 0.5

export const MAX_SCALE = 2

const STEP = 0.1

const hundredths = (value: number) => Math.round(value * 100) / 100

export const resized = (scale: number, command: TextSizeCommand) => {
  if (command === "zoom-reset") return 1
  const next = hundredths(scale + (command === "zoom-in" ? STEP : -STEP))
  return Math.min(MAX_SCALE, Math.max(MIN_SCALE, next))
}

export const scaledSize = (size: number, scale: number) => Math.round(size * scale)

export const percentOf = (scale: number) => `${Math.round(scale * 100)}%`

const PANEL = "[data-panel]:not(.list-row)"

export const panelOf = (target: EventTarget | null) =>
  target instanceof Element ? (target.closest(PANEL)?.getAttribute("data-panel") ?? null) : null

export const scaledStyle = (scale: number) => (scale === 1 ? undefined : { zoom: scale })
