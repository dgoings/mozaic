import type { ZoomWay } from "../main/zooming.ts"
import { zoomWindow } from "./bridge.ts"
import { useMenuCommands } from "./menu.ts"
import { kept } from "./panelsKept.ts"
import { isTextSizeCommand, panelOf, resized, type TextSizeCommand } from "./textSize.ts"

let held: string | null = null

const hold = (event: Event) => {
  held = panelOf(event.target)
}

addEventListener("pointerdown", hold, true)

addEventListener("focusin", hold, true)

const stillShown = (panel: string) => document.querySelector(`[data-panel="${CSS.escape(panel)}"]`) !== null

const focusedPanel = () => (held !== null && stillShown(held) ? held : null)

const WINDOW_WAYS: Readonly<Record<TextSizeCommand, ZoomWay>> = {
  "zoom-in": "in",
  "zoom-out": "out",
  "zoom-reset": "reset",
}

export const useTextSizeCommands = () =>
  useMenuCommands((command) => {
    if (!isTextSizeCommand(command)) return
    const panel = focusedPanel()
    if (panel === null) return zoomWindow(WINDOW_WAYS[command])
    kept.remember(panel, { scale: resized(kept.recall(panel).scale ?? 1, command) })
  })
