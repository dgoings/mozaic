import { spawn, spawnSync } from "node:child_process"
import { createHash } from "node:crypto"
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { homedir, tmpdir } from "node:os"
import { join } from "node:path"
import { fileURLToPath } from "node:url"
import { describe, expect, it } from "vitest"
import {
  ADAPTER_COMMAND,
  ADAPTER_PACKAGE,
  ADAPTER_VERSION,
  installerScript,
  parseProbe,
  pinsHash,
  prepareScript,
} from "../src/runtime.ts"
import { BOX, fakes, inWorld, until, type World } from "./world.ts"

const runtimeFolder = fileURLToPath(new URL("../runtime/", import.meta.url))
const files = {
  packageJson: readFileSync(join(runtimeFolder, "package.json"), "utf8"),
  lockfile: readFileSync(join(runtimeFolder, "package-lock.json"), "utf8"),
}
const arch = process.arch === "arm64" ? "arm64" : "x64"
const name = `${pinsHash(files)}-${arch}`
const entry = `node_modules/${ADAPTER_PACKAGE}/dist/index.js`

type Tarball = { url: string; sha256: string }

function tarball(world: World, npmSeconds = 0): Tarball {
  const made = mkdtempSync(join(tmpdir(), "mozaic-ds9-node-"))
  try {
    const top = join(made, "node-fake", "bin")
    mkdirSync(top, { recursive: true })
    writeFileSync(join(top, "node"), `#!/bin/sh\nexec '${process.execPath}' "$@"\n`, { mode: 0o755 })
    writeFileSync(
      join(top, "npm"),
      [
        "#!/bin/sh",
        'echo run >> "$HOME/npm-runs"',
        `sleep ${npmSeconds}`,
        `mkdir -p "node_modules/${ADAPTER_PACKAGE}/dist"`,
        `cp '${join(fakes, "adapter.mjs")}' "${entry}"`,
        "",
      ].join("\n"),
      { mode: 0o755 },
    )
    const file = join(world.root, "node-fake.tar.xz")
    const packed = spawnSync("tar", ["-cJf", file, "-C", made, "node-fake"], { encoding: "utf8" })
    expect(packed.status, packed.stderr).toBe(0)
    const sha256 = createHash("sha256").update(readFileSync(file)).digest("hex")
    return { url: `file://${file}`, sha256 }
  } finally {
    rmSync(made, { recursive: true, force: true })
  }
}

const runtimeArgs = (source: Tarball): string[] => [
  "--runtime",
  "--runtime-node-url",
  source.url,
  "--runtime-node-sha256",
  source.sha256,
  "--runtime-registry",
  source.url,
  "--runtime-poll",
  "100",
]

const folder = (world: World): string => join(world.home, ".mozaic", "ds9", "runtime")
const installed = (world: World): string => join(folder(world), name)
const npmRuns = (world: World): number => {
  const file = join(world.home, "npm-runs")
  return existsSync(file) ? readFileSync(file, "utf8").split("\n").filter(Boolean).length : 0
}
const statusFile = (world: World): string => join(world.state, "boxes", `${BOX}.status`)
const start = (world: World, terminal: string, source: Tarball) =>
  world.carrier(terminal, runtimeArgs(source), [], [ADAPTER_COMMAND])

describe.concurrent("the runtime a sandbox is given on first use", () => {
  it("pins the adapter version the lockfile locks, with an integrity hash for every package", () => {
    const lock = JSON.parse(files.lockfile) as {
      packages: Record<string, { version?: string; integrity?: string }>
    }
    const pinned = JSON.parse(files.packageJson) as { dependencies: Record<string, string> }
    expect(pinned.dependencies).toEqual({ [ADAPTER_PACKAGE]: ADAPTER_VERSION })
    expect(lock.packages[`node_modules/${ADAPTER_PACKAGE}`]?.version).toBe(ADAPTER_VERSION)
    const bare = Object.entries(lock.packages).filter(([path, entry]) => path && !entry.integrity)
    expect(bare.map(([path]) => path)).toEqual([])
  })

  it("sends nothing from this Mac to the sandbox and reads one fixed line back", () => {
    const hash = pinsHash(files)
    for (const script of [prepareScript(hash, files), installerScript(hash, files)]) {
      expect(script).not.toContain(homedir())
      expect(script).not.toContain(process.env.USER ?? "\0")
      expect(script).toContain("--ignore-scripts")
    }
    expect(parseProbe(`noise from a login shell\nready ${name} 2\n`)).toEqual({ state: "ready", name, older: 2 })
    expect(parseProbe("ready ../../etc 0")).toBeNull()
    expect(parseProbe("failed rm -rf /")).toBeNull()
  })

  it("installs once, says it is preparing, then runs; a second session installs nothing", { timeout: 40_000 }, () =>
    inWorld(async (world) => {
      const node = tarball(world, 1)
      const first = start(world, "terminal-first", node)
      const asked = first.initialize()
      await until("the preparing line", () => existsSync(statusFile(world)))
      expect(JSON.parse(readFileSync(statusFile(world), "utf8"))).toEqual({
        preparing: `Installing Node and Claude's adapter in ${BOX}`,
      })
      expect((await asked).result?.protocolVersion).toBeDefined()
      await until("the preparing line to go", () => !existsSync(statusFile(world)))
      expect(existsSync(join(installed(world), "ok"))).toBe(true)
      expect(readdirSync(folder(world))).toEqual([name])
      expect(npmRuns(world)).toBe(1)
      const holder = readFileSync(join(world.home, ".mozaic", "ds9", "logs", `${logKey("terminal-first")}.log`), "utf8")
      expect(holder).toContain("started the adapter")

      const second = start(world, "terminal-second", node)
      expect((await second.initialize()).result?.protocolVersion).toBeDefined()
      expect(npmRuns(world)).toBe(1)
      expect(world.carrierLog("terminal-second")).not.toContain("installing Node")
      expect(existsSync(statusFile(world))).toBe(false)
    }),
  )

  it("installs once even when two carriers start together", { timeout: 40_000 }, () =>
    inWorld(async (world) => {
      const node = tarball(world, 1)
      const both = [start(world, "terminal-a", node), start(world, "terminal-b", node)]
      const answers = await Promise.all(both.map((carrier) => carrier.initialize()))
      for (const answer of answers) expect(answer.result?.protocolVersion).toBeDefined()
      expect(npmRuns(world)).toBe(1)
      expect(existsSync(join(installed(world), "ok"))).toBe(true)
      expect(existsSync(join(world.home, ".mozaic", "ds9", "install.lock"))).toBe(false)
    }),
  )

  it("lets only one of two installers that start at the same moment run", { timeout: 40_000 }, () =>
    inWorld(async (world) => {
      const node = tarball(world, 1)
      const script = join(world.root, "install.sh")
      writeFileSync(
        script,
        installerScript(pinsHash(files), files, { nodeUrl: node.url, nodeSha256: node.sha256, registry: node.url }),
      )
      const env = { PATH: process.env.PATH ?? "/usr/bin:/bin", HOME: world.home }
      const ends = [0, 1].map(
        () =>
          new Promise<number | null>((done) => {
            spawn("sh", [script], { env, stdio: "ignore" }).on("exit", done)
          }),
      )
      expect(await Promise.all(ends)).toEqual([0, 0])
      expect(npmRuns(world)).toBe(1)
      expect(existsSync(join(installed(world), "ok"))).toBe(true)
      expect(existsSync(join(world.home, ".mozaic", "ds9", "install.lock"))).toBe(false)
    }),
  )

  it("stops on a wrong digest, leaves nothing that looks installed and does not try again", { timeout: 30_000 }, () =>
    inWorld(async (world) => {
      const node = tarball(world)
      const carrier = start(world, "terminal-digest", { ...node, sha256: "0".repeat(64) })
      const answer = await carrier.initialize()
      expect(answer.error?.message).toBe(
        `The Node download for ${BOX} didn't match its checksum, so nothing was installed. Retry.`,
      )
      expect(await carrier.exited).toBe(75)
      expect(existsSync(join(installed(world), "ok"))).toBe(false)
      expect(existsSync(installed(world))).toBe(false)
      expect(existsSync(`${installed(world)}.tmp`)).toBe(false)
      expect(npmRuns(world)).toBe(0)
      expect(existsSync(join(world.home, ".mozaic", "ds9", "install.lock"))).toBe(false)
      expect(existsSync(statusFile(world))).toBe(false)
      expect(world.carrierLog("terminal-digest").match(/installing Node/g)?.length).toBe(1)
    }),
  )

  it("names the host and the command to run when the sandbox can't reach it", { timeout: 30_000 }, () =>
    inWorld(async (world) => {
      const carrier = start(world, "terminal-restricted", {
        url: `file://${join(world.root, "nowhere.tar.xz")}`,
        sha256: "0".repeat(64),
      })
      const answer = await carrier.initialize()
      expect(answer.error?.message).toBe(
        `${BOX} can't reach nodejs.org to install Claude's adapter. Allow it with ds9 net allow, then Retry.`,
      )
      expect(existsSync(join(installed(world), "ok"))).toBe(false)
    }),
  )

  it("redoes a half install that has no ok marker", { timeout: 40_000 }, () =>
    inWorld(async (world) => {
      mkdirSync(join(installed(world), "node_modules"), { recursive: true })
      mkdirSync(`${installed(world)}.tmp`, { recursive: true })
      writeFileSync(join(`${installed(world)}.tmp`, "junk"), "half")
      const node = tarball(world)
      const carrier = start(world, "terminal-half", node)
      expect((await carrier.initialize()).result?.protocolVersion).toBeDefined()
      expect(npmRuns(world)).toBe(1)
      expect(existsSync(join(installed(world), "ok"))).toBe(true)
      expect(existsSync(join(installed(world), "junk"))).toBe(false)
      expect(existsSync(`${installed(world)}.tmp`)).toBe(false)
    }),
  )

  it("installs nothing in a box that already has its ok marker", { timeout: 30_000 }, () =>
    inWorld(async (world) => {
      const dir = installed(world)
      mkdirSync(join(dir, "node", "bin"), { recursive: true })
      mkdirSync(join(dir, "node_modules", ADAPTER_PACKAGE, "dist"), { recursive: true })
      writeFileSync(join(dir, "node", "bin", "node"), `#!/bin/sh\nexec '${process.execPath}' "$@"\n`, { mode: 0o755 })
      writeFileSync(join(dir, entry), readFileSync(join(fakes, "adapter.mjs")))
      writeFileSync(join(dir, "ok"), "")
      const carrier = start(world, "terminal-ready", {
        url: `file://${join(world.root, "nowhere.tar.xz")}`,
        sha256: "0".repeat(64),
      })
      expect((await carrier.initialize()).result?.protocolVersion).toBeDefined()
      expect(npmRuns(world)).toBe(0)
      expect(world.carrierLog("terminal-ready")).not.toContain("installing Node")
      expect(existsSync(`${dir}.failed`)).toBe(false)
    }),
  )
})

function logKey(terminal: string): string {
  return createHash("sha256").update(terminal).digest("hex").slice(0, 16)
}
