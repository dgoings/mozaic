export const AGENT = "agent"
export const DEBOUNCE_MS = 30_000
export const POLL_MS = 3_000
export const ASK_MS = 10_000

export type Steps = {
  readonly install: boolean
  readonly fetchAgent: boolean
  readonly rust: boolean
  readonly window: boolean
}

export type Changes = {
  readonly extensions: readonly string[]
  readonly daemon: boolean
  readonly window: boolean
}

export type Split = {
  readonly now: Changes
  readonly held: Changes
}

export type Asked = {
  readonly exit: number | null
  readonly output: string
}

export type Outcome = "quiet" | "forced" | "superseded"

export type Merged = {
  readonly commit: string
  readonly title: string
  readonly decision: string | null
}

const RUST_PATHS = [
  /^crates\//,
  /^extensions\//,
  /^fixtures\//,
  /^templates\//,
  /^wit\//,
  /^\.cargo\//,
  /^Cargo\.(toml|lock)$/,
  /^rust-toolchain\.toml$/,
  /^scripts\/build-wasm$/,
]

const WINDOW_PATHS = [/^app\//, /^packages\//, /^package\.json$/, /^bun\.lock$/, /^bunfig\.toml$/]

const INSTALL_PATHS = [/^package\.json$/, /^bun\.lock$/, /^app\/package\.json$/, /^packages\/[^/]+\/package\.json$/]

const FETCH_PATHS = [/^scripts\/fetch-agent$/]

const touches = (paths: readonly string[], patterns: readonly RegExp[]) =>
  paths.some((path) => patterns.some((pattern) => pattern.test(path)))

export const stepsFor = (changed: readonly string[] | null): Steps =>
  changed === null
    ? { install: true, fetchAgent: true, rust: true, window: true }
    : {
        install: touches(changed, INSTALL_PATHS),
        fetchAgent: touches(changed, FETCH_PATHS),
        rust: touches(changed, RUST_PATHS),
        window: touches(changed, WINDOW_PATHS) || touches(changed, RUST_PATHS),
      }

export const needsAnyBuild = (steps: Steps) => steps.install || steps.fetchAgent || steps.rust || steps.window

export type Reactor = {
  readonly wasm: string | null
  readonly wit: string
}

const REACTOR_INTERFACES = ["requests", "reacts", "logs"]

const squash = (text: string) => text.replace(/\s+/g, " ").trim()

const interfaceBody = (wit: string, name: string) => {
  const opening = new RegExp(`(^|\\s)interface\\s+${name}\\s*\\{`).exec(wit)
  if (!opening) return ""
  const from = opening.index + opening[0].length
  let depth = 1
  for (let at = from; at < wit.length; at++) {
    if (wit[at] === "{") depth += 1
    if (wit[at] === "}") depth -= 1
    if (depth === 0) return squash(wit.slice(from, at))
  }
  return squash(wit.slice(from))
}

export const reactorSignature = (wit: string) => {
  const bare = wit.replace(/\/\/[^\n]*/g, "")
  const version = /package\s+[^;]+;/.exec(bare)?.[0] ?? ""
  return [squash(version), ...REACTOR_INTERFACES.map((name) => `${name} { ${interfaceBody(bare, name)} }`)].join("\n")
}

export const reactorRestarts = (staged: Reactor, installed: Reactor | null) => {
  if (staged.wasm === null && installed?.wasm == null) return false
  if (installed === null) return true
  return staged.wasm !== installed.wasm || reactorSignature(staged.wit) !== reactorSignature(installed.wit)
}

export const splitByRestart = (changes: Changes, reactorsRestarting: readonly string[]): Split => {
  const restartsClaudes = changes.daemon || (changes.extensions.includes(AGENT) && reactorsRestarting.includes(AGENT))
  if (!restartsClaudes) return { now: changes, held: { extensions: [], daemon: false, window: false } }
  return {
    now: { extensions: changes.extensions.filter((name) => name !== AGENT), daemon: false, window: false },
    held: {
      extensions: changes.extensions.filter((name) => name === AGENT),
      daemon: changes.daemon,
      window: changes.window,
    },
  }
}

export const isEmpty = (changes: Changes) => changes.extensions.length === 0 && !changes.daemon && !changes.window

export const daemonNeedsRestart = (running: {
  readonly recorded: string | null
  readonly built: string
  readonly binaryAt: number | null
  readonly startedAt: number | null
}) => {
  if (running.recorded !== null) return running.recorded !== running.built
  return running.binaryAt !== null && running.startedAt !== null && running.binaryAt > running.startedAt
}

export const isQuiet = (exit: number | null) => exit === 0

export const describeChanges = (changes: Changes) => [
  ...changes.extensions.map((name) => `extension ${name}`),
  ...(changes.daemon ? ["the daemon"] : []),
  ...(changes.window ? ["the window"] : []),
]

export const mergedFrom = (commit: string, subject: string): Merged => {
  const titled = /^(.*?) \((D\d+)\b/.exec(subject)
  return { commit, title: titled?.[1] ?? subject, decision: titled?.[2] ?? null }
}

export const readyToDeploy = (input: {
  readonly head: string
  readonly settled: string | null
  readonly seen: string | null
  readonly seenAt: number
  readonly now: number
  readonly debounce: number
}) => input.head !== input.settled && input.head === input.seen && input.now - input.seenAt >= input.debounce

export type Waiting = {
  readonly ask: () => Promise<Asked>
  readonly forced: () => boolean | Promise<boolean>
  readonly superseded: () => boolean
  readonly sleep: (ms: number) => Promise<void>
  readonly say: (line: string) => void
  readonly reason?: (why: string) => void
}

export const waitUntilQuiet = async (waiting: Waiting): Promise<Outcome> => {
  let said = ""
  for (;;) {
    if (await waiting.forced()) return "forced"
    if (waiting.superseded()) return "superseded"
    const asked = await waiting.ask()
    if (isQuiet(asked.exit)) return "quiet"
    const why = asked.output.trim() || `mozaic claudes exited ${asked.exit}`
    if (why !== said) {
      said = why
      waiting.reason?.(why)
      waiting.say(`waiting for Claude to be quiet:\n${why}`)
    }
    await waiting.sleep(ASK_MS)
  }
}

export const stillShipped = (staged: readonly string[], hasSource: (name: string) => boolean) =>
  staged.filter(hasSource)

export const BUILD_NICENESS = 10

export const HEAVY = new URL("./heavy", import.meta.url).pathname

export const niced = (command: string, args: readonly string[]): [string, string[]] => [
  HEAVY,
  ["nice", "-n", String(BUILD_NICENESS), command, ...args],
]
