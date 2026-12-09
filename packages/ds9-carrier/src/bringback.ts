import { spawn } from "node:child_process"
import { createHash } from "node:crypto"
import {
  closeSync,
  linkSync,
  mkdirSync,
  openSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  statfsSync,
  writeFileSync,
  writeSync,
} from "node:fs"
import { join } from "node:path"
import { parseArgs } from "node:util"
import { isSide, outside, type Side, sideFlag } from "./sandbox.ts"

export const MOST_BYTES = 1024 * 1024 * 1024
export const SPARE_BYTES = 512 * 1024 * 1024
export const CHUNK_MB = 8
const MB = 1024 * 1024
const EXEC_LIMIT = 10 * 60_000
const OUTPUT_CAP = 64 * MB
const MOST_TRIES = 20
const WORKSPACE = "/home/agent/workspace"
const BOX = /^[a-z0-9][a-z0-9-]{0,62}$/
const OID = /^[0-9a-f]{40}([0-9a-f]{24})?$/
const SAFE_GIT = ["-c", "core.hooksPath=/dev/null", "-c", "core.fsmonitor=false", "-c", "transfer.fsckObjects=true"]

export type Kind = "branch" | "patch" | "nothing"
export type Result = { ok: boolean; kind?: Kind; where?: string; said: string; bytes?: number; turns?: number }

type Ran = { code: number | null; stdout: string; stderr: string }

type Args = {
  box: string
  side: Side
  folder: string | null
  out: string
  result: string
  ds9: string
  most: number
  turns: number | null
}

export function parseBringBack(argv: string[]): Args | null {
  try {
    const { values } = parseArgs({
      args: argv,
      options: {
        box: { type: "string" },
        side: { type: "string" },
        folder: { type: "string" },
        out: { type: "string" },
        result: { type: "string" },
        ds9: { type: "string", default: "ds9" },
        most: { type: "string" },
        turns: { type: "string" },
      },
    })
    const { box, side, folder, out, result } = values
    if (!box || !BOX.test(box) || !isSide(side) || !out?.startsWith("/") || !result?.startsWith("/")) return null
    if (folder !== undefined && !folder.startsWith("/")) return null
    const most = values.most ? Number(values.most) : MOST_BYTES
    const turns = values.turns === undefined ? null : Number(values.turns)
    if (!(most > 0) || (turns !== null && !Number.isSafeInteger(turns))) return null
    return { box, side, folder: folder ?? null, out, result, ds9: values.ds9 ?? "ds9", most, turns }
  } catch {
    return null
  }
}

function running(command: string, args: string[], cwd?: string): Promise<Ran> {
  return new Promise((done) => {
    const child = spawn(command, args, { env: outside(), cwd, stdio: ["ignore", "pipe", "pipe"] })
    const out: Buffer[] = []
    let size = 0
    let stderr = ""
    child.stdout.on("data", (chunk: Buffer) => {
      size += chunk.length
      if (size <= OUTPUT_CAP) out.push(chunk)
    })
    child.stderr.on("data", (chunk: Buffer) => {
      stderr = (stderr + chunk.toString("utf8")).slice(-4096)
    })
    const limit = setTimeout(() => child.kill("SIGKILL"), EXEC_LIMIT)
    let finished = false
    const end = (code: number | null, extra = ""): void => {
      if (finished) return
      finished = true
      clearTimeout(limit)
      const over = size > OUTPUT_CAP ? "it printed more than Mozaic reads" : ""
      done({ code: over ? null : code, stdout: Buffer.concat(out).toString("utf8"), stderr: stderr + extra + over })
    }
    child.on("error", (error) => end(null, error.message))
    child.on("close", (code) => end(code))
  })
}

const lastLine = (text: string): string =>
  text
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean)
    .pop() ?? ""

async function inBox(args: Args, script: string, words: string[]): Promise<string> {
  const argv = ["exec", args.box, sideFlag(args.side), "--cwd", WORKSPACE, "--timeout", "10m", "--json", "--"]
  const ran = await running(args.ds9, [...argv, "sh", "-c", script, "sh", ...words])
  let said: { exitCode?: number; stdout?: string; stderr?: string; error?: string } = {}
  try {
    said = JSON.parse(lastLine(ran.stdout))
  } catch {}
  if (ran.code === 0 && said.exitCode === 0 && typeof said.stdout === "string") return said.stdout
  const why = said.error ?? lastLine(said.stderr ?? "") ?? ""
  throw new Error(why || lastLine(ran.stderr) || `ds9 exec exited with ${ran.code}`)
}

export const prepareScript = [
  "set -e",
  'box="$1"; id="$2"',
  'git rev-parse --is-inside-work-tree >/dev/null 2>&1 || { echo "state not-a-checkout"; exit 0; }',
  'dir="$HOME/.mozaic/ds9/bring-back"',
  'mkdir -p "$dir"',
  'rm -f "$dir"/*',
  'f="$dir/$id"',
  'g() { git -c core.hooksPath=/dev/null -c commit.gpgsign=false -c user.name=Mozaic -c user.email=mozaic@localhost "$@"; }',
  "if git rev-parse -q --verify refs/tags/ds9-baseline >/dev/null; then",
  "  g add -A",
  '  g diff --binary --cached ds9-baseline > "$f"',
  "  kind=patch",
  '  [ -s "$f" ] || { echo "state nothing"; exit 0; }',
  "else",
  '  up=$(git rev-parse --abbrev-ref --symbolic-full-name "@{u}" 2>/dev/null) || { echo "state no-upstream"; exit 0; }',
  '  if [ -n "$(git status --porcelain)" ]; then g add -A; g commit -q --no-verify -m "ds9: work from $box"; fi',
  '  [ "$(git rev-list --count "$up..HEAD")" != 0 ] || { echo "state nothing"; exit 0; }',
  '  g bundle create "$f" "$up..HEAD" >/dev/null 2>&1',
  "  kind=bundle",
  "fi",
  "size=$(wc -c < \"$f\" | tr -d ' ')",
  'if command -v sha256sum >/dev/null 2>&1; then sum=$(sha256sum "$f" | cut -d" " -f1); else sum=$(shasum -a 256 "$f" | cut -d" " -f1); fi',
  'echo "ready $kind $size $sum"',
].join("\n")

const chunkScript = 'dd if="$HOME/.mozaic/ds9/bring-back/$1" bs=1048576 skip="$2" count="$3" 2>/dev/null | base64'
const cleanScript = 'rm -f "$HOME/.mozaic/ds9/bring-back/$1"'

export type Prepared =
  | { state: "ready"; kind: "patch" | "bundle"; size: number; sum: string }
  | { state: "nothing" | "no-upstream" | "not-a-checkout" }

export function parsePrepared(stdout: string): Prepared | null {
  const words = lastLine(stdout).split(" ")
  if (words[0] === "state" && words.length === 2) {
    const state = words[1]
    if (state === "nothing" || state === "no-upstream" || state === "not-a-checkout") return { state }
    return null
  }
  const [word, kind, size, sum] = words
  if (word !== "ready" || words.length !== 4 || (kind !== "patch" && kind !== "bundle")) return null
  if (!/^[0-9]{1,15}$/.test(size ?? "") || !/^[0-9a-f]{64}$/.test(sum ?? "")) return null
  return { state: "ready", kind, size: Number(size), sum: sum ?? "" }
}

export function roomFor(size: number, most: number, free: number): string | null {
  const mb = (bytes: number): string => `${Math.ceil(bytes / MB)} MB`
  if (size > most) return `The work is ${mb(size)}, over Mozaic's ${mb(most)} limit for bringing work back`
  if (free < size + SPARE_BYTES)
    return `The work is ${mb(size)} and this Mac has ${mb(free)} free, so Mozaic didn't write it: free some space and bring it back again`
  return null
}

function freeBytes(dir: string): number {
  const stats = statfsSync(dir)
  return Number(stats.bavail) * Number(stats.bsize)
}

async function copied(args: Args, id: string, size: number, sum: string, part: string): Promise<void> {
  const file = openSync(part, "wx", 0o600)
  const hash = createHash("sha256")
  try {
    let written = 0
    for (let at = 0; written < size; at += CHUNK_MB) {
      const text = await inBox(args, chunkScript, [id, String(at), String(CHUNK_MB)])
      const bytes = Buffer.from(text.replace(/\s+/g, ""), "base64")
      const expected = Math.min(CHUNK_MB * MB, size - written)
      if (bytes.length !== expected) throw new Error("the work came back cut short, so Mozaic didn't keep it")
      writeSync(file, bytes)
      hash.update(bytes)
      written += bytes.length
    }
  } finally {
    closeSync(file)
  }
  if (hash.digest("hex") !== sum) throw new Error("the work changed on the way back, so Mozaic didn't keep it")
}

function cleanParts(out: string, box: string): void {
  for (const name of readdirSync(out))
    if (name.startsWith(`.part-${box}-`)) rmSync(join(out, name), { recursive: true, force: true })
}

export const stamp = (now: Date): string => now.toISOString().replace(/[-:]/g, "").replace(/\..*$/, "")

export function placedPatch(part: string, out: string, box: string, now: Date): string {
  const base = `${box}-${stamp(now)}`
  for (let n = 1; n <= MOST_TRIES; n++) {
    const target = join(out, n === 1 ? `${base}.patch` : `${base}-${n}.patch`)
    try {
      linkSync(part, target)
      return target
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code !== "EEXIST") throw error
    }
  }
  throw new Error(`${MOST_TRIES} patches named ${base} already exist`)
}

const git = (folder: string, args: string[]): Promise<Ran> => running("git", [...SAFE_GIT, "-C", folder, ...args])

async function gitOk(folder: string, args: string[], why: string): Promise<string> {
  const ran = await git(folder, args)
  if (ran.code !== 0) throw new Error(`${why}: ${lastLine(ran.stderr) || `git exited with ${ran.code}`}`)
  return ran.stdout
}

export const branchNames = (box: string): string[] =>
  Array.from({ length: MOST_TRIES }, (_, at) => (at === 0 ? `ds9/${box}` : `ds9/${box}-${at + 1}`))

async function checkedOut(folder: string): Promise<Set<string>> {
  const listed = await gitOk(folder, ["worktree", "list", "--porcelain"], "git couldn't list the folder's worktrees")
  return new Set(
    listed
      .split("\n")
      .filter((line) => line.startsWith("branch "))
      .map((line) => line.slice("branch ".length).trim()),
  )
}

async function placedBranch(folder: string, box: string, head: string): Promise<string> {
  const busy = await checkedOut(folder)
  for (const name of branchNames(box)) {
    const ref = `refs/heads/${name}`
    if (busy.has(ref)) continue
    const found = await git(folder, ["rev-parse", "-q", "--verify", `${ref}^{commit}`])
    const existing = found.code === 0 ? found.stdout.trim() : null
    if (existing === head) return name
    if (existing !== null) {
      const ahead = await git(folder, ["merge-base", "--is-ancestor", existing, head])
      if (ahead.code !== 0) continue
    }
    const updated = await git(folder, ["update-ref", "-m", `ds9: brought back from ${box}`, ref, head, existing ?? ""])
    if (updated.code === 0) return name
  }
  throw new Error(`ds9/${box} and ${MOST_TRIES - 1} more names for it are taken`)
}

async function fetched(folder: string, bundle: string, box: string): Promise<string> {
  await gitOk(folder, ["rev-parse", "--git-dir"], `${folder} isn't a Git checkout on this Mac`)
  await gitOk(
    folder,
    ["bundle", "verify", "-q", bundle],
    `${folder} is missing commits the work builds on, so fetch its branch first`,
  )
  const heads = await gitOk(folder, ["bundle", "list-heads", bundle], "git couldn't read the work")
  const head = heads
    .split("\n")
    .map((line) => line.trim().split(" "))
    .find(([, ref]) => ref === "HEAD")?.[0]
  if (!head || !OID.test(head)) throw new Error("the work came back without a commit to put on a branch")
  await gitOk(
    folder,
    ["fetch", "-q", "--no-write-fetch-head", "--no-tags", bundle, "HEAD"],
    "git couldn't fetch the work",
  )
  await gitOk(folder, ["cat-file", "-e", `${head}^{commit}`], "git couldn't find the work's commit after fetching it")
  return placedBranch(folder, box, head)
}

function writeResult(file: string, result: Result): void {
  mkdirSync(join(file, ".."), { recursive: true, mode: 0o700 })
  const part = `${file}.part-${process.pid}`
  writeFileSync(part, JSON.stringify(result), { mode: 0o600 })
  renameSync(part, file)
}

const nothingSaid: Record<"nothing" | "no-upstream" | "not-a-checkout", (box: string) => string> = {
  nothing: (box) => `${box} has nothing new to bring back`,
  "no-upstream": (box) => `${box}'s checkout has no upstream branch, so Mozaic can't tell what's new in it`,
  "not-a-checkout": (box) => `${box}'s workspace isn't a Git checkout, so Mozaic can't tell what changed in it`,
}

async function broughtBack(args: Args): Promise<Result> {
  const id = `${Date.now().toString(36)}-${process.pid}`
  const prepared = parsePrepared(await inBox(args, prepareScript, [args.box, id]))
  if (!prepared) throw new Error(`${args.box} answered in a way Mozaic can't read`)
  if (prepared.state === "nothing") return { ok: true, kind: "nothing", where: "", said: nothingSaid.nothing(args.box) }
  if (prepared.state !== "ready") return { ok: false, said: nothingSaid[prepared.state](args.box) }
  if (prepared.kind === "bundle" && !args.folder)
    throw new Error(`Mozaic doesn't know which folder on this Mac ${args.box} was made from`)
  mkdirSync(args.out, { recursive: true, mode: 0o700 })
  cleanParts(args.out, args.box)
  const room = roomFor(prepared.size, args.most, freeBytes(args.out))
  if (room) return { ok: false, said: room, bytes: prepared.size }
  const staging = join(args.out, `.part-${args.box}-${id}`)
  mkdirSync(staging, { mode: 0o700 })
  try {
    const part = join(staging, prepared.kind)
    await copied(args, id, prepared.size, prepared.sum, part)
    if (prepared.kind === "patch") {
      const where = placedPatch(part, args.out, args.box, new Date())
      return { ok: true, kind: "patch", where, said: `${args.box}'s work is in ${where}`, bytes: prepared.size }
    }
    const branch = await fetched(args.folder ?? "", part, args.box)
    return {
      ok: true,
      kind: "branch",
      where: branch,
      said: `${args.box}'s work is on ${branch} in ${args.folder}`,
      bytes: prepared.size,
    }
  } finally {
    rmSync(staging, { recursive: true, force: true })
    await inBox(args, cleanScript, [id]).catch(() => "")
  }
}

export async function bringBack(argv: string[]): Promise<number> {
  const args = parseBringBack(argv)
  if (!args) {
    process.stderr.write(
      "usage: carrier bring-back --box <box> --side local|cloud [--folder <dir>] --out <dir> --result <file> [--ds9 <cmd>]\n",
    )
    return 64
  }
  let result: Result
  try {
    result = await broughtBack(args)
  } catch (error) {
    result = { ok: false, said: error instanceof Error ? error.message : String(error) }
  }
  if (args.turns !== null) result.turns = args.turns
  writeResult(args.result, result)
  process.stdout.write(`${JSON.stringify(result)}\n`)
  return result.ok ? 0 : 1
}

export const readResult = (file: string): Result | null => {
  try {
    return JSON.parse(readFileSync(file, "utf8")) as Result
  } catch {
    return null
  }
}
