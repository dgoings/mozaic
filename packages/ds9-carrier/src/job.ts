import { spawn } from "node:child_process"
import { chmodSync, mkdirSync, renameSync, writeFileSync } from "node:fs"
import { dirname } from "node:path"

export const STDOUT_CAP = 1024 * 1024
export const STDERR_TAIL = 4096
export const DEFAULT_WITHIN = 60 * 60
const KILL_GRACE = 10_000
const DRAIN = 2_000
const USAGE = "usage: carrier job <file> [--within <seconds>] -- <argv>\n"
const KEEP = "job-keep"

export type JobState = "running" | "ended" | "timed-out" | "failed"

export type JobFile = {
  state: JobState
  until?: number
  exitCode?: number | null
  stdout?: string
  stderrTail?: string
  truncated?: boolean
}

type Parsed = { file: string; within: number; argv: string[] }

export function parseJob(args: string[]): Parsed | null {
  const split = args.indexOf("--")
  if (split < 1) return null
  const own = args.slice(0, split)
  const argv = args.slice(split + 1)
  const [file, ...flags] = own
  let within = DEFAULT_WITHIN
  if (flags.length === 2 && flags[0] === "--within") within = Number(flags[1])
  else if (flags.length !== 0) return null
  if (!file?.startsWith("/") || argv.length === 0 || !(within > 0)) return null
  return { file, within, argv }
}

export function writeJob(file: string, job: JobFile): void {
  const dir = dirname(file)
  mkdirSync(dir, { recursive: true, mode: 0o700 })
  chmodSync(dir, 0o700)
  const part = `${file}.part-${process.pid}`
  writeFileSync(part, JSON.stringify(job), { mode: 0o600 })
  renameSync(part, file)
}

function launch(script: string, parsed: Parsed): number {
  writeJob(parsed.file, { state: "running", until: Date.now() + parsed.within * 1000 })
  const keeper = spawn(
    process.execPath,
    [script, KEEP, parsed.file, "--within", String(parsed.within), "--", ...parsed.argv],
    { detached: true, stdio: "ignore" },
  )
  keeper.unref()
  return keeper.pid ? 0 : 1
}

function keep(parsed: Parsed): Promise<number> {
  return new Promise((done) => {
    const [command, ...args] = parsed.argv
    const child = spawn(command ?? "", args, { detached: true, stdio: ["ignore", "pipe", "pipe"] })
    let stdout = ""
    let truncated = false
    let stderr = ""
    let state: JobState = "ended"
    child.stdout.on("data", (chunk: Buffer) => {
      const text = chunk.toString("utf8")
      if (stdout.length + text.length <= STDOUT_CAP) stdout += text
      else {
        stdout += text.slice(0, Math.max(0, STDOUT_CAP - stdout.length))
        truncated = true
      }
    })
    child.stderr.on("data", (chunk: Buffer) => {
      stderr = (stderr + chunk.toString("utf8")).slice(-STDERR_TAIL)
    })
    const signal = (name: NodeJS.Signals): void => {
      if (!child.pid) return
      try {
        process.kill(-child.pid, name)
      } catch {}
    }
    let hard: NodeJS.Timeout | undefined
    const limit = setTimeout(() => {
      state = "timed-out"
      signal("SIGTERM")
      hard = setTimeout(() => signal("SIGKILL"), KILL_GRACE)
    }, parsed.within * 1000)
    let finished = false
    const end = (exitCode: number | null, extra = ""): void => {
      if (finished) return
      finished = true
      clearTimeout(limit)
      clearTimeout(hard)
      const failed = state === "ended" && extra !== ""
      writeJob(parsed.file, {
        state: failed ? "failed" : state,
        exitCode,
        stdout,
        stderrTail: (stderr + extra).slice(-STDERR_TAIL),
        truncated,
      })
      done(0)
    }
    child.on("error", (error) => end(null, error.message))
    child.on("exit", (code) => setTimeout(() => end(code), DRAIN))
    child.on("close", (code) => end(code))
  })
}

export async function job(mode: string, args: string[], script: string): Promise<number> {
  const parsed = parseJob(args)
  if (!parsed) {
    process.stderr.write(USAGE)
    return 64
  }
  return mode === KEEP ? keep(parsed) : launch(script, parsed)
}

export const isJobMode = (mode: string | undefined): mode is string => mode === "job" || mode === KEEP
