import fs from "node:fs"
import http from "node:http"
import type { AddressInfo } from "node:net"
import os from "node:os"
import path from "node:path"
import { expect, type Locator, type Page, test } from "@playwright/test"
import { fakeClaude, focusedPanel, inWindow, profile, removed } from "./mozaic.ts"

const SHOTS = process.env.THREADS_SHOTS

const shot = async (page: Page, name: string) => {
  if (!SHOTS) return
  fs.mkdirSync(SHOTS, { recursive: true })
  await page.screenshot({ path: `${SHOTS}/${name}.png` })
}

const opened = async (page: Page, file: string, within: (page: Page) => Locator) => {
  const terminal = page
    .locator("section[data-panel]")
    .filter({ has: page.getByRole("textbox", { name: "Terminal input" }) })
  await terminal.getByRole("textbox", { name: "Terminal input" }).click()
  await page.keyboard.type(`mozaic open '${file}'`)
  await page.keyboard.press("Enter")
  const panel = within(page)
  await expect(panel).toBeVisible({ timeout: 30_000 })
  await page.getByRole("button", { name: "Fit all panels" }).click()
  return focusedPanel(page, panel)
}

const startedOn = async (page: Page, words: Locator, comment: string) => {
  await words.dblclick()
  await words.click({ button: "right" })
  await page.getByRole("menuitem", { name: "Agent" }).click()
  await page.getByRole("menuitem", { name: /Start a thread/ }).click()
  await page.getByRole("textbox", { name: /Start a thread/ }).fill(comment)
  await page.getByRole("button", { name: /^Comment/ }).click()
}

test("Threads: a thread on a file line is marked in the gutter, answered in place, resolved, and lost when its words go", async () => {
  const folder = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "mz-threads-")))
  const file = path.join(folder, "paths.rs")
  fs.writeFileSync(file, "fn a() {}\nfn resolve_path() {}\nlet x = resolve_path();\n")
  const you = profile("threads")
  try {
    await inWindow(you, async (page) => {
      const editor = await opened(page, file, (on) =>
        on.locator("section[data-panel]").filter({ has: on.locator(".cm-editor") }),
      )
      await startedOn(
        page,
        editor.locator(".cm-line", { hasText: "fn resolve_path" }).getByText("resolve_path"),
        "Why this order?",
      )
      const mark = editor.locator(".gutter-thread")
      await expect(mark).toHaveText("💬1")
      await expect(editor.locator(".cm-thread")).toHaveText("resolve_path")
      await mark.click()
      const thread = editor.getByRole("region", { name: "Thread" })
      await expect(thread).toContainText("Why this order?")
      await expect(editor.locator(".cm-thread-block")).toHaveCount(1)
      await expect(page.getByRole("dialog", { name: "Thread" })).toHaveCount(0)
      await shot(page, "file-thread-open")
      await thread.getByRole("textbox").fill("Because the turn's files come first")
      await thread.getByRole("button", { name: "Reply" }).click()
      await expect(thread).toContainText("Because the turn's files come first")
      await expect(mark).toHaveText("💬2")
      await thread.getByRole("button", { name: "Resolve" }).click()
      await expect(mark).toHaveCount(0)
      await page.keyboard.press("Escape")
      await page.getByRole("button", { name: /Show resolved/ }).click()
      await expect(mark).toHaveText("💬2")
      await mark.click()
      await editor.getByRole("region", { name: "Thread" }).getByRole("button", { name: "Reopen" }).click()
      await editor.getByRole("button", { name: "Close thread" }).click()
      await expect(editor.locator(".cm-thread-block")).toHaveCount(0)
      await expect(page.getByRole("button", { name: /resolved/ })).toHaveCount(0)
      await expect(mark).toHaveText("💬2")

      fs.writeFileSync(file, "fn a() {}\nfn renamed() {}\nlet x = renamed();\n")
      await expect(editor.locator(".cm-content")).toContainText("renamed", { timeout: 30_000 })
      await expect(mark).toHaveCount(0)
      await expect(page.getByRole("region", { name: "Threads" })).toContainText("resolve_path")
      await shot(page, "file-thread-lost")
    })
  } finally {
    removed(you)
    fs.rmSync(folder, { recursive: true, force: true })
  }
})

test("Threads: a thread in the reading view tints its words, counts at the end, and opens in place", async () => {
  const folder = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "mz-threads-")))
  const file = path.join(folder, "notes.md")
  fs.writeFileSync(file, "# Notes\n\nThe plan reads the turn's files before the folder.\n")
  const you = profile("threads-read")
  try {
    await inWindow(you, async (page) => {
      const reading = await opened(page, file, (on) =>
        on.locator("section[data-panel]").filter({ has: on.locator(".editor-read") }),
      )
      await startedOn(page, reading.getByText("turn's files"), "Is that right?")
      const count = page.getByRole("button", { name: /Open thread/ })
      await expect(count).toContainText("1")
      await count.click()
      await expect(page.getByRole("dialog", { name: "Thread" })).toContainText("Is that right?")
      await expect.poll(() => page.evaluate(() => CSS.highlights.get("thread-open")?.size ?? 0)).toBe(1)
      await shot(page, "reading-thread-open")
    })
  } finally {
    removed(you)
    fs.rmSync(folder, { recursive: true, force: true })
  }
})

const tintedWords = (page: Page) =>
  page.evaluate(() => {
    const [range] = [...(CSS.highlights.get("thread-tint") ?? [])] as Range[]
    const { right, top, height } = (range as Range).getBoundingClientRect()
    return { right, middle: top + height / 2 }
  })

const staysBeside = async (page: Page, count: Locator) => {
  const apart = async () => {
    const [words, mark] = [await tintedWords(page), await count.boundingBox()]
    if (!mark) throw new Error("the count isn't on screen")
    return { across: Math.abs(mark.x - words.right), down: Math.abs(mark.y + mark.height / 2 - words.middle) }
  }
  await expect.poll(async () => (await apart()).across).toBeLessThan(8)
  await expect.poll(async () => (await apart()).down).toBeLessThan(10)
}

test("Threads: a count stays beside its words as the canvas pans and zooms and the panel is dragged and resized", async () => {
  const folder = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "mz-threads-")))
  const file = path.join(folder, "notes.md")
  fs.writeFileSync(file, "# Notes\n\nThe plan reads the turn's files before the folder.\n")
  const you = profile("threads-move")
  try {
    await inWindow(you, async (page) => {
      const reading = await opened(page, file, (on) =>
        on.locator("section[data-panel]").filter({ has: on.locator(".editor-read") }),
      )
      const words = reading.getByText("turn's files")
      await startedOn(page, words, "Is that right?")
      const count = page.getByRole("button", { name: /Open thread/ })
      await expect(count).toContainText("1")
      await shot(page, "move-0-start")
      await staysBeside(page, count)

      await page.mouse.move(700, 120)
      await page.mouse.wheel(0, 90)
      await shot(page, "move-1-panned")
      await staysBeside(page, count)

      await page.keyboard.down("Meta")
      await page.mouse.wheel(0, -120)
      await page.keyboard.up("Meta")
      await shot(page, "move-2-zoomed")
      await staysBeside(page, count)

      const header = reading.locator(":scope > header")
      const bar = await header.boundingBox()
      if (!bar) throw new Error("the panel has no title bar on screen")
      await page.mouse.move(bar.x + bar.width / 2, bar.y + bar.height / 2)
      await page.mouse.down()
      await page.mouse.move(bar.x + bar.width / 2 + 60, bar.y + bar.height / 2 + 40, { steps: 6 })
      await page.mouse.up()
      await shot(page, "move-3-dragged")
      await staysBeside(page, count)

      const frame = await reading.boundingBox()
      if (!frame) throw new Error("the panel isn't on screen")
      await page.mouse.move(frame.x + frame.width - 2, frame.y + frame.height - 2)
      await page.mouse.down()
      await page.mouse.move(frame.x + frame.width + 50, frame.y + frame.height + 30, { steps: 6 })
      await page.mouse.up()
      await shot(page, "move-4-resized")
      await staysBeside(page, count)

      await count.click()
      const box = page.getByRole("dialog", { name: "Thread" })
      await expect(box).toBeVisible()
      const before = await count.boundingBox()
      await page.evaluate(() => window.postMessage({ menu: "move-down" }, "*"))
      await expect.poll(async () => (await count.boundingBox())?.y).not.toBe(before?.y)
      await shot(page, "move-5-box-follows")
      await expect
        .poll(async () => {
          const [at, under] = [await box.boundingBox(), await count.boundingBox()]
          return at && under ? Math.abs(at.y - (under.y + under.height)) : Number.POSITIVE_INFINITY
        })
        .toBeLessThan(16)
    })
  } finally {
    removed(you)
    fs.rmSync(folder, { recursive: true, force: true })
  }
})

test("Threads: the agent answers in the thread, the exchange is signed in its terminal, and the chip says answering then answered until you open it", async () => {
  const folder = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "mz-threads-")))
  const file = path.join(folder, "paths.rs")
  fs.writeFileSync(file, "fn a() {}\nfn resolve_path() {}\nlet x = resolve_path();\n")
  const claude = await fakeClaude(({ prompt }) => ({
    text: prompt.includes("Why this order?") ? "Because the turn's files come first." : "ok",
  }))
  const you = profile("threads-agent", { api: claude.url })
  try {
    await inWindow(you, async (page) => {
      const editor = await opened(page, file, (on) =>
        on.locator("section[data-panel]").filter({ has: on.locator(".cm-editor") }),
      )
      const words = editor.locator(".cm-line", { hasText: "fn resolve_path" }).getByText("resolve_path")
      await words.dblclick()
      await words.click({ button: "right" })
      await page.getByRole("menuitem", { name: "Agent" }).click()
      await page.getByRole("menuitem", { name: /Start a thread/ }).click()
      const popover = page.getByRole("dialog", { name: /Start a thread/ })
      await expect(popover.getByText(/^Claude in /)).toBeVisible()
      await shot(page, "popover-names-the-agent")
      await popover.getByRole("textbox").fill("Why this order?")
      await popover.getByRole("button", { name: /^Comment/ }).click()

      const chip = page.locator(".thread-chip")
      await expect(chip).toContainText("answered", { timeout: 120_000 })
      await shot(page, "chip-answered")
      const mark = editor.locator(".gutter-thread")
      await expect(mark).toHaveText("💬2")
      await expect(page.getByText(/started a thread on .*paths\.rs:2/).first()).toBeVisible()
      await shot(page, "terminal-exchange")
      await mark.click()
      const thread = editor.getByRole("region", { name: "Thread" })
      await expect(thread).toContainText("Because the turn's files come first.")
      await expect(thread).toContainText("Claude in ")
      await shot(page, "answered-thread")
      await expect(chip).toHaveCount(0)
    })
  } finally {
    await claude.close()
    removed(you)
    fs.rmSync(folder, { recursive: true, force: true })
  }
})

test("Threads: the Agent menu's shortcut starts a thread on the selected words, and Claude's answer opens as a block under their line", async () => {
  const folder = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "mz-threads-")))
  const file = path.join(folder, "paths.rs")
  fs.writeFileSync(file, "fn a() {}\nfn resolve_path() {}\nlet x = resolve_path();\n")
  const claude = await fakeClaude(({ prompt }) => ({
    text: prompt.includes("Which one first?") ? "The one on line two." : "ok",
  }))
  const you = profile("threads-key", { api: claude.url })
  try {
    await inWindow(you, async (page) => {
      const editor = await opened(page, file, (on) =>
        on.locator("section[data-panel]").filter({ has: on.locator(".cm-editor") }),
      )
      await editor.locator(".cm-line", { hasText: "fn resolve_path" }).getByText("resolve_path").dblclick()
      await page.evaluate(() => window.postMessage({ menu: "start-thread" }, "*"))
      const popover = page.getByRole("dialog", { name: /Start a thread/ })
      await expect(popover).toBeVisible()
      await popover.getByRole("textbox").fill("Which one first?")
      await popover.getByRole("button", { name: /^Comment/ }).click()
      const mark = editor.locator(".gutter-thread")
      await expect(mark).toHaveText("💬2", { timeout: 120_000 })
      await mark.click()
      const block = editor.getByRole("region", { name: "Thread" })
      await expect(block).toContainText("The one on line two.")
      const lines = editor.locator(".cm-content > *")
      const at = await lines.evaluateAll((all) => all.findIndex((each) => each.classList.contains("cm-thread-block")))
      await expect(lines.nth(at - 1)).toContainText("fn resolve_path")
      await expect(lines.nth(at + 1)).toContainText("let x")
      await shot(page, "shortcut-block-between-lines")
    })
  } finally {
    await claude.close()
    removed(you)
    fs.rmSync(folder, { recursive: true, force: true })
  }
})

test("Threads: with every agent offered, the popover lists each agent with its state and folder", async () => {
  const folder = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "mz-threads-")))
  const file = path.join(folder, "paths.rs")
  fs.writeFileSync(file, "fn a() {}\nfn resolve_path() {}\nlet x = resolve_path();\n")
  const you = profile("threads-every")
  fs.writeFileSync(path.join(you.config, "settings.toml"), '[extensions."mozaic:threads"]\nagents = "every-agent"\n')
  try {
    await inWindow(you, async (page) => {
      const editor = await opened(page, file, (on) =>
        on.locator("section[data-panel]").filter({ has: on.locator(".cm-editor") }),
      )
      const words = editor.locator(".cm-line", { hasText: "fn resolve_path" }).getByText("resolve_path")
      await words.dblclick()
      await words.click({ button: "right" })
      await page.getByRole("menuitem", { name: "Agent" }).click()
      await page.getByRole("menuitem", { name: /Start a thread/ }).click()
      const popover = page.getByRole("dialog", { name: /Start a thread/ })
      await popover.getByText(/^Claude in /).click()
      await expect(page.getByRole("menuitemradio").first()).toContainText(" · ")
      await shot(page, "popover-every-agent")
    })
  } finally {
    removed(you)
    fs.rmSync(folder, { recursive: true, force: true })
  }
})

const guest = (page: Page, code: string) =>
  page.evaluate(
    (run) =>
      (
        document.querySelector("webview") as unknown as { executeJavaScript: (code: string) => Promise<unknown> }
      ).executeJavaScript(run),
    code,
  )

test("Threads: a thread on a web page's words tints them inside the page and is listed on the panel", async () => {
  const server = http.createServer((_, response) => {
    response.setHeader("content-type", "text/html")
    response.end(
      "<title>Docs</title><h1>Docs</h1><p id=w style='font-size:28px'>The plan reads the turn's files first.</p>",
    )
  })
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done))
  const origin = `127.0.0.1:${(server.address() as AddressInfo).port}`
  const you = profile("threads-web")
  try {
    await inWindow(you, async (page) => {
      await page.getByRole("button", { name: "New panel" }).click()
      await page.getByRole("menuitem", { name: /Open a web page/ }).click()
      await page.getByPlaceholder(/A page to open/).fill(origin)
      await page.keyboard.press("Enter")
      await expect.poll(() => guest(page, "document.title").catch(() => "")).toBe("Docs")
      await page.getByRole("button", { name: "Fit all panels" }).click()
      const spot = (await guest(
        page,
        "(() => { const text = document.getElementById('w').firstChild; const range = document.createRange(); range.setStart(text, 4); range.setEnd(text, 28); getSelection().removeAllRanges(); getSelection().addRange(range); const { left, top, width, height } = range.getBoundingClientRect(); return [left + width / 2, top + height / 2] })()",
      )) as [number, number]
      const box = await page.locator("webview").boundingBox()
      if (!box) throw new Error("the page isn't on screen")
      const scale = box.width / ((await guest(page, "innerWidth")) as number)
      await page.mouse.click(box.x + spot[0] * scale, box.y + spot[1] * scale, { button: "right" })
      await page.getByRole("menuitem", { name: "Agent" }).click()
      await page.getByRole("menuitem", { name: /Start a thread/ }).click()
      await page.getByRole("textbox", { name: /Start a thread/ }).fill("Is that right?")
      await page.getByRole("button", { name: /^Comment/ }).click()
      const row = page.getByRole("region", { name: "Threads" }).getByRole("button", { name: /1 comment/ })
      await expect(row).toBeVisible({ timeout: 30_000 })
      await expect.poll(() => guest(page, "CSS.highlights.get('mozaic-thread')?.size ?? 0")).toBe(1)
      await shot(page, "web-thread")
      await row.click()
      await expect(page.getByRole("dialog", { name: "Thread" })).toContainText("Is that right?")
      await expect.poll(() => guest(page, "CSS.highlights.get('mozaic-thread-open')?.size ?? 0")).toBe(1)
    })
  } finally {
    await new Promise((done) => server.close(done))
    removed(you)
  }
})

test("Threads: a thread on a command's output and on Claude's answer stays on that block", async () => {
  const claude = await fakeClaude(() => ({ text: "The plan reads the turn's files before the folder." }))
  const you = profile("threads-out", { api: claude.url })
  try {
    await inWindow(you, async (page) => {
      const input = page.getByRole("textbox", { name: "Terminal input" })
      await input.click()
      await page.keyboard.type("echo reading the turn files")
      await page.keyboard.press("Enter")
      const output = page.locator("article.block", { hasText: "reading the turn files" }).first()
      await expect(output).toBeVisible({ timeout: 30_000 })
      await startedOn(page, output.locator(".entry-body").getByText("reading the turn files").first(), "Why echo?")
      await expect(page.getByRole("button", { name: /Open thread/ })).toContainText("1")
      const tintedInOutput = await page.evaluate(() => {
        const ranges = [...(CSS.highlights.get("thread-tint") ?? [])] as Range[]
        return ranges.length > 0 && ranges.every((range) => range.startContainer.parentElement?.closest(".entry-body"))
      })
      expect(tintedInOutput).toBe(true)
      await shot(page, "terminal-thread")

      await input.click()
      await page.keyboard.type("@")
      await page.getByRole("textbox", { name: "Claude" }).fill("What does the plan read?")
      await page.keyboard.press("Enter")
      const answer = page.getByText("The plan reads the turn's files before the folder.").first()
      await expect(answer).toBeVisible({ timeout: 120_000 })
      await startedOn(page, answer, "Is that so?")
      await expect(page.getByRole("button", { name: /Open thread/ })).toHaveCount(2)
      await shot(page, "answer-thread")
    })
  } finally {
    await claude.close()
    removed(you)
  }
})
