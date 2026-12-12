import { execFileSync } from "node:child_process"

export const TEST_WINDOW = "MOZAIC_TEST_WINDOW"

const LAUNCHER_CHECK_MS = 1000

export type Process = { readonly pid: number; readonly parent: number; readonly command: string }

export const isTestWindow = (env: NodeJS.ProcessEnv) => env[TEST_WINDOW] === "1" && env.MOZAIC_DATA_DIR !== undefined

export const daemonWaitAttempts = (test: boolean) => (test ? 2400 : 200)

export const windowVisibility = (test: boolean) => ({
  show: false,
  paintWhenInitiallyHidden: true,
  showWhenReady: !test,
  backgroundThrottling: !test,
})

export const whenLauncherGone = (launcher: number, parent: () => number, gone: () => void) => {
  const watching = setInterval(() => {
    if (parent() === launcher) return
    clearInterval(watching)
    gone()
  }, LAUNCHER_CHECK_MS)
  return () => clearInterval(watching)
}

export const parseProcesses = (listed: string): Process[] =>
  listed.split("\n").flatMap((line) => {
    const found = /^\s*(\d+)\s+(\d+) (.*)$/.exec(line)
    return found ? [{ pid: Number(found[1]), parent: Number(found[2]), command: found[3] ?? "" }] : []
  })

export const listProcesses = () =>
  parseProcesses(
    execFileSync("/bin/ps", ["-A", "-E", "-ww", "-o", "pid=,ppid=,command="], {
      encoding: "utf8",
      maxBuffer: 64 * 1024 * 1024,
    }),
  )

export const leftBehind = (folder: string, processes: readonly Process[], window: number) =>
  processes
    .filter(({ pid, parent, command }) => command.includes(folder) && pid !== window && parent !== window)
    .map(({ pid }) => pid)
