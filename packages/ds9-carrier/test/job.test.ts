import { spawn } from "node:child_process"
import { existsSync, mkdtempSync, readFileSync, rmSync, statSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { fileURLToPath } from "node:url"
import { describe, expect, it } from "vitest"
import { parseJob } from "../src/job.ts"
import { alive, until } from "./world.ts"

const repo = fileURLToPath(new URL("../../../", import.meta.url))
const carrier = join(repo, "extensions", "ds9", "link", "carrier.mjs")

type Written = { state: string; exitCode?: number | null; stdout?: string; stderrTail?: string; truncated?: boolean }

const read = (file: string): Written | null => (existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : null)

async function inFolder(test: (dir: string, started: number[]) => Promise<void>): Promise<void> {
  const dir = mkdtempSync(join(tmpdir(), "mozaic-ds9-job-"))
  const started: number[] = []
  try {
    await test(dir, started)
  } finally {
    for (const pid of started)
      for (const target of [-pid, pid])
        try {
          process.kill(target, "SIGKILL")
        } catch {}
    rmSync(dir, { recursive: true, force: true })
  }
}

function launched(dir: string, file: string, within: string, script: string, started: number[]): number {
  const pids = join(dir, "pids")
  const command = `echo $$ >> '${pids}'; ${script}`
  const parent = spawn(
    "sh",
    ["-c", `node '${carrier}' job '${file}' --within ${within} -- sh -c "$1"; sleep 30`, "sh", command],
    { detached: true, stdio: "ignore" },
  )
  if (parent.pid) started.push(parent.pid)
  return parent.pid ?? 0
}

const pidsIn = (dir: string): number[] =>
  existsSync(join(dir, "pids")) ? readFileSync(join(dir, "pids"), "utf8").split("\n").filter(Boolean).map(Number) : []

describe("a job", () => {
  it("reads only a file, a time limit and the argv after --", () => {
    expect(parseJob(["/x/j.json", "--", "ds9", "ls"])).toEqual({ file: "/x/j.json", within: 3600, argv: ["ds9", "ls"] })
    expect(parseJob(["/x/j.json", "--within", "60", "--", "ds9"])?.within).toBe(60)
    for (const bad of [
      ["j.json", "--", "ds9"],
      ["/x/j.json", "--"],
      ["/x/j.json", "--within", "0", "--", "x"],
      ["/x/j.json"],
    ])
      expect(parseJob(bad)).toBeNull()
  })

  it("outlives a SIGKILL of the process group that started it and writes its file", { timeout: 20_000 }, () =>
    inFolder(async (dir, started) => {
      const file = join(dir, "jobs", "create-ds9-api.json")
      const parent = launched(dir, file, "30", "sleep 1.5; echo made; echo warned >&2; exit 3", started)
      await until("the job to start", () => read(file)?.state === "running" && pidsIn(dir).length > 0)
      process.kill(-parent, "SIGKILL")
      await until("the group that started it to end", () => !alive(parent))
      expect(read(file)?.state).toBe("running")
      await until("the job to end", () => read(file)?.state !== "running")
      expect(read(file)).toEqual({
        state: "ended",
        exitCode: 3,
        stdout: "made\n",
        stderrTail: "warned\n",
        truncated: false,
      })
      expect(statSync(file).mode & 0o777).toBe(0o600)
      expect(statSync(join(dir, "jobs")).mode & 0o777).toBe(0o700)
      started.push(...pidsIn(dir))
    }),
  )

  it("is stopped at its time limit and keeps only the first megabyte of its output", { timeout: 20_000 }, () =>
    inFolder(async (dir, started) => {
      const file = join(dir, "jobs", "slow.json")
      launched(dir, file, "2", "head -c 2000000 /dev/zero | tr '\\0' x; sleep 30", started)
      await until("the job to start", () => pidsIn(dir).length > 0)
      const [command] = pidsIn(dir)
      started.push(command ?? 0)
      await until("the job to be stopped", () => read(file)?.state === "timed-out", 15_000)
      const written = read(file)
      expect(written?.stdout?.length).toBe(1024 * 1024)
      expect(written?.truncated).toBe(true)
      await until("the command to end", () => !alive(command ?? 0))
    }),
  )
})
