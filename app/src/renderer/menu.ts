import { useEffect, useEffectEvent } from "react"
import { type Direction, isDirection } from "./canvas.ts"
import type { Axis } from "./split.ts"

export const CLOSE = "close"

type Closer = () => void

type MaybeCloser = () => boolean

const layers: Closer[] = []
const beneath = new Set<MaybeCloser>()

export const menuOf = (data: unknown) =>
  typeof data === "object" && data !== null && "menu" in data && typeof data.menu === "string" ? data.menu : null

export const isMenu = (data: unknown, command: string) => menuOf(data) === command

export const panelArranged = (command: string) => {
  const [, how, direction] = /^(move|resize)-(left|right|up|down)$/.exec(command) ?? []
  return how === undefined || !isDirection(direction) ? null : { resize: how === "resize", direction }
}

export type SplitCommand =
  | { readonly kind: "split"; readonly axis: Axis }
  | { readonly kind: "focus"; readonly direction: Direction }
  | { readonly kind: "step"; readonly direction: Direction }
  | { readonly kind: "cycle"; readonly by: 1 | -1 }
  | { readonly kind: "alone" }

export const splitCommand = (command: string, shown: boolean): SplitCommand | null => {
  if (command === "split-right") return { kind: "split", axis: "right" }
  if (command === "split-down") return { kind: "split", axis: "down" }
  if (command === "split-alone") return { kind: "alone" }
  if (!shown) return null
  if (command === "next-panel") return { kind: "cycle", by: 1 }
  if (command === "previous-panel") return { kind: "cycle", by: -1 }
  const arranging = panelArranged(command)
  if (!arranging) return null
  return { kind: arranging.resize ? "step" : "focus", direction: arranging.direction }
}

export const panelSnapped = (command: string) => {
  const direction = /^snap-(left|right|up|down)$/.exec(command)?.[1]
  return isDirection(direction) ? direction : null
}

export const workspaceNumbered = (command: string) => {
  const number = /^workspace-([1-9])$/.exec(command)?.[1]
  return number === undefined ? null : Number(number) - 1
}

addEventListener("message", (event) => {
  if (event.source !== window || !isMenu(event.data, CLOSE)) return
  const top = layers.at(-1)
  if (top) top()
  else for (const close of beneath) if (close()) break
})

export const useMenuCommands = (run: (command: string) => void) => {
  const ran = useEffectEvent(run)
  useEffect(() => {
    const heard = (event: MessageEvent) => {
      const command = event.source === window ? menuOf(event.data) : null
      if (command !== null) ran(command)
    }
    addEventListener("message", heard)
    return () => removeEventListener("message", heard)
  }, [])
}

export const useClosesFirst = (close: Closer) => {
  const run = useEffectEvent(close)
  useEffect(() => {
    const entry = () => run()
    layers.push(entry)
    return () => {
      layers.splice(layers.indexOf(entry), 1)
    }
  }, [])
}

export const useCloses = (close: MaybeCloser) => {
  const run = useEffectEvent(close)
  useEffect(() => {
    const entry = () => run()
    beneath.add(entry)
    return () => {
      beneath.delete(entry)
    }
  }, [])
}
