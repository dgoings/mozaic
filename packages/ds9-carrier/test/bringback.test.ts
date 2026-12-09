import { execFileSync, spawnSync } from "node:child_process"
import {
  chmodSync,
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { fileURLToPath } from "node:url"
import { describe, expect, it } from "vitest"
import { branchNames, parseBringBack, parsePrepared, roomFor } from "../src/bringback.ts"

const repo = fileURLToPath(new URL("../../../", import.meta.url))
const carrier = join(repo, "extensions", "ds9", "link", "carrier.mjs")
const fakes = join(repo, "fixtures", "ds9")
const BOX = "ds9-api-k3x9q"

const quiet = {
  ...Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith("GIT_"))),
  GIT_CONFIG_GLOBAL: "/dev/null",
  GIT_CONFIG_NOSYSTEM: "1",
}
const git = (cwd: string, ...args: string[]): string =>
  execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@localhost", "-c", "commit.gpgsign=false", ...args], {
    cwd,
    encoding: "utf8",
    env: quiet,
  }).trim()

type Result = { ok: boolean; kind?: string; where?: string; said: string; bytes?: number; turns?: number }

class Place {
  readonly root = mkdtempSync(join(tmpdir(), "mozaic-ds9-back-"))
  readonly sandboxes = join(this.root, "sandboxes")
  readonly mac = join(this.root, "mac", "api")
  readonly out = join(this.root, "data", "brought-back")
  readonly result = join(this.root, "data", "result.json")
  readonly ds9 = join(this.root, "bin", "ds9")
  readonly workspace = join(this.sandboxes, BOX, "local", "home", "workspace")

  constructor() {
    mkdirSync(join(this.root, "bin"))
    mkdirSync(this.sandboxes)
    writeFileSync(
      this.ds9,
      `#!/bin/sh\nexport MOZAIC_DS9_FAKE_ROOT='${this.sandboxes}'\nexec node '${join(fakes, "ds9.mjs")}' "$@"\n`,
    )
    chmodSync(this.ds9, 0o755)
    mkdirSync(join(this.sandboxes, BOX, "local", "home"), { recursive: true })
  }

  bringBack(more: string[] = []): Result {
    rmSync(this.result, { force: true })
    const args = ["bring-back", "--box", BOX, "--side", "local", "--folder", this.mac, "--out", this.out]
    const ran = spawnSync("node", [carrier, ...args, "--result", this.result, "--ds9", this.ds9, ...more], {
      encoding: "utf8",
      env: quiet,
    })
    expect(ran.stderr).toBe("")
    return JSON.parse(readFileSync(this.result, "utf8"))
  }

  end(): void {
    rmSync(this.root, { recursive: true, force: true })
  }
}

function repoBox(place: Place): void {
  mkdirSync(place.mac, { recursive: true })
  git(place.mac, "init", "-q", "-b", "main")
  writeFileSync(join(place.mac, "README.md"), "api\n")
  git(place.mac, "add", "-A")
  git(place.mac, "commit", "-qm", "first")
  git(place.root, "clone", "-q", place.mac, place.workspace)
  writeFileSync(join(place.mac, "scratch.txt"), "mine, not committed\n")
}

const macState = (place: Place) => ({
  head: git(place.mac, "symbolic-ref", "HEAD"),
  sha: git(place.mac, "rev-parse", "HEAD"),
  status: git(place.mac, "status", "--porcelain"),
  scratch: readFileSync(join(place.mac, "scratch.txt"), "utf8"),
})

const inPlace = async (test: (place: Place) => Promise<void> | void): Promise<void> => {
  const place = new Place()
  try {
    await test(place)
  } finally {
    place.end()
  }
}

describe("bringing work back", () => {
  it("reads only its own flags", () => {
    const good = ["--box", BOX, "--side", "cloud", "--out", "/o", "--result", "/r"]
    expect(parseBringBack(good)?.folder).toBeNull()
    for (const bad of [
      ["--box", "../x", "--side", "local", "--out", "/o", "--result", "/r"],
      ["--box", BOX, "--side", "elsewhere", "--out", "/o", "--result", "/r"],
      ["--box", BOX, "--side", "local", "--out", "o", "--result", "/r"],
      [...good, "--folder", "relative"],
      [...good, "--force"],
    ])
      expect(parseBringBack(bad)).toBeNull()
    expect(parsePrepared(`noise\nready bundle 12 ${"a".repeat(64)}`)).toEqual({
      state: "ready",
      kind: "bundle",
      size: 12,
      sum: "a".repeat(64),
    })
    expect(parsePrepared("ready bundle 12 ../x")).toBeNull()
    expect(roomFor(10, 5, 1e12)).toMatch(/over Mozaic's/)
    expect(roomFor(10, 1e9, 100)).toMatch(/free some space/)
    expect(roomFor(10, 1e9, 1e12)).toBeNull()
    expect(branchNames(BOX).slice(0, 3)).toEqual([`ds9/${BOX}`, `ds9/${BOX}-2`, `ds9/${BOX}-3`])
  })

  it(
    "puts a repo sandbox's commits on ds9/<box>, and leaves the Mac's working tree and branch alone",
    { timeout: 60_000 },
    () =>
      inPlace((place) => {
        repoBox(place)
        writeFileSync(join(place.workspace, "feature.txt"), "from the agent\n")
        git(place.workspace, "add", "-A")
        git(place.workspace, "commit", "-qm", "agent work")
        writeFileSync(join(place.workspace, "README.md"), "api, edited and not committed\n")
        const before = macState(place)

        const first = place.bringBack(["--turns", "4"])
        expect(first).toMatchObject({ ok: true, kind: "branch", where: `ds9/${BOX}`, turns: 4 })
        expect(macState(place)).toEqual(before)
        expect(git(place.mac, "show", `ds9/${BOX}:feature.txt`)).toBe("from the agent")
        expect(git(place.mac, "show", `ds9/${BOX}:README.md`)).toBe("api, edited and not committed")
        expect(git(place.mac, "log", "-1", "--format=%s", `ds9/${BOX}`)).toBe(`ds9: work from ${BOX}`)
        expect(readdirSync(place.out)).toEqual([])

        expect(place.bringBack()).toMatchObject({ ok: true, kind: "branch", where: `ds9/${BOX}` })

        const theirs = git(place.mac, "rev-parse", `ds9/${BOX}`)
        const tree = git(place.mac, "rev-parse", "main^{tree}")
        const mine = git(place.mac, "commit-tree", tree, "-p", "main", "-m", "mine on that branch")
        git(place.mac, "update-ref", `refs/heads/ds9/${BOX}`, mine, theirs)
        writeFileSync(join(place.workspace, "more.txt"), "more\n")
        const second = place.bringBack()
        expect(second).toMatchObject({ ok: true, kind: "branch", where: `ds9/${BOX}-2` })
        expect(git(place.mac, "rev-parse", `ds9/${BOX}`)).toBe(mine)
        expect(git(place.mac, "show", `ds9/${BOX}-2:more.txt`)).toBe("more")
        expect(macState(place)).toEqual(before)

        git(place.mac, "stash", "-q", "-u")
        git(place.mac, "checkout", "-q", `ds9/${BOX}-2`)
        git(place.mac, "stash", "pop", "-q")
        const onIt = { sha: git(place.mac, "rev-parse", "HEAD"), status: git(place.mac, "status", "--porcelain") }
        writeFileSync(join(place.workspace, "third.txt"), "third\n")
        expect(place.bringBack()).toMatchObject({ ok: true, where: `ds9/${BOX}-3` })
        expect({ sha: git(place.mac, "rev-parse", "HEAD"), status: git(place.mac, "status", "--porcelain") }).toEqual(
          onIt,
        )
      }),
  )

  it("gives an upload sandbox's work as a patch that applies to a copy of the folder", { timeout: 60_000 }, () =>
    inPlace((place) => {
      mkdirSync(place.workspace, { recursive: true })
      writeFileSync(join(place.workspace, "index.js"), "console.log(1)\n")
      writeFileSync(join(place.workspace, "gone.txt"), "bye\n")
      git(place.workspace, "init", "-q")
      git(place.workspace, "add", "-A")
      git(place.workspace, "commit", "-qm", "ds9: as uploaded")
      git(place.workspace, "tag", "ds9-baseline")
      const original = join(place.root, "mac", "notes")
      cpSync(place.workspace, original, { recursive: true, filter: (from) => !from.includes(".git") })
      const untouched = readdirSync(original).sort()

      writeFileSync(join(place.workspace, "index.js"), "console.log(2)\n")
      rmSync(join(place.workspace, "gone.txt"))
      writeFileSync(join(place.workspace, "logo.bin"), Buffer.from([0, 1, 2, 255, 254]))

      const brought = place.bringBack()
      expect(brought).toMatchObject({ ok: true, kind: "patch" })
      expect(brought.where).toMatch(new RegExp(`^${place.out}/${BOX}-[0-9T]+Z?\\.patch$`))
      expect(readdirSync(original).sort()).toEqual(untouched)
      expect(readFileSync(join(original, "index.js"), "utf8")).toBe("console.log(1)\n")

      const copy = join(place.root, "copy")
      cpSync(original, copy, { recursive: true })
      execFileSync("git", ["apply", "--check", brought.where ?? ""], { cwd: copy, env: quiet })

      const again = place.bringBack()
      expect(again.where).not.toBe(brought.where)
      expect(readFileSync(brought.where ?? "", "utf8")).toBe(readFileSync(again.where ?? "", "utf8"))
    }),
  )

  it("refuses work over its size limit without writing anything", { timeout: 30_000 }, () =>
    inPlace((place) => {
      repoBox(place)
      writeFileSync(join(place.workspace, "big.txt"), "x".repeat(4096))
      const refused = place.bringBack(["--most", "100"])
      expect(refused.ok).toBe(false)
      expect(refused.said).toMatch(/over Mozaic's/)
      expect(existsSync(place.out) ? readdirSync(place.out) : []).toEqual([])
      expect(
        spawnSync("git", ["rev-parse", "-q", "--verify", `ds9/${BOX}`], { cwd: place.mac, env: quiet }).status,
      ).not.toBe(0)
    }),
  )
})
