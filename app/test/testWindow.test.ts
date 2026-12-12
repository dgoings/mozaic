import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"
import {
  daemonWaitAttempts,
  isTestWindow,
  leftBehind,
  parseProcesses,
  TEST_WINDOW,
  whenLauncherGone,
  windowVisibility,
} from "../src/main/testWindow.ts"

describe("a test window", () => {
  it("is one launched with the test flag and a data folder of its own", () => {
    expect(isTestWindow({ [TEST_WINDOW]: "1", MOZAIC_DATA_DIR: "/tmp/mz-see/data" })).toBe(true)
  })

  it("isn't one without a data folder of its own, so it never stops the daemon you use", () => {
    expect(isTestWindow({ [TEST_WINDOW]: "1" })).toBe(false)
  })

  it("isn't one without the test flag", () => {
    expect(isTestWindow({ MOZAIC_DATA_DIR: "/tmp/mz-see/data" })).toBe(false)
    expect(isTestWindow({ [TEST_WINDOW]: "0", MOZAIC_DATA_DIR: "/tmp/mz-see/data" })).toBe(false)
  })
})

describe("how long a window waits for its daemon to answer", () => {
  it("is two minutes for a test window, whose daemon may start slowly on the efficiency cores", () => {
    expect(daemonWaitAttempts(true) * 50).toBe(120_000)
  })

  it("stays ten seconds for a window you use", () => {
    expect(daemonWaitAttempts(false) * 50).toBe(10_000)
  })
})

describe("a test window's visibility", () => {
  it("is never shown, so it doesn't pop up or take focus, but it still paints and isn't throttled", () => {
    expect(windowVisibility(true)).toEqual({
      show: false,
      paintWhenInitiallyHidden: true,
      showWhenReady: false,
      backgroundThrottling: false,
    })
  })

  it("is shown when ready for a window you use", () => {
    expect(windowVisibility(false)).toEqual({
      show: false,
      paintWhenInitiallyHidden: true,
      showWhenReady: true,
      backgroundThrottling: true,
    })
  })
})

describe("what a test window leaves behind", () => {
  const DATA = "/tmp/mz-see/data"
  const listed = [
    "  700     1 /Applications/Mozaic.app/Contents/MacOS/Electron HOME=/Users/you",
    "  900   800 /node_modules/electron/dist/Electron.app/Contents/MacOS/Electron /repo/app MOZAIC_DATA_DIR=/tmp/mz-see/data",
    "  901   900 Electron Helper (Renderer) --type=renderer --user-data-dir=/tmp/mz-see/data/window",
    "  950     1 /repo/target/debug/mozaic-pty /tmp/mz-see/data/pty/0a1b.sock 80 24 /bin/zsh -il",
    "  951   950 /bin/zsh -il MOZAIC_DATA_DIR=/tmp/mz-see/data",
    "  960     1 /repo/target/debug/mozaicd MOZAIC_DATA_DIR=/tmp/mz-other/data",
    "",
  ].join("\n")

  it("reads each process's id, parent, and command", () => {
    expect(parseProcesses(listed)[1]).toEqual({
      pid: 900,
      parent: 800,
      command:
        "/node_modules/electron/dist/Electron.app/Contents/MacOS/Electron /repo/app MOZAIC_DATA_DIR=/tmp/mz-see/data",
    })
    expect(parseProcesses(listed)).toHaveLength(6)
  })

  it("is what names its data folder, apart from the window and its own helpers", () => {
    expect(leftBehind(DATA, parseProcesses(listed), 900)).toEqual([950, 951])
  })
})

describe("watching the script that launched a test window", () => {
  beforeEach(() => vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] }))
  afterEach(() => vi.useRealTimers())

  it("says so once, within a second of the window's parent no longer being that script", () => {
    let parent = 4242
    const gone = vi.fn()
    whenLauncherGone(4242, () => parent, gone)
    vi.advanceTimersByTime(5000)
    expect(gone).not.toHaveBeenCalled()
    parent = 1
    vi.advanceTimersByTime(1000)
    expect(gone).toHaveBeenCalledTimes(1)
    vi.advanceTimersByTime(5000)
    expect(gone).toHaveBeenCalledTimes(1)
  })

  it("says nothing once stopped", () => {
    let parent = 4242
    const gone = vi.fn()
    const stop = whenLauncherGone(4242, () => parent, gone)
    stop()
    parent = 1
    vi.advanceTimersByTime(5000)
    expect(gone).not.toHaveBeenCalled()
  })
})
