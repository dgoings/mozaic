import { execFileSync } from "node:child_process"
import fs from "node:fs"
import http from "node:http"
import type { AddressInfo } from "node:net"
import os from "node:os"
import path from "node:path"
import { _electron as electron, expect, type Locator, type Page } from "@playwright/test"
import { listProcesses, TEST_WINDOW } from "../src/main/testWindow.ts"

export const REPO = path.resolve(import.meta.dirname, "../..")
const APP = path.join(REPO, "app")
export const ELECTRON = path.join(REPO, "node_modules/electron/dist/Electron.app/Contents/MacOS/Electron")
const BUILT = path.resolve(REPO, process.env.MOZAIC_BUILT ?? "target/e2e")
const AGENT = path.join(REPO, "target/agent")
export const MOZAIC = path.join(REPO, "target/debug/mozaic")
const PULL_REQUEST = "https://github.com/autumn-air/mozaic/pull/7"

const which = (program: string) => execFileSync("/usr/bin/which", [program], { encoding: "utf8" }).trim()

const script = (file: string, body: string) => fs.writeFileSync(file, `#!/bin/sh\n${body}\n`, { mode: 0o755 })

const fakeNpm = (bin: string, log: string) =>
  script(
    path.join(bin, "npm"),
    `echo "$*" >> '${log}'
case "$1 $2" in
  "view @agentclientprotocol/"*) echo '[{"version":"0.94.0","dependencies.@anthropic-ai/claude-agent-sdk":"0.3.303"},{"version":"0.101.1","dependencies.@anthropic-ai/claude-agent-sdk":"0.3.319"}]' ;;
  "view @anthropic-ai/"*) echo '[{"version":"0.3.303","claudeCodeVersion":"2.1.303"},{"version":"0.3.319","claudeCodeVersion":"2.1.319"}]' ;;
  install*)
    while [ "$#" -gt 0 ]; do [ "$1" = --prefix ] && prefix=$2; shift; done
    cp -Rc '${path.join(AGENT, "adapter-0.94.0/node_modules")}' "$prefix/node_modules" ;;
esac`,
  )

const fakeGh = (bin: string, log: string) =>
  script(
    path.join(bin, "gh"),
    `printf '%s\\n' "$*" >> '${log}'
case "$1 $2" in
  "pr create") echo '${PULL_REQUEST}' ;;
  "pr view") echo '{"url":"${PULL_REQUEST}","title":"Offered","state":"OPEN","isDraft":false,"reviewDecision":""}' ;;
  "issue create") echo 'https://github.com/autumn-air/mozaic/issues/42' ;;
  "repo view") echo '{"viewerPermission":"WRITE"}' ;;
  *) exit 1 ;;
esac`,
  )

export type Profile = {
  readonly root: string
  readonly config: string
  readonly env: Readonly<Record<string, string>>
  readonly gh: () => string
}

export type Options = { readonly api?: string; readonly sdk?: string; readonly upstream?: string }

const inherited = () =>
  Object.fromEntries(
    Object.entries(process.env).filter(
      (entry): entry is [string, string] =>
        entry[1] !== undefined && !/^(MOZAIC_|CLAUDE|ANTHROPIC_|ELECTRON_)/.test(entry[0]),
    ),
  )

export const profile = (name: string, { api, sdk, upstream }: Options = {}): Profile => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), `mz-${name}-`))
  const [home, data, config, cache, bin] = ["home", "data", "home/.config/mozaic", "cache", "bin"].map((dir) => {
    const made = path.join(root, dir)
    fs.mkdirSync(made, { recursive: true })
    return made
  }) as [string, string, string, string, string]
  const compiled = path.join(BUILT, "compiled")
  fs.mkdirSync(compiled, { recursive: true })
  fs.symlinkSync(compiled, path.join(cache, "folds"))
  fs.symlinkSync(path.join(AGENT, "claude-2.1.308/claude"), path.join(bin, "claude"))
  fs.symlinkSync(which("node"), path.join(bin, "node"))
  fakeNpm(bin, path.join(root, "npm.log"))
  fakeGh(bin, path.join(root, "gh.log"))
  const claude = api
    ? [
        `export CLAUDE_CONFIG_DIR='${path.join(home, ".claude-test")}'`,
        "export ANTHROPIC_API_KEY=sk-ant-test-fake",
        `export ANTHROPIC_BASE_URL='${api}'`,
        "export DISABLE_AUTOUPDATER=1 DISABLE_TELEMETRY=1 DISABLE_ERROR_REPORTING=1",
        "export CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1",
      ]
    : []
  fs.writeFileSync(path.join(home, ".zprofile"), [`export PATH='${bin}':"$PATH"`, ...claude, ""].join("\n"))
  fs.writeFileSync(path.join(home, ".gitconfig"), "[user]\n\tname = Mozaic E2E\n\temail = e2e@localhost\n")
  if (upstream)
    fs.writeFileSync(path.join(config, "settings.toml"), `[extensions."mozaic:devtools"]\nupstream = "${upstream}"\n`)
  const claudeConfig = path.join(home, ".claude-test")
  fs.mkdirSync(claudeConfig, { recursive: true })
  fs.writeFileSync(
    path.join(claudeConfig, "settings.json"),
    JSON.stringify({ permissions: { defaultMode: "default" } }),
  )
  const real = os.homedir()
  const env: Record<string, string> = {
    ...inherited(),
    HOME: home,
    PATH: `${bin}:${path.dirname(MOZAIC)}:${process.env.PATH ?? "/usr/bin:/bin"}`,
    RUSTUP_HOME: process.env.RUSTUP_HOME ?? path.join(real, ".rustup"),
    CARGO_HOME: process.env.CARGO_HOME ?? path.join(real, ".cargo"),
    MOZAIC_DATA_DIR: data,
    MOZAIC_CONFIG_DIR: config,
    MOZAIC_CACHE_DIR: cache,
    MOZAIC_BUILTINS: path.join(BUILT, "extensions"),
    [TEST_WINDOW]: "1",
    ...(process.env.MOZAIC_DAEMON ? { MOZAIC_DAEMON: process.env.MOZAIC_DAEMON } : {}),
    ...(sdk ? { MOZAIC_SDK: sdk } : {}),
  }
  const gh = () => {
    try {
      return fs.readFileSync(path.join(root, "gh.log"), "utf8")
    } catch {
      return ""
    }
  }
  return { root, config, env, gh }
}

const startedFor = (root: string) =>
  listProcesses()
    .filter(({ pid, command }) => command.includes(root) && pid !== process.pid)
    .map(({ pid }) => pid)

export const removed = (profile: Profile) => {
  try {
    execFileSync(MOZAIC, ["stop"], { env: profile.env, stdio: "ignore", timeout: 15_000 })
  } catch {}
  for (const pid of startedFor(profile.root)) {
    try {
      process.kill(pid, "SIGKILL")
    } catch {}
  }
  try {
    fs.rmSync(profile.root, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 })
  } catch (error) {
    console.warn(`couldn't remove ${profile.root}: ${error}`)
  }
}

const ready = async (page: Page) => {
  await expect(page.getByRole("button", { name: "Extensions", exact: true })).toBeVisible({ timeout: 60_000 })
  const welcome = page.locator('[data-panel="app:welcome"]')
  await expect(welcome).toBeVisible({ timeout: 60_000 })
  await welcome.getByRole("button", { name: /^Close/ }).click()
  await expect(welcome).toBeHidden()
}

export const inWindow = async <A>(profile: Profile, use: (page: Page) => Promise<A>): Promise<A> => {
  const app = await electron.launch({ executablePath: ELECTRON, args: [APP], env: profile.env, cwd: APP })
  try {
    const page = await app.firstWindow({ timeout: 120_000 })
    await ready(page)
    return await use(page)
  } finally {
    await app.close().catch(() => undefined)
  }
}

export const mozaic = (profile: Profile, args: readonly string[]) =>
  execFileSync(MOZAIC, args, { env: profile.env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] })

export type Sent = { readonly mediaType: string; readonly data: string }

export type Asked = {
  readonly prompt: string
  readonly toolResults: number
  readonly offersTools: boolean
  readonly pictures: readonly Sent[]
}

export type Answer = { readonly text: string } | { readonly tool: string; readonly input: unknown }

type Message = { readonly role: string; readonly content: unknown }

type Part = {
  readonly type: string
  readonly text?: string
  readonly source?: { readonly media_type?: string; readonly data?: string }
}

const parts = ({ content }: Message): readonly Part[] =>
  Array.isArray(content) ? (content as Part[]) : [{ type: "text", text: String(content) }]

const written = (message: Message) =>
  message.role === "user"
    ? parts(message)
        .filter(({ type, text }) => type === "text" && !(text ?? "").trimStart().startsWith("<system-reminder>"))
        .map(({ text }) => text ?? "")
    : []

const pictured = (message: Message | undefined): readonly Sent[] =>
  message === undefined
    ? []
    : parts(message)
        .filter(({ type }) => type === "image")
        .map(({ source }) => ({ mediaType: source?.media_type ?? "", data: source?.data ?? "" }))

const asked = (body: { messages?: Message[]; tools?: unknown[] }): Asked => {
  const messages = body.messages ?? []
  const last = messages.findLastIndex((message) => written(message).length > 0)
  return {
    pictures: pictured(messages[last]),
    prompt: last < 0 ? "" : written(messages[last] as Message).join("\n"),
    toolResults: messages
      .slice(last + 1)
      .flatMap(parts)
      .filter(({ type }) => type === "tool_result").length,
    offersTools: Array.isArray(body.tools) && body.tools.length > 0,
  }
}

const streamed = (model: string, answer: Answer, id: number) => {
  const events: string[] = []
  const send = (type: string, data: object) =>
    events.push(`event: ${type}\ndata: ${JSON.stringify({ ...data, type })}\n\n`)
  send("message_start", {
    message: {
      id: `msg_${id}`,
      type: "message",
      role: "assistant",
      model,
      content: [],
      stop_reason: null,
      stop_sequence: null,
      usage: { input_tokens: 10, output_tokens: 1 },
    },
  })
  if ("text" in answer) {
    send("content_block_start", { index: 0, content_block: { type: "text", text: "" } })
    send("content_block_delta", { index: 0, delta: { type: "text_delta", text: answer.text } })
  } else {
    send("content_block_start", {
      index: 0,
      content_block: { type: "tool_use", id: `toolu_${id}`, name: answer.tool, input: {} },
    })
    send("content_block_delta", {
      index: 0,
      delta: { type: "input_json_delta", partial_json: JSON.stringify(answer.input) },
    })
  }
  send("content_block_stop", { index: 0 })
  send("message_delta", {
    delta: { stop_reason: "text" in answer ? "end_turn" : "tool_use", stop_sequence: null },
    usage: { output_tokens: 5 },
  })
  send("message_stop", {})
  return events.join("")
}

export type FakeClaude = { readonly url: string; readonly close: () => Promise<void> }

export const fakeClaude = async (answer: (asked: Asked) => Answer): Promise<FakeClaude> => {
  let made = 0
  const server = http.createServer((request, response) => {
    const chunks: Buffer[] = []
    request.on("data", (chunk: Buffer) => chunks.push(chunk))
    request.on("end", () => {
      const url = new URL(request.url ?? "/", "http://localhost")
      if (url.pathname === "/v1/messages/count_tokens") {
        response.setHeader("content-type", "application/json")
        return response.end(JSON.stringify({ input_tokens: 10 }))
      }
      if (url.pathname !== "/v1/messages" || request.method !== "POST") {
        response.statusCode = request.method === "HEAD" ? 200 : 404
        return response.end()
      }
      const body = JSON.parse(Buffer.concat(chunks).toString("utf8"))
      const said = asked(body)
      const reply: Answer = said.offersTools ? answer(said) : { text: "ok" }
      made += 1
      if (body.stream === true) {
        response.setHeader("content-type", "text/event-stream")
        return response.end(streamed(body.model, reply, made))
      }
      response.setHeader("content-type", "application/json")
      response.end(
        JSON.stringify({
          id: `msg_${made}`,
          type: "message",
          role: "assistant",
          model: body.model,
          content: [
            "text" in reply
              ? { type: "text", text: reply.text }
              : { type: "tool_use", id: `toolu_${made}`, name: reply.tool, input: reply.input },
          ],
          stop_reason: "text" in reply ? "end_turn" : "tool_use",
          stop_sequence: null,
          usage: { input_tokens: 10, output_tokens: 5 },
        }),
      )
    })
  })
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve))
  const { port } = server.address() as AddressInfo
  return {
    url: `http://127.0.0.1:${port}`,
    close: () => new Promise<void>((resolve) => server.close(() => resolve())),
  }
}

export const sdkWithOwn = (name: string) => {
  const sdk = fs.mkdtempSync(path.join(os.tmpdir(), "mz-sdk-"))
  for (const part of ["crates", "templates", "wit", "shell", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml"])
    fs.symlinkSync(path.join(REPO, part), path.join(sdk, part))
  const extensions = path.join(sdk, "extensions")
  fs.mkdirSync(extensions)
  for (const each of fs.readdirSync(path.join(REPO, "extensions"))) {
    const from = path.join(REPO, "extensions", each)
    if (each === name) fs.cpSync(from, path.join(extensions, each), { recursive: true })
    else fs.symlinkSync(from, path.join(extensions, each))
  }
  return { sdk, own: path.join(extensions, name) }
}

const git = (args: readonly string[]) =>
  execFileSync("git", ["-c", "user.name=Mozaic E2E", "-c", "user.email=e2e@localhost", ...args], { stdio: "ignore" })

export const bareUpstream = () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "mz-upstream-"))
  const bare = path.join(root, "mozaic.git")
  git(["clone", "--quiet", "--bare", "--depth", "1", `file://${REPO}`, bare])
  const ship = (file: string, edit: (text: string) => string, message: string) => {
    const work = path.join(root, "work")
    git(["clone", "--quiet", `file://${bare}`, work])
    const changed = path.join(work, file)
    fs.writeFileSync(changed, edit(fs.readFileSync(changed, "utf8")))
    git(["-C", work, "commit", "--quiet", "--all", "--message", message])
    git(["-C", work, "push", "--quiet", "origin", "HEAD:main"])
    fs.rmSync(work, { recursive: true, force: true })
  }
  return { root, url: `file://${bare}`, ship }
}

export const openPalette = async (page: Page) => {
  await page.getByRole("button", { name: /^Command palette/ }).click()
  return page.getByPlaceholder(/^Type a command/)
}

export const extensionsSidebar = (page: Page) => page.getByRole("complementary", { name: "Right sidebar" })

export const extensionRow = (extensions: Locator, name: string) =>
  extensions.locator(".split-list").getByRole("button", { name: `More about ${name}` })

export const settled = async (over: Locator) => {
  let last = ""
  await expect
    .poll(async () => {
      const now = JSON.stringify(await over.boundingBox())
      const still = now === last
      last = now
      return still
    })
    .toBe(true)
}

const widthOf = (over: Locator) => over.evaluate((element: HTMLElement) => element.offsetWidth)

export const dragCorner = async (page: Page, panel: Locator, by: { x: number; y: number }) => {
  await settled(panel)
  const before = await widthOf(panel)
  const corner = await panel.getByRole("button", { name: /^Resize / }).boundingBox()
  if (!corner) throw new Error("the panel's resize corner isn't on screen")
  await page.mouse.move(corner.x + corner.width / 2, corner.y + corner.height / 2)
  await page.mouse.down()
  await page.mouse.move(corner.x + by.x, corner.y + by.y, { steps: 5 })
  await page.mouse.up()
  await expect.poll(() => widthOf(panel)).toBeGreaterThan(before + by.x / 2)
}

export const mouseBack = async (page: Page, over: Locator) => {
  const box = await over.boundingBox()
  if (!box) throw new Error("there's nothing on screen to press the back button over")
  const at = { x: box.x + box.width / 2, y: box.y + box.height / 2, button: "back" as const, clickCount: 1 }
  const cdp = await page.context().newCDPSession(page)
  await cdp.send("Input.dispatchMouseEvent", { type: "mousePressed", buttons: 8, ...at })
  await cdp.send("Input.dispatchMouseEvent", { type: "mouseReleased", buttons: 0, ...at })
}

export const focusedPanel = async (page: Page, panel: string | Locator) => {
  const found = typeof panel === "string" ? page.locator(`[data-panel="${panel}"]`) : panel
  await expect(found).toBeVisible()
  const shield = found.locator(".tp-shield")
  await expect(async () => {
    if ((await shield.count()) > 0) await shield.click({ timeout: 1_000 })
    await expect(shield).toHaveCount(0, { timeout: 1_000 })
  }).toPass()
  return found
}

export const allow = async (page: Page) => {
  const button = page.getByRole("button", { name: /^(Yes|Allow|Allow once)$/ }).first()
  await button.waitFor({ timeout: 120_000 })
  await focusedPanel(page, page.locator("[data-panel]").filter({ has: button }))
  await button.click()
}
