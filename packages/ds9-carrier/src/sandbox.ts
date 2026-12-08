import { spawn } from "node:child_process"
import { readFileSync } from "node:fs"
import { userInfo } from "node:os"
import { join } from "node:path"

export type Side = "local" | "cloud"

export type Ran = { code: number | null; stdout: string; stderr: string }

const OUTPUT_CAP = 1024 * 1024
const RUN_LIMIT = 120_000

export const outside = (): NodeJS.ProcessEnv => ({
  PATH: process.env.PATH ?? "/usr/bin:/bin:/usr/sbin:/sbin",
  HOME: userInfo().homedir,
})

export const cloudFlag = (side: Side): string[] => (side === "cloud" ? ["--cloud"] : [])

export const sideFlag = (side: Side): string => `--${side}`

const isSide = (value: unknown): value is Side => value === "local" || value === "cloud"

export function run(command: string, args: string[], input?: string): Promise<Ran> {
  return new Promise((done) => {
    const child = spawn(command, args, { env: outside(), stdio: ["pipe", "pipe", "pipe"] })
    let stdout = ""
    let stderr = ""
    const keep = (sofar: string, chunk: Buffer): string =>
      sofar.length < OUTPUT_CAP ? sofar + chunk.toString("utf8") : sofar
    child.stdout.on("data", (chunk: Buffer) => {
      stdout = keep(stdout, chunk)
    })
    child.stderr.on("data", (chunk: Buffer) => {
      stderr = keep(stderr, chunk)
    })
    const limit = setTimeout(() => child.kill("SIGKILL"), RUN_LIMIT)
    let finished = false
    const end = (code: number | null, extra = ""): void => {
      if (finished) return
      finished = true
      clearTimeout(limit)
      done({ code, stdout, stderr: stderr + extra })
    }
    child.on("error", (error) => end(null, error.message))
    child.on("close", (code) => end(code))
    child.stdin.on("error", () => {})
    child.stdin.end(input ?? "")
  })
}

export function savedSide(state: string, box: string): Side | null {
  try {
    const saved: unknown = JSON.parse(readFileSync(join(state, "boxes", `${box}.json`), "utf8"))
    const side = typeof saved === "object" && saved !== null ? (saved as { side?: unknown }).side : null
    return isSide(side) ? side : null
  } catch {
    return null
  }
}

export function listedSide(listing: string, box: string): Side | null {
  try {
    const listed = JSON.parse(listing) as { boxes?: { name?: unknown; where?: unknown }[] }
    const where = listed.boxes?.find((row) => row.name === box)?.where
    return isSide(where) ? where : null
  } catch {
    return null
  }
}

export function uploadScript(dir: string, files: Record<string, string>, tag: string): string {
  const marker = `MOZAIC_DS9_${tag}_EOF`
  const writes = Object.entries(files).map(([name, text]) => {
    const body = text.endsWith("\n") ? text : `${text}\n`
    return `cat > "$d/${name}.part" <<'${marker}'\n${body}${marker}\nmv "$d/${name}.part" "$d/${name}"`
  })
  return ["set -e", `d="${dir}"`, '[ -f "$d/ok" ] && exit 0', 'mkdir -p "$d"', ...writes, 'touch "$d/ok"', ""].join(
    "\n",
  )
}
