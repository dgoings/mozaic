import { spawn } from "node:child_process"
import { mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs"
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

export const isSide = (value: unknown): value is Side => value === "local" || value === "cloud"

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

function saved(state: string, box: string): Record<string, unknown> | null {
  try {
    const value: unknown = JSON.parse(readFileSync(join(state, "boxes", `${box}.json`), "utf8"))
    return typeof value === "object" && value !== null ? (value as Record<string, unknown>) : null
  } catch {
    return null
  }
}

export function savedSide(state: string, box: string): Side | null {
  const side = saved(state, box)?.side
  return isSide(side) ? side : null
}

export function savedState(state: string, box: string): string | null {
  const said = saved(state, box)?.state
  return typeof said === "string" ? said : null
}

export function savedNetwork(state: string, box: string): string | null {
  const network = saved(state, box)?.network
  return typeof network === "string" ? network : null
}

export type Listed = { where: Side; status: string }

export function listedBox(listing: string, box: string): Listed | null {
  try {
    const listed = JSON.parse(listing) as { boxes?: { name?: unknown; where?: unknown; status?: unknown }[] }
    const row = listed.boxes?.find((found) => found.name === box)
    if (!row || !isSide(row.where)) return null
    return { where: row.where, status: typeof row.status === "string" ? row.status : "unknown" }
  } catch {
    return null
  }
}

export const listedSide = (listing: string, box: string): Side | null => listedBox(listing, box)?.where ?? null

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

export function writeStatus(state: string, box: string, preparing: string | null): void {
  const file = join(state, "boxes", `${box}.status`)
  try {
    if (preparing === null) {
      rmSync(file, { force: true })
      return
    }
    mkdirSync(join(state, "boxes"), { recursive: true })
    const part = `${file}.part-${process.pid}`
    writeFileSync(part, JSON.stringify({ preparing }))
    renameSync(part, file)
  } catch {}
}
