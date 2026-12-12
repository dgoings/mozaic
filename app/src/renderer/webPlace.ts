export type Box = { readonly left: number; readonly top: number; readonly right: number; readonly bottom: number }

import { streamOf } from "../main/webHistory.ts"

export { streamOf }

export const keyOf = (stream: string, block?: string) => (block === undefined ? stream : `${stream}#${block}`)

export const stale = (keys: Iterable<string>, live: ReadonlySet<string>) =>
  [...keys].filter((key) => !live.has(streamOf(key)))

const intersect = (a: Box, b: Box): Box | null => {
  const left = Math.max(a.left, b.left)
  const top = Math.max(a.top, b.top)
  const right = Math.min(a.right, b.right)
  const bottom = Math.min(a.bottom, b.bottom)
  return right > left && bottom > top ? { left, top, right, bottom } : null
}

export const keepsDrawing = (slots: Iterable<unknown>) => [...slots].some((slot) => slot !== null)

export const coverageOf = (was: boolean, checking: boolean, covered: () => boolean) => (checking ? covered() : was)

export const clipOf = (box: Box, around: readonly Box[]): Box | null =>
  around.reduce<Box | null>((shown, each) => (shown ? intersect(shown, each) : null), box)

export const insetOf = (box: Box, clip: Box, scale: number) => {
  const side = (gap: number) => `${Math.max(gap / scale, 0)}px`
  return `inset(${side(clip.top - box.top)} ${side(box.right - clip.right)} ${side(box.bottom - clip.bottom)} ${side(clip.left - box.left)})`
}

export const scaleOf = (shownWidth: number, layoutWidth: number) => (layoutWidth === 0 ? 1 : shownWidth / layoutWidth)

export const stylesOf = (box: Box, layout: { readonly w: number; readonly h: number }, clip: Box) => {
  const scale = scaleOf(box.right - box.left, layout.w)
  return {
    left: `${box.left}px`,
    top: `${box.top}px`,
    width: `${layout.w}px`,
    height: `${layout.h}px`,
    transform: scale === 1 ? "" : `scale(${scale})`,
    clipPath: insetOf(box, clip, scale),
  }
}
