import type { OpensOutside } from "../generated/mozaic_ui.ts"
import type { Edit } from "../main/edits.ts"
import type { HelpItem } from "../main/help.ts"
import type { Box, Fits } from "../main/pictures.ts"
import type { Shortcuts } from "../main/shortcuts.ts"
import type { ZoomWay } from "../main/zooming.ts"

declare global {
  interface Window {
    readonly mozaic: {
      readonly reconnect: () => void
      readonly notify: (title: string, body: string, bounce: boolean) => void
      readonly chooseFile: (what: "file" | "folder") => Promise<string | null>
      readonly edit: (action: Edit) => void
      readonly webPage: (id: number, outside: OpensOutside) => void
      readonly webHasHistory: (key: string) => boolean
      readonly webKeep: (id: number, key: string) => void
      readonly webSave: (id: number, key: string) => void
      readonly webLive: (streams: readonly string[]) => void
      readonly pageText: (id: number) => Promise<string>
      readonly pageThreads: (id: number, quotes: readonly string[], open: readonly string[]) => Promise<boolean[]>
      readonly shortcuts: (chosen: Shortcuts) => void
      readonly helpItems: (items: readonly HelpItem[]) => void
      readonly keepPicture: (bytes: Uint8Array) => Promise<Fits>
      readonly fitPicture: (file: File) => Promise<Fits>
      readonly capturePanel: (box: Box) => Promise<Fits>
      readonly discardPicture: (file: string) => void
      readonly zoom: () => number
      readonly zoomWindow: (way: ZoomWay) => void
    }
  }
}

export const reconnect = () => window.mozaic.reconnect()

export const notify = (title: string, body: string, bounce: boolean) => window.mozaic.notify(title, body, bounce)

export const chooseFile = (what: "file" | "folder" = "file") => window.mozaic.chooseFile(what)

export const edit = (action: Edit) => window.mozaic.edit(action)

export const webPage = (id: number, outside: OpensOutside) => window.mozaic.webPage(id, outside)

export const webHasHistory = (key: string) => window.mozaic.webHasHistory(key)

export const webKeep = (id: number, key: string) => window.mozaic.webKeep(id, key)

export const webSave = (id: number, key: string) => window.mozaic.webSave(id, key)

export const webLive = (streams: readonly string[]) => window.mozaic.webLive(streams)

export const pageText = (id: number) => window.mozaic.pageText(id)

export const pageThreads = (id: number, quotes: readonly string[], open: readonly string[]) =>
  window.mozaic.pageThreads(id, quotes, open)

export const sendShortcuts = (chosen: Shortcuts) => window.mozaic.shortcuts(chosen)

export const sendHelpItems = (items: readonly HelpItem[]) => window.mozaic.helpItems(items)

export const keepPicture = (bytes: Uint8Array) => window.mozaic.keepPicture(bytes)

export const fitPicture = (file: File) => window.mozaic.fitPicture(file)

export const capturePanel = (box: Box) => window.mozaic.capturePanel(box)

export const discardPicture = (file: string) => window.mozaic.discardPicture(file)

export const windowZoom = () => window.mozaic.zoom()

export const zoomWindow = (way: ZoomWay) => window.mozaic.zoomWindow(way)
