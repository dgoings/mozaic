import { Schema } from "effect"
import { OpensOutside } from "../generated/mozaic_ui.ts"
import { opensOutside } from "./links.ts"

export const WEB_SESSION = "persist:web"

const RESTORING = "about:blank#"

export const restoringSrc = (key: string) => `${RESTORING}${key}`

export const restoringKey = (src: string) => (src.startsWith(RESTORING) ? src.slice(RESTORING.length) : undefined)

export const STEPPING_WORLD = 1000

export const STEPPING = `addEventListener("mouseup", (event) => {
  if (event.button === 3) history.back()
  if (event.button === 4) history.forward()
})`

export const PAGE_TEXT = `document.body?.innerText ?? ""`

export const isOutside = Schema.is(OpensOutside)

const siteOf = (url: string) => {
  try {
    return new URL(url).origin
  } catch {
    return null
  }
}

export const leaves = (outside: OpensOutside, from: string, to: string) => {
  if (!opensOutside(to)) return true
  if (outside === "newWindows") return false
  const site = siteOf(from)
  return site !== null && site !== "null" && site !== siteOf(to)
}
