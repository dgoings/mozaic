import { readFileSync } from "node:fs"
import { join } from "node:path"
import { parseArgs } from "node:util"
import { SANDBOX_HOME } from "./acp.ts"
import {
  failureLine,
  INSTALL_LIMIT,
  type Probe,
  parseProbe,
  pinsHash,
  pollScript,
  prepareScript,
  preparingLine,
  type RuntimeFiles,
  type Source,
  sandboxInstaller,
  sandboxRuntime,
  slowLine,
  stoppedLine,
  unsupportedLine,
} from "./runtime.ts"
import { cloudFlag, isSide, run, type Side, sideFlag } from "./sandbox.ts"

const LAST_POLL = 5_000
const STOPPED_GRACE = 20_000

export type Installed = { dir: string } | { retry: string } | { blocked: string }

export type Install = {
  box: string
  side: Side
  sbx: string
  ds9: string
  hash: string
  files: RuntimeFiles
  source: Source
  poll: number
  ending: () => boolean
  say: (preparing: string | null) => void
  log: (text: string) => void
}

const sleep = (ms: number): Promise<void> => new Promise((done) => setTimeout(done, ms))

async function probe(install: Install, script: string): Promise<Probe | string> {
  const { box, side, sbx } = install
  const ran = await run(sbx, [...cloudFlag(side), "exec", "-i", box, "sh", "-s"], script)
  if (ran.code !== 0) return `couldn't check Claude's adapter in ${box} (exit ${ran.code})`
  return parseProbe(ran.stdout) ?? `couldn't tell if Claude's adapter is in ${box}`
}

async function launch(install: Install, name: string): Promise<string | null> {
  const { box, side, ds9 } = install
  const args = ["exec", box, sideFlag(side), "--detach", "--json", "--", "sh", sandboxInstaller(name)]
  const started = await run(ds9, args)
  return started.code === 0 ? null : `couldn't start the install of Claude's adapter in ${box} (exit ${started.code})`
}

export async function ensureRuntime(install: Install): Promise<Installed> {
  const { box } = install
  const began = Date.now()
  let wait = install.poll
  try {
    let found = await probe(install, prepareScript(install.hash, install.files, install.source))
    for (;;) {
      if (install.ending()) return { retry: "ending" }
      if (typeof found === "string") return { retry: found }
      switch (found.state) {
        case "ready": {
          const dir = sandboxRuntime(found.name)
          if (found.older > 0)
            install.log(
              `${found.older} older runtime folder(s) remain in ${SANDBOX_HOME}/.mozaic/ds9/runtime of ${box}`,
            )
          return { dir }
        }
        case "failed":
          install.log(`installing Claude's adapter in ${box} failed: ${found.code}`)
          return { blocked: failureLine(box, found.code) }
        case "unsupported":
          return { blocked: unsupportedLine(box) }
        case "start": {
          install.say(preparingLine(box))
          install.log(`installing Node and Claude's adapter in ${box}`)
          const why = await launch(install, found.name)
          if (why) return { retry: why }
          break
        }
        case "installing":
          install.say(preparingLine(box))
          break
        case "stopped":
          if (Date.now() - began > STOPPED_GRACE) return { blocked: stoppedLine(box) }
          break
      }
      if (Date.now() - began > INSTALL_LIMIT) return { blocked: slowLine(box) }
      await sleep(wait)
      wait = Math.min(Math.max(wait * 1.5, install.poll), Math.max(LAST_POLL, install.poll))
      found = await probe(install, pollScript(install.hash))
    }
  } finally {
    install.say(null)
  }
}

const say = (value: Record<string, string>): void => {
  process.stdout.write(`${JSON.stringify(value)}\n`)
}

export async function installOnce(args: string[], here: string): Promise<number> {
  const { values } = parseArgs({
    args,
    options: {
      box: { type: "string" },
      side: { type: "string" },
      sbx: { type: "string", default: "sbx" },
      ds9: { type: "string", default: "ds9" },
    },
  })
  const side = values.side
  if (!values.box || !isSide(side)) {
    process.stderr.write("usage: carrier runtime --box <box> --side <local|cloud> --sbx <cmd> --ds9 <cmd>\n")
    return 64
  }
  const files: RuntimeFiles = {
    packageJson: readFileSync(join(here, "runtime", "package.json"), "utf8"),
    lockfile: readFileSync(join(here, "runtime", "package-lock.json"), "utf8"),
  }
  const installed = await ensureRuntime({
    box: values.box,
    side,
    sbx: values.sbx ?? "sbx",
    ds9: values.ds9 ?? "ds9",
    hash: pinsHash(files),
    files,
    source: {},
    poll: 1000,
    ending: () => false,
    say: () => {},
    log: (text) => process.stderr.write(`${text}\n`),
  })
  if ("dir" in installed) {
    say({ runtime: installed.dir })
    return 0
  }
  say({ error: "retry" in installed ? installed.retry : installed.blocked })
  return 1
}
