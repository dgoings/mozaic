import type { WebviewTag } from "electron"
import { restoringSrc, WEB_SESSION } from "../main/web.ts"
import { webHasHistory, webKeep, webLive, webSave } from "./bridge.ts"
import { type Box, clipOf, coverageOf, keepsDrawing, stale, stylesOf } from "./webPlace.ts"

export type Kept = {
  readonly key: string
  readonly shown: WebviewTag
  readonly restoring: boolean
  slot: HTMLElement | null
  attached: boolean
  applied: string
  styled: string
  covered: boolean
  clippers: readonly Element[] | null
  at: string
}

const OCCLUSION_EVERY = 4

const kept = new Map<string, Kept>()
let layer: HTMLElement | null = null
let frame = 0
let frames = 0

const layerOf = () => {
  if (layer) return layer
  layer = document.createElement("div")
  layer.className = "web-layer"
  document.body.append(layer)
  return layer
}

const webview = (url: string) => {
  const shown = document.createElement("webview")
  shown.setAttribute("allowpopups", "")
  shown.setAttribute("partition", WEB_SESSION)
  shown.className = "web-view"
  shown.src = url
  return shown
}

const boxOf = ({ left, top, right, bottom }: DOMRect): Box => ({ left, top, right, bottom })

const clippersOf = (slot: HTMLElement) => {
  const around: Element[] = []
  for (let up = slot.parentElement; up; up = up.parentElement) {
    const { overflowX, overflowY } = getComputedStyle(up)
    if (overflowX !== "visible" || overflowY !== "visible") around.push(up)
  }
  return around
}

const clipsOf = (entry: Kept, slot: HTMLElement, refresh: boolean) => {
  if (refresh || entry.clippers === null) entry.clippers = clippersOf(slot)
  return entry.clippers.map((up) => boxOf(up.getBoundingClientRect()))
}

const topAt = (x: number, y: number) =>
  document.elementsFromPoint(x, y).find((element) => !element.closest(".web-layer"))

const coveredAt = (entry: Kept, box: Box) => {
  const panel = entry.slot?.closest(".tp")
  if (!panel) return false
  const points = [
    [(box.left + box.right) / 2, (box.top + box.bottom) / 2],
    [box.left + 8, box.top + 8],
    [box.right - 8, box.top + 8],
    [box.left + 8, box.bottom - 8],
    [box.right - 8, box.bottom - 8],
  ] as const
  return points.some(([x, y]) => {
    const over = topAt(x, y)?.closest(".tp")
    return over !== null && over !== undefined && over !== panel
  })
}

const hide = (entry: Kept) => {
  if (entry.styled === "hidden") return
  entry.styled = "hidden"
  entry.shown.style.visibility = "hidden"
  entry.shown.style.pointerEvents = "none"
}

const draw = (entry: Kept) => {
  const { slot, shown } = entry
  if (!slot?.isConnected) return hide(entry)
  const rect = slot.getBoundingClientRect()
  const layout = { w: slot.offsetWidth, h: slot.offsetHeight }
  if (layout.w === 0 || layout.h === 0 || rect.width === 0) return hide(entry)
  const box = boxOf(rect)
  const checking = frames % OCCLUSION_EVERY === 0
  const clip = clipOf(box, clipsOf(entry, slot, checking))
  if (!clip) return hide(entry)
  const at = JSON.stringify(box)
  const moving = at !== entry.at
  entry.at = at
  entry.covered = coverageOf(entry.covered, checking || moving, () => coveredAt(entry, box))
  if (entry.covered) return hide(entry)
  const styles = stylesOf(box, layout, clip)
  const next = JSON.stringify(styles)
  if (entry.styled === next) return
  entry.styled = next
  Object.assign(shown.style, styles, { visibility: "visible", pointerEvents: "" })
}

const run = () => {
  if (!keepsDrawing([...kept.values()].map(({ slot }) => slot))) {
    frame = 0
    return
  }
  frames += 1
  for (const entry of kept.values()) draw(entry)
  frame = requestAnimationFrame(run)
}

const saveAll = () => {
  for (const entry of kept.values()) {
    if (entry.attached) webSave(entry.shown.getWebContentsId(), entry.key)
  }
}

addEventListener("pagehide", saveAll)

export const keptPage = (key: string, url: string): Kept => {
  const have = kept.get(key)
  if (have) return have
  const restoring = webHasHistory(key)
  const shown = webview(restoring ? restoringSrc(key) : url)
  const entry: Kept = {
    key,
    shown,
    restoring,
    slot: null,
    attached: false,
    applied: url,
    styled: "",
    covered: false,
    clippers: null,
    at: "",
  }
  const keep = () => webKeep(shown.getWebContentsId(), key)
  shown.addEventListener("did-attach", () => {
    entry.attached = true
  })
  const ready = () => {
    shown.removeEventListener("dom-ready", ready)
    keep()
  }
  shown.addEventListener("dom-ready", ready)
  hide(entry)
  layerOf().append(shown)
  kept.set(key, entry)
  return entry
}

export const placeKept = (entry: Kept, slot: HTMLElement) => {
  entry.slot = slot
  entry.clippers = null
  entry.covered = false
  if (frame === 0) frame = requestAnimationFrame(run)
}

export const unplaceKept = (entry: Kept, slot: HTMLElement) => {
  if (entry.slot !== slot) return
  entry.slot = null
  if (entry.attached) webSave(entry.shown.getWebContentsId(), entry.key)
  hide(entry)
}

export const letGoOfPagesOutside = (live: ReadonlySet<string>) => {
  const gone = stale(kept.keys(), live)
  for (const key of gone) {
    kept.get(key)?.shown.remove()
    kept.delete(key)
  }
  webLive([...live])
}

export const viewInside = (frame: Element): WebviewTag | undefined =>
  [...kept.values()].find((entry) => entry.slot !== null && frame.contains(entry.slot))?.shown
