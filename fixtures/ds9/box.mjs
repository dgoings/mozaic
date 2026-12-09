import { spawn } from "node:child_process"
import { appendFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import path from "node:path"

export const root = () => {
  const found = process.env.MOZAIC_DS9_FAKE_ROOT
  if (!found) {
    process.stderr.write("fake: MOZAIC_DS9_FAKE_ROOT isn't set\n")
    process.exit(2)
  }
  return found
}

export const sideOf = (args) => (args.includes("--cloud") ? "cloud" : "local")
export const boxDir = (box) => path.join(root(), box)
export const sideDir = (box, side) => path.join(boxDir(box), side)
export const homeOf = (box, side) => path.join(sideDir(box, side), "home")
export const exists = (box, side) => existsSync(homeOf(box, side))
export const stopped = (box, side) => existsSync(path.join(sideDir(box, side), "stopped"))

export const mapped = (argv, home) => argv.map((arg) => arg.replace(/^\/home\/agent(?=\/|$)/, home))

export function start(box, side, argv, options) {
  const home = homeOf(box, side)
  const workspace = path.join(home, "workspace")
  mkdirSync(workspace, { recursive: true })
  const [command, ...args] = mapped(argv, home)
  const child = spawn(command, args, { cwd: workspace, env: { PATH: process.env.PATH, HOME: home }, ...options })
  if (child.pid) appendFileSync(path.join(sideDir(box, side), "pids"), `${child.pid}\n`)
  return child
}

export function pids(box, side) {
  try {
    return readFileSync(path.join(sideDir(box, side), "pids"), "utf8").split("\n").filter(Boolean).map(Number)
  } catch {
    return []
  }
}

export function kill(pid) {
  for (const target of [-pid, pid]) {
    try {
      process.kill(target, "SIGKILL")
    } catch {}
  }
}

export function stop(box, side) {
  for (const pid of pids(box, side)) kill(pid)
  rmSync(path.join(sideDir(box, side), "pids"), { force: true })
  rmSync(path.join(homeOf(box, side), ".mozaic", "ds9", "sessions"), { recursive: true, force: true })
  writeFileSync(path.join(sideDir(box, side), "stopped"), "")
}

const said = (box, side, what) => {
  try {
    return readFileSync(path.join(sideDir(box, side), what), "utf8").trim()
  } catch {
    return undefined
  }
}

export function boxes() {
  const rows = []
  for (const name of readdirSync(root())) {
    for (const side of ["local", "cloud"]) {
      if (exists(name, side))
        rows.push({
          name,
          where: side,
          id: name,
          status: stopped(name, side) ? "stopped" : "running",
          network: said(name, side, "network") ?? "open",
          agent: said(name, side, "agent") ?? "claude",
          ...(side === "cloud" && said(name, side, "expires") ? { expiresAt: said(name, side, "expires") } : {}),
        })
    }
  }
  return rows
}

export function control(box) {
  const file = path.join(boxDir(box), "control")
  try {
    const order = readFileSync(file, "utf8").trim()
    rmSync(file, { force: true })
    return order
  } catch {
    return ""
  }
}
