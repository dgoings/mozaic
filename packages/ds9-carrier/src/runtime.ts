import { createHash } from "node:crypto"
import { SANDBOX_HOME } from "./acp.ts"

export const NODE_VERSION = "24.23.0"
export const NODE_SHA256 = {
  arm64: "2887a787e600588c0bac69748f8544b5627aff1e6957634225e6f59940297d7b",
  x64: "2fc22187ff0f84142061112bb34fa8e1f5161172f0735b8aa98ba45917fa2369",
} as const
export const ADAPTER_PACKAGE = "@agentclientprotocol/claude-agent-acp"
export const ADAPTER_VERSION = "0.115.0"
export const ADAPTER_COMMAND = "claude-agent-acp"
export const NODE_HOST = "nodejs.org"
export const REGISTRY_HOST = "registry.npmjs.org"
export const LOCK_BREAK_SECONDS = 600
export const INSTALL_LIMIT = 11 * 60_000

export type Arch = keyof typeof NODE_SHA256
export type RuntimeFiles = { packageJson: string; lockfile: string }
export type Source = { nodeUrl?: string; nodeSha256?: string; registry?: string }

export const FAILURES = ["reach-nodejs.org", "reach-registry.npmjs.org", "digest", "unpack", "npm", "timeout"] as const
export type Failure = (typeof FAILURES)[number]

export type Probe =
  | { state: "ready"; name: string; older: number }
  | { state: "start"; name: string }
  | { state: "installing" }
  | { state: "failed"; code: Failure }
  | { state: "stopped" }
  | { state: "unsupported" }

const NAME = /^[0-9a-f]{16}-(arm64|x64)$/
const isFailure = (value: string): value is Failure => (FAILURES as readonly string[]).includes(value)

export const nodeUrl = (arch: Arch): string =>
  `https://${NODE_HOST}/dist/v${NODE_VERSION}/node-v${NODE_VERSION}-linux-${arch}.tar.xz`

export function pinsHash(files: RuntimeFiles): string {
  return createHash("sha256")
    .update(
      [
        NODE_VERSION,
        NODE_SHA256.arm64,
        NODE_SHA256.x64,
        ADAPTER_PACKAGE,
        ADAPTER_VERSION,
        files.packageJson,
        files.lockfile,
      ].join("\0"),
    )
    .digest("hex")
    .slice(0, 16)
}

export const runtimeDir = (home: string, name: string): string => `${home}/.mozaic/ds9/runtime/${name}`
export const installerIn = (home: string, name: string): string => `${home}/.mozaic/ds9/install/${name}.sh`
export const sandboxRuntime = (name: string): string => runtimeDir(SANDBOX_HOME, name)
export const sandboxInstaller = (name: string): string => installerIn(SANDBOX_HOME, name)

export const adapterArgv = (dir: string, rest: string[]): string[] => [
  `${dir}/node/bin/node`,
  `${dir}/node_modules/${ADAPTER_PACKAGE}/dist/index.js`,
  ...rest,
]

export const preparingLine = (box: string): string => `Installing Node and Claude's adapter in ${box}`

const reaching = (box: string, host: string): string =>
  `${box} can't reach ${host} to install Claude's adapter. Allow it with ds9 net allow, then Retry.`

export function failureLine(box: string, code: Failure): string {
  switch (code) {
    case "reach-nodejs.org":
      return reaching(box, NODE_HOST)
    case "reach-registry.npmjs.org":
      return reaching(box, REGISTRY_HOST)
    case "digest":
      return `The Node download for ${box} didn't match its checksum, so nothing was installed. Retry.`
    case "unpack":
      return `Node couldn't be unpacked in ${box}, so Claude's adapter wasn't installed. Retry.`
    case "npm":
      return `npm couldn't install Claude's adapter in ${box}. Retry.`
    case "timeout":
      return `Installing Claude's adapter in ${box} took too long and was stopped. Retry.`
  }
}

export const stoppedLine = (box: string): string =>
  `Installing Claude's adapter in ${box} stopped before it finished. Retry.`

export const slowLine = (box: string): string =>
  `Installing Claude's adapter in ${box} is taking too long. Retry to keep waiting.`

export const unsupportedLine = (box: string): string =>
  `${box} isn't an arm64 or x64 Linux sandbox, so Claude's adapter can't be installed there.`

export function parseProbe(stdout: string): Probe | null {
  const last = stdout
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean)
    .pop()
  if (!last) return null
  const [word, first = "", second = ""] = last.split(" ")
  if (word === "installing" && !first) return { state: "installing" }
  if (word === "stopped" && !first) return { state: "stopped" }
  if (word === "unsupported" && !first) return { state: "unsupported" }
  if (word === "start" && NAME.test(first) && !second) return { state: "start", name: first }
  if (word === "failed" && isFailure(first) && !second) return { state: "failed", code: first }
  if (word === "ready" && NAME.test(first) && /^[0-9]{1,4}$/.test(second))
    return { state: "ready", name: first, older: Number(second) }
  return null
}

const quoted = (value: string): string => {
  if (/['\n\\]/.test(value)) throw new Error("a runtime source can't hold a quote or a newline")
  return `'${value}'`
}

function header(hash: string): string {
  return [
    'base="$HOME/.mozaic/ds9"',
    'case "$(uname -m)" in',
    "  aarch64|arm64) arch=arm64 ;;",
    "  x86_64|amd64) arch=x64 ;;",
    "  *) echo unsupported; exit 0 ;;",
    "esac",
    `name="${hash}-$arch"`,
    'runtime="$base/runtime"',
    'lock="$base/install.lock"',
    "fresh() {",
    '  at=$(cat "$lock/at" 2>/dev/null)',
    "  case \"$at\" in '') return 0 ;; *[!0-9]*) return 1 ;; esac",
    `  [ $(($(date +%s) - at)) -le ${LOCK_BREAK_SECONDS} ]`,
    "}",
  ].join("\n")
}

const readyCheck = [
  'if [ -f "$runtime/$name/ok" ]; then',
  "  older=0",
  '  for d in "$runtime"/*; do',
  '    if [ -f "$d/ok" ] && [ "$d" != "$runtime/$name" ]; then older=$((older + 1)); fi',
  "  done",
  '  echo "ready $name $older"',
  "  exit 0",
  "fi",
].join("\n")

export function pollScript(hash: string): string {
  return [
    header(hash),
    readyCheck,
    'if [ -f "$runtime/$name.failed" ]; then',
    '  echo "failed $(head -n 1 "$runtime/$name.failed")"',
    "  exit 0",
    "fi",
    'if [ -d "$lock" ] && fresh; then echo installing; else echo stopped; fi',
    "",
  ].join("\n")
}

function table(source: Source): string {
  if (source.nodeUrl && source.nodeSha256) {
    const both = `url=${quoted(source.nodeUrl)}; sum=${quoted(source.nodeSha256)}`
    return ['case "$arch" in', `  arm64) ${both} ;;`, `  x64) ${both} ;;`, "esac"].join("\n")
  }
  const each = (arch: Arch): string => `url=${quoted(nodeUrl(arch))}; sum=${quoted(NODE_SHA256[arch])}`
  return ['case "$arch" in', `  arm64) ${each("arm64")} ;;`, `  x64) ${each("x64")} ;;`, "esac"].join("\n")
}

function written(file: string, text: string, marker: string): string {
  const body = text.endsWith("\n") ? text : `${text}\n`
  return `cat > "$tmp/${file}" <<'${marker}'\n${body}${marker}`
}

export function installerScript(hash: string, files: RuntimeFiles, source: Source = {}): string {
  const registry = quoted(source.registry ?? `https://${REGISTRY_HOST}/`)
  return [
    header(hash),
    'mkdir -p "$runtime" || exit 1',
    'if [ -f "$runtime/$name/ok" ]; then exit 0; fi',
    'if ! mkdir "$lock" 2>/dev/null; then',
    '  if [ -d "$lock" ] && fresh; then exit 0; fi',
    '  rm -rf "$lock"',
    '  mkdir "$lock" 2>/dev/null || exit 0',
    "fi",
    'date +%s > "$lock/at"',
    'tmp="$runtime/$name.tmp"',
    'trap \'rm -rf "$lock" "$tmp"\' EXIT',
    "trap 'exit 1' HUP INT TERM",
    "fail() {",
    '  printf \'%s\\n\' "$1" > "$runtime/$name.failed.part" && mv "$runtime/$name.failed.part" "$runtime/$name.failed"',
    "  exit 1",
    "}",
    'rm -rf "$tmp" "$runtime/$name.failed" "$runtime/$name.failed.part"',
    'if [ -f "$runtime/$name/ok" ]; then exit 0; fi',
    'mkdir "$tmp" "$tmp/node" "$tmp/cache" || fail unpack',
    table(source),
    "get() {",
    '  date +%s > "$lock/at"',
    "  if command -v curl >/dev/null 2>&1; then",
    '    curl -fsSL --max-time 240 -o "$2" "$1" >/dev/null 2>&1',
    "  else",
    '    wget -q -T 240 -O "$2" "$1" >/dev/null 2>&1',
    "  fi",
    "}",
    'get "$url" "$tmp/node.tar.xz" || fail reach-nodejs.org',
    "if command -v sha256sum >/dev/null 2>&1; then",
    '  printf \'%s  %s\\n\' "$sum" "$tmp/node.tar.xz" | sha256sum -c - >/dev/null 2>&1 || fail digest',
    "else",
    '  printf \'%s  %s\\n\' "$sum" "$tmp/node.tar.xz" | shasum -a 256 -c - >/dev/null 2>&1 || fail digest',
    "fi",
    'tar -xJf "$tmp/node.tar.xz" -C "$tmp/node" --strip-components=1 >/dev/null 2>&1 || fail unpack',
    'rm -f "$tmp/node.tar.xz"',
    written("package.json", files.packageJson, `MOZAIC_DS9_${hash}_PACKAGE_EOF`),
    written("package-lock.json", files.lockfile, `MOZAIC_DS9_${hash}_LOCK_EOF`),
    'cd "$tmp" || fail unpack',
    'PATH="$tmp/node/bin:$PATH"',
    'npm_config_cache="$tmp/cache"',
    "export PATH npm_config_cache",
    "limit=",
    "if command -v timeout >/dev/null 2>&1; then limit='timeout 480'; fi",
    'date +%s > "$lock/at"',
    "$limit npm ci --ignore-scripts --no-audit --no-fund >/dev/null 2>&1",
    "code=$?",
    'if [ "$code" -ne 0 ]; then',
    '  if [ "$code" -eq 124 ]; then fail timeout; fi',
    `  get ${registry} "$tmp/ping" || fail reach-registry.npmjs.org`,
    "  fail npm",
    "fi",
    'rm -rf "$tmp/cache" "$tmp/ping"',
    `[ -f "$tmp/node_modules/${ADAPTER_PACKAGE}/dist/index.js" ] || fail npm`,
    'rm -rf "$runtime/$name"',
    'mv "$tmp" "$runtime/$name" || fail unpack',
    'touch "$runtime/$name/ok"',
    "",
  ].join("\n")
}

export function prepareScript(hash: string, files: RuntimeFiles, source: Source = {}): string {
  const marker = `MOZAIC_DS9_${hash}_INSTALL_EOF`
  const installer = installerScript(hash, files, source)
  return [
    header(hash),
    readyCheck,
    'if [ -d "$lock" ] && fresh; then echo installing; exit 0; fi',
    'rm -f "$runtime/$name.failed"',
    'mkdir -p "$base/install" || exit 1',
    `cat > "$base/install/$name.sh.part" <<'${marker}'`,
    installer.endsWith("\n") ? installer.slice(0, -1) : installer,
    marker,
    'mv "$base/install/$name.sh.part" "$base/install/$name.sh" || exit 1',
    'echo "start $name"',
    "",
  ].join("\n")
}
