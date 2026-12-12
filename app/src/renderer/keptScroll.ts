import { useCallback } from "react"
import type { Scroll } from "./panelMemory.ts"
import { kept } from "./panelsKept.ts"

const SAVE_AFTER_MS = 120
const RESTORE_FOR_MS = 10_000
const SETTLE_AFTER_MS = 600
const ECHO_MS = 100
const USER_INPUT = ["wheel", "pointerdown", "keydown", "touchstart"] as const

const restoringNow = new WeakSet<HTMLElement>()

export const isRestoring = (el: HTMLElement) => restoringNow.has(el)

export const scrollOf = (panel: string, name: string): Scroll | undefined => kept.recall(panel).scrolls?.[name]

export const keepScroll = (panel: string, name: string, el: HTMLElement): (() => void) => {
  const target = scrollOf(panel, name)
  let restoring = target !== undefined
  let quietUntil = 0
  let last: Scroll | undefined
  let saving: ReturnType<typeof setTimeout> | undefined
  let settling: ReturnType<typeof setTimeout> | undefined
  let giveUp: ReturnType<typeof setTimeout> | undefined
  let queued = false

  const save = () => {
    saving = undefined
    if (last) kept.remember(panel, { scrolls: { [name]: last } })
    last = undefined
  }

  const onScroll = () => {
    if (restoring || el.clientHeight === 0 || performance.now() < quietUntil) return
    last = { top: el.scrollTop, left: el.scrollLeft }
    clearTimeout(saving)
    saving = setTimeout(save, SAVE_AFTER_MS)
  }

  const watched = new Set<Element>()
  const resizes = new ResizeObserver(() => attemptSoon())
  const watch = () => {
    for (const each of [el, ...el.children]) {
      if (watched.has(each)) continue
      watched.add(each)
      resizes.observe(each)
    }
  }
  const changes = new MutationObserver(() => {
    watch()
    attemptSoon()
  })

  const stopRestoring = (byUser: boolean) => {
    if (restoring && !byUser) quietUntil = performance.now() + ECHO_MS
    restoring = false
    restoringNow.delete(el)
    resizes.disconnect()
    changes.disconnect()
    clearTimeout(settling)
    clearTimeout(giveUp)
    for (const input of USER_INPUT) el.removeEventListener(input, stoppedByUser)
  }

  const stoppedByUser = () => stopRestoring(true)

  const attempt = () => {
    queued = false
    if (!restoring || !target || el.clientHeight === 0) return
    el.scrollTop = target.top
    el.scrollLeft = target.left
    clearTimeout(settling)
    settling = setTimeout(() => stopRestoring(false), SETTLE_AFTER_MS)
  }

  const attemptSoon = () => {
    if (queued) return
    queued = true
    requestAnimationFrame(attempt)
  }

  el.addEventListener("scroll", onScroll, { passive: true })
  if (restoring) {
    restoringNow.add(el)
    giveUp = setTimeout(() => stopRestoring(false), RESTORE_FOR_MS)
    for (const input of USER_INPUT) el.addEventListener(input, stoppedByUser, { passive: true })
    watch()
    changes.observe(el, { childList: true, subtree: true })
    attemptSoon()
  }

  return () => {
    el.removeEventListener("scroll", onScroll)
    stopRestoring(true)
    clearTimeout(saving)
    save()
  }
}

export const useKeptScroll = (panel: string, name: string) =>
  useCallback((el: HTMLElement | null) => (el ? keepScroll(panel, name, el) : undefined), [panel, name])
