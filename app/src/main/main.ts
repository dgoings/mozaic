import { randomUUID } from "node:crypto"
import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { Effect } from "effect"
import {
  app,
  BrowserWindow,
  dialog,
  type Event,
  ipcMain,
  Menu,
  MessageChannelMain,
  Notification,
  screen,
  shell,
  type WebContents,
  webContents,
} from "electron"
import type { OpensOutside } from "../generated/mozaic_ui.ts"
import { type Bounds, keepOnScreen, readBounds, writeBounds } from "./bounds.ts"
import { ensureDaemon, place, reconnectWhenBack, stopDaemon } from "./daemon.ts"
import { isEdit } from "./edits.ts"
import { type Fitted, fitted } from "./fitPicture.ts"
import { type HelpItem, isHelpItems, menuTitle } from "./help.ts"
import { opensOutside } from "./links.ts"
import { PAGE_THREADS, TINT_CSS } from "./pageThreads.ts"
import { discard, type Fits, isBox, pictureFolder, wholePixels, written } from "./pictures.ts"
import { relay } from "./relay.ts"
import { type Fingerprint, nextStep, readFingerprint, watchBuilds } from "./reload.ts"
import {
  AGENT,
  CLOSING,
  isShortcuts,
  keysFor,
  type MenuCommand,
  MOVES,
  NEW,
  OPENING,
  RESIZING,
  type Shortcuts,
  SIDEBARS,
  SNAPS,
  SPLITS,
  STEPS,
  VIEW,
  WORKSPACES,
} from "./shortcuts.ts"
import {
  daemonWaitAttempts,
  isTestWindow,
  leftBehind,
  listProcesses,
  whenLauncherGone,
  windowVisibility,
} from "./testWindow.ts"
import { isOutside, leaves, PAGE_TEXT, restoringKey, STEPPING, STEPPING_WORLD, WEB_SESSION } from "./web.ts"
import { forgetOutside, recall, remember } from "./webHistory.ts"
import { isZoomWay, zoomedLevel } from "./zooming.ts"

const appPath = app.isPackaged ? app.getAppPath() : fs.realpathSync(app.getAppPath())
const daemon = place(appPath, process.env, app.isPackaged ? process.resourcesPath : null)
const dist = path.join(appPath, "dist")
app.setPath("userData", daemon.profile)
const testWindow = isTestWindow(process.env)

const stopLeftBehind = () => {
  for (const pid of leftBehind(path.dirname(daemon.socket), listProcesses(), process.pid)) {
    try {
      process.kill(pid, "SIGKILL")
    } catch {}
  }
}

const quitWithLauncher = () =>
  whenLauncherGone(
    process.ppid,
    () => process.ppid,
    () =>
      Effect.runPromise(stopDaemon(daemon).pipe(Effect.ignore)).finally(() => {
        stopLeftBehind()
        app.quit()
      }),
  )

if (testWindow) {
  app.dock?.hide()
  quitWithLauncher()
}

const RECHECK_MS = 1000

const activity = new Map<number, number>()

const touched = (page: WebContents) => activity.set((page.hostWebContents ?? page).id, Date.now())

let loaded: Fingerprint | null = readFingerprint(dist)
let waiting: ReturnType<typeof setInterval> | undefined

const quietMoments = () =>
  BrowserWindow.getAllWindows().map((window) => ({
    now: Date.now(),
    lastActive: activity.get(window.webContents.id) ?? 0,
    focused: window.isFocused(),
  }))

const reloadWhenQuiet = () => {
  if (waiting !== undefined || loaded === null) return
  const check = () => {
    const now = readFingerprint(dist)
    const step = loaded === null ? "drop" : nextStep(loaded, now, quietMoments())
    if (step === "wait") return
    clearInterval(waiting)
    waiting = undefined
    if (step === "restart") {
      app.relaunch()
      app.quit()
      return
    }
    if (step !== "reload") return
    loaded = now
    for (const window of BrowserWindow.getAllWindows()) window.webContents.reload()
  }
  waiting = setInterval(check, RECHECK_MS)
  check()
}

if (!app.isPackaged && !testWindow) watchBuilds(appPath, reloadWhenQuiet)

const SAVE_BOUNDS_MS = 500

const keepBounds = (window: BrowserWindow) => {
  let saving: ReturnType<typeof setTimeout> | undefined
  const save = () => {
    clearTimeout(saving)
    if (window.isDestroyed() || window.isMinimized() || window.isFullScreen()) return
    writeBounds(daemon.profile, window.getBounds())
  }
  const later = () => {
    clearTimeout(saving)
    saving = setTimeout(save, SAVE_BOUNDS_MS)
  }
  window.on("move", later)
  window.on("resize", later)
  window.on("close", save)
}

const savedBounds = (): Partial<Bounds> =>
  keepOnScreen(
    readBounds(daemon.profile),
    screen.getAllDisplays().map((display) => display.workArea),
  )

const openWindow = () => {
  const { showWhenReady, backgroundThrottling, ...visibility } = windowVisibility(testWindow)
  const window = new BrowserWindow({
    ...savedBounds(),
    ...visibility,
    backgroundColor: "#232634",
    title: "Mozaic",
    titleBarStyle: "hiddenInset",
    webPreferences: { preload: path.join(dist, "preload.cjs"), webviewTag: true, backgroundThrottling },
  })
  let stop = () => {}
  let cancelReconnect = () => {}
  const reconnecting = () => {
    cancelReconnect()
    window.webContents.send("daemon-restarting")
    cancelReconnect = reconnectWhenBack(daemon.socket, {
      back: () => window.webContents.reload(),
      gaveUp: () => window.webContents.send("daemon-lost"),
    })
  }
  window.webContents.on("did-finish-load", () => {
    cancelReconnect()
    stop()
    const { port1, port2 } = new MessageChannelMain()
    stop = relay(daemon.socket, port1, reconnecting)
    window.webContents.postMessage("daemon", null, [port2])
  })
  window.webContents.on("will-navigate", (event, url) => {
    event.preventDefault()
    if (opensOutside(url)) shell.openExternal(url)
  })
  window.webContents.setWindowOpenHandler(({ url }) => {
    if (opensOutside(url)) shell.openExternal(url)
    return { action: "deny" }
  })
  keepBounds(window)
  window.on("closed", () => {
    cancelReconnect()
    stop()
  })
  if (showWhenReady) window.once("ready-to-show", () => window.show())
  window.loadFile(path.join(dist, "index.html"), { query: { home: os.homedir() } })
}

const menuCommand = (command: string) => (_: unknown, window: unknown) =>
  (window instanceof BrowserWindow ? window : BrowserWindow.getFocusedWindow())?.webContents.send("menu", command)

let shortcuts: Shortcuts = {}

let help: readonly HelpItem[] = []

const items = (commands: readonly MenuCommand[]) =>
  commands.map((each) => ({
    label: each.label,
    accelerator: keysFor(each, shortcuts),
    click: menuCommand(each.command),
  }))

const buildMenu = () =>
  Menu.setApplicationMenu(
    Menu.buildFromTemplate([
      { role: "appMenu" },
      {
        label: "File",
        submenu: [
          ...items(NEW),
          { type: "separator" },
          ...items(OPENING),
          { type: "separator" },
          ...items(CLOSING),
          { role: "close", label: "Close Window", accelerator: "Shift+CmdOrCtrl+W" },
        ],
      },
      { role: "editMenu" },
      {
        label: "View",
        submenu: [
          { role: "reload" },
          { role: "forceReload" },
          { role: "toggleDevTools" },
          { type: "separator" },
          ...items(VIEW),
          { label: "Zoom In", accelerator: "CmdOrCtrl+=", visible: false, click: menuCommand("zoom-in") },
          { type: "separator" },
          { role: "togglefullscreen" },
        ],
      },
      {
        label: "Go",
        submenu: [
          ...items(STEPS),
          { type: "separator" },
          ...items(WORKSPACES),
          { type: "separator" },
          ...items(SIDEBARS),
        ],
      },
      { label: "Agent", submenu: items(AGENT) },
      {
        role: "windowMenu",
        submenu: [
          { role: "minimize" },
          { role: "zoom" },
          { type: "separator" },
          ...items(SPLITS),
          { type: "separator" },
          ...items(MOVES),
          { type: "separator" },
          ...items(RESIZING),
          { type: "separator" },
          ...items(SNAPS),
          { type: "separator" },
          { role: "front" },
        ],
      },
      ...(help.length === 0
        ? []
        : [
            {
              role: "help" as const,
              submenu: help.map(({ command, label }) => ({ label: menuTitle(label), click: menuCommand(command) })),
            },
          ]),
    ]),
  )

buildMenu()

ipcMain.on("shortcuts", (_, chosen: unknown) => {
  if (!isShortcuts(chosen)) return
  shortcuts = chosen
  buildMenu()
})

ipcMain.on("help-items", (_, items: unknown) => {
  if (!isHelpItems(items)) return
  help = items
  buildMenu()
})

const outsides = new Map<number, OpensOutside>()

let restoring: string | undefined

const showing = (page: WebContents) => {
  page.setWindowOpenHandler(({ url }) => {
    if (opensOutside(url)) shell.openExternal(url)
    return { action: "deny" }
  })
  const leaving = (details: Event<{ url: string; isMainFrame: boolean }>) => {
    if (!details.isMainFrame || !leaves(outsides.get(page.id) ?? "newWindows", page.getURL(), details.url)) return
    details.preventDefault()
    if (opensOutside(details.url)) shell.openExternal(details.url)
  }
  page.on("will-navigate", leaving)
  page.on("will-redirect", leaving)
  page.on("dom-ready", () => page.executeJavaScriptInIsolatedWorld(STEPPING_WORLD, [{ code: STEPPING }]))
  page.once("destroyed", () => outsides.delete(page.id))
}

app.on("web-contents-created", (_, contents) => {
  contents.on("before-input-event", () => touched(contents))
  contents.on("will-attach-webview", (event, preferences, params) => {
    delete preferences.preload
    preferences.nodeIntegration = false
    preferences.contextIsolation = true
    preferences.sandbox = true
    params.partition = WEB_SESSION
    const key = restoringKey(params.src ?? "")
    if (key !== undefined && recall(key)) {
      restoring = key
      params.src = ""
    } else if (!opensOutside(params.src ?? "")) event.preventDefault()
  })
  contents.on("did-attach-webview", (_, page) => {
    showing(page)
    const history = restoring === undefined ? undefined : recall(restoring)
    restoring = undefined
    if (history) page.navigationHistory.restore({ entries: [...history.entries], index: history.index }).catch(() => {})
  })
})

ipcMain.on("active", (event) => touched(event.sender))

ipcMain.on("web-page", (_, id: unknown, outside: unknown) => {
  if (typeof id === "number" && isOutside(outside)) outsides.set(id, outside)
})

const SAVE_EVERY_MS = 1500

const savedPages = new Map<number, string>()

const saveHistory = (id: number, key: string) => {
  const page = webContents.fromId(id)
  if (!page || page.isDestroyed()) return
  const { navigationHistory } = page
  remember(key, navigationHistory.getAllEntries(), navigationHistory.getActiveIndex())
}

setInterval(() => {
  for (const [id, key] of savedPages) saveHistory(id, key)
}, SAVE_EVERY_MS)

ipcMain.on("web-has-history", (event, key: unknown) => {
  event.returnValue = typeof key === "string" && recall(key) !== undefined
})

ipcMain.on("web-keep", (_, id: unknown, key: unknown) => {
  if (typeof id !== "number" || typeof key !== "string") return
  const page = webContents.fromId(id)
  if (!page || page.isDestroyed()) return
  savedPages.set(id, key)
  page.once("destroyed", () => savedPages.delete(id))
})

ipcMain.on("web-save", (_, id: unknown, key: unknown) => {
  if (typeof id === "number" && typeof key === "string") saveHistory(id, key)
})

ipcMain.on("web-live", (_, streams: unknown) => {
  if (Array.isArray(streams))
    forgetOutside(new Set(streams.filter((stream): stream is string => typeof stream === "string")))
})

ipcMain.handle("page-text", async (_, id: unknown) => {
  const page = typeof id === "number" && outsides.has(id) ? webContents.fromId(id) : undefined
  if (!page) return ""
  const text: unknown = await page.executeJavaScriptInIsolatedWorld(STEPPING_WORLD, [{ code: PAGE_TEXT }])
  return typeof text === "string" ? text : ""
})

const tintedPages = new Set<number>()

ipcMain.handle("page-threads", async (_, id: unknown, quotes: unknown, open: unknown) => {
  const page = typeof id === "number" && outsides.has(id) ? webContents.fromId(id) : undefined
  const asked = Array.isArray(quotes) && quotes.every((quote) => typeof quote === "string")
  if (!page || page.isDestroyed() || !asked) return []
  const shown = Array.isArray(open) ? open.filter((index): index is string => typeof index === "string") : []
  if (!tintedPages.has(id as number)) {
    tintedPages.add(id as number)
    page.once("destroyed", () => tintedPages.delete(id as number))
    await page.insertCSS(TINT_CSS)
  }
  const found: unknown = await page.executeJavaScriptInIsolatedWorld(STEPPING_WORLD, [
    { code: PAGE_THREADS({ quotes: quotes as string[], open: shown }) },
  ])
  return Array.isArray(found) ? found : []
})

const restartRebuilt = Effect.promise(() =>
  testWindow
    ? Promise.resolve({ response: 0 })
    : dialog.showMessageBox({
        type: "question",
        message: "Mozaic's daemon is older than this build",
        detail:
          "Restart it to run the new one. Terminals keep running and Claude's sessions pick up where they were, but a turn Claude is in the middle of stops.",
        buttons: ["Restart", "Keep the running one"],
        defaultId: 0,
        cancelId: 1,
      }),
).pipe(Effect.map(({ response }) => response === 0))

const started = (then: () => void) =>
  Effect.runPromise(
    ensureDaemon(daemon, restartRebuilt, daemonWaitAttempts(testWindow)).pipe(
      Effect.match({
        onSuccess: then,
        onFailure: (error) => {
          if (testWindow) console.error("Mozaic couldn't start its daemon", error.message)
          else dialog.showErrorBox("Mozaic couldn't start its daemon", error.message)
        },
      }),
    ),
  )

ipcMain.on("reconnect", (event) => started(() => event.sender.reload()))

ipcMain.handle("choose-file", async (event, what: unknown) => {
  const window = BrowserWindow.fromWebContents(event.sender)
  const options = { properties: [what === "folder" ? ("openDirectory" as const) : ("openFile" as const)] }
  const chosen = await (window ? dialog.showOpenDialog(window, options) : dialog.showOpenDialog(options))
  return chosen.canceled ? null : (chosen.filePaths[0] ?? null)
})

const pictures = pictureFolder(daemon.profile)

const kept = (made: Fitted): Fits =>
  "problem" in made ? made : { path: written(pictures, made.bytes, made.extension, randomUUID()) }

ipcMain.handle("keep-picture", (_, bytes: unknown): Fits => {
  if (!(bytes instanceof Uint8Array)) return { problem: "That isn't a picture" }
  return kept(fitted(bytes))
})

ipcMain.handle("fit-picture", async (_, file: unknown): Promise<Fits> => {
  if (typeof file !== "string") return { problem: "That isn't a picture" }
  try {
    return kept(fitted(await fs.promises.readFile(file)))
  } catch {
    return { problem: `Couldn't read ${path.basename(file)}` }
  }
})

ipcMain.handle("capture-panel", async (event, box: unknown): Promise<Fits> => {
  if (!isBox(box)) return { problem: "There's no panel to take a picture of" }
  const image = await event.sender.capturePage(wholePixels(box, event.sender.getZoomFactor()))
  return image.isEmpty() ? { problem: "The window gave back an empty picture" } : kept(fitted(image.toPNG()))
})

ipcMain.on("discard-picture", (_, file: unknown) => {
  if (typeof file === "string") discard(pictures, file)
})

ipcMain.on("zoom-window", (event, way: unknown) => {
  if (isZoomWay(way)) event.sender.setZoomLevel(zoomedLevel(event.sender.getZoomLevel(), way))
})

ipcMain.on("edit", (event, action: unknown) => {
  if (isEdit(action)) event.sender[action]()
})

ipcMain.on("notify", (event, title: string, body: string, bounce: unknown) => {
  const window = BrowserWindow.fromWebContents(event.sender)
  if (testWindow || !window || window.isFocused()) return
  const notification = new Notification({ title, body })
  notification.on("click", () => {
    window.show()
    window.focus()
  })
  notification.show()
  if (bounce !== false) app.dock?.bounce("informational")
})

app.whenReady().then(() =>
  started(openWindow).then(() => {
    if (BrowserWindow.getAllWindows().length === 0) app.quit()
  }),
)

app.on("window-all-closed", () => app.quit())
