import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { expect, type Locator, type Page, test } from "@playwright/test"
import { focusedPanel, inWindow, profile, removed } from "./mozaic.ts"

const SHOTS = process.env.MEMORY_SHOTS

const LINES = 400

const COMMANDS = 30

const shot = async (page: Page, name: string) => {
  if (!SHOTS) return
  fs.mkdirSync(SHOTS, { recursive: true })
  await page.screenshot({ path: `${SHOTS}/${name}.png` })
}

const bigFile = () => {
  const folder = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "mz-memory-")))
  const file = path.join(folder, "long.txt")
  fs.writeFileSync(file, Array.from({ length: LINES }, (_, at) => `line ${at + 1} of the long file`).join("\n"))
  return { folder, file }
}

const menu = (page: Page, command: string) => page.evaluate((sent) => window.postMessage({ menu: sent }, "*"), command)

const scrollOf = (scroller: Locator) => scroller.evaluate((el) => Math.round(el.scrollTop))

const cursorLine = (page: Page) =>
  page.evaluate(() => {
    const line = document.querySelector(".cm-activeLine")
    return line?.textContent ?? null
  })

const fontSizeOf = (over: Locator) => over.evaluate((el) => Number.parseFloat(getComputedStyle(el).fontSize))

const terminalSizeOf = (over: Locator) =>
  over.evaluate((el) => Number.parseFloat(getComputedStyle(el).getPropertyValue("--term-font-size")))

test("Memory: panels keep their scroll and a file its cursor, and ⌘+ sizes only the focused panel", async () => {
  const { folder, file } = bigFile()
  const you = profile("memory")
  try {
    await inWindow(you, async (page) => {
      const terminal = page
        .locator("section[data-panel]")
        .filter({ has: page.getByRole("textbox", { name: "Terminal input" }) })
      await expect(terminal).toBeVisible()
      const terminalName = (await terminal.getAttribute("aria-label")) ?? ""
      const input = terminal.getByRole("textbox", { name: "Terminal input" })

      await input.click()
      for (let at = 1; at <= COMMANDS; at++) {
        await page.keyboard.type(`echo block ${at}`)
        await page.keyboard.press("Enter")
        await expect(terminal.getByText(`block ${at}`).last()).toBeVisible({ timeout: 30_000 })
      }
      await input.click()
      await page.keyboard.type(`mozaic open '${file}'`)
      await page.keyboard.press("Enter")
      const fileName = path.basename(file)
      const editor = page.locator("section[data-panel]").filter({ has: page.locator(".cm-editor") })
      await expect(editor).toBeVisible({ timeout: 30_000 })
      await expect(editor.locator(".cm-content")).toContainText("line 1 of")

      const stream = terminal.locator(".stream")
      const scroller = editor.locator(".cm-scroller")
      await page.getByRole("button", { name: "Fit all panels" }).click()

      await stream.hover()
      await page.mouse.wheel(0, -250)
      await expect.poll(() => scrollOf(stream)).toBeLessThan(-150)
      const terminalAt = await scrollOf(stream)

      await focusedPanel(page, editor)
      await editor.hover()
      await page.mouse.wheel(0, 2500)
      await expect.poll(() => scrollOf(scroller)).toBeGreaterThan(1000)
      await page.waitForTimeout(400)
      await scroller.evaluate((el) => el.scrollBy(0, 0))
      const editorAt = await scrollOf(scroller)
      const middle = await editor.locator(".cm-line").nth(8).boundingBox()
      if (!middle) throw new Error("no line on screen")
      await page.mouse.click(middle.x + 40, middle.y + middle.height / 2)
      const lineHeld = await cursorLine(page)
      expect(lineHeld).toMatch(/^line \d+ of the long file$/)
      await page.waitForTimeout(400)
      await shot(page, "1-scrolled-on-the-canvas")

      const keeps = async (when: string) => {
        await expect.poll(() => scrollOf(stream), { message: `terminal scroll ${when}` }).toBeCloseTo(terminalAt, -1)
        await expect.poll(() => scrollOf(scroller), { message: `file scroll ${when}` }).toBeCloseTo(editorAt, -1)
        await expect.poll(() => cursorLine(page), { message: `cursor ${when}` }).toBe(lineHeld)
      }

      await terminal.getByRole("button", { name: `Open ${terminalName} as a tab` }).click()
      await expect(page.getByRole("tab", { name: terminalName, exact: true })).toBeVisible()
      await shot(page, "2-terminal-as-a-tab")
      await page.getByRole("tab", { name: "Overview" }).click()
      await keeps("after a tab and back")
      await shot(page, "3-back-on-the-canvas")

      await page.getByRole("button", { name: "Fit all panels" }).click()
      await editor.getByRole("button", { name: new RegExp(`Actions for ${fileName}`) }).click()
      await page.getByRole("menuitem", { name: "Dock in" }).click()
      await page.getByRole("menuitem", { name: "Right sidebar" }).click()
      const sidebar = page.getByRole("complementary", { name: "Right sidebar" })
      await expect(sidebar.locator(".cm-editor")).toBeVisible()
      await shot(page, "4-docked")
      await sidebar.locator("header.app-head").hover()
      await sidebar.getByRole("button", { name: /back on the canvas/ }).click()
      await expect(editor).toBeVisible()
      await keeps("after docking and undocking")

      await page.waitForTimeout(1_000)
      await page.reload()
      await page.getByRole("button", { name: "Fit all panels" }).click()
      await expect(editor.locator(".cm-content")).toContainText("line", { timeout: 30_000 })
      await keeps("after the window reloaded")
      await shot(page, "5-after-the-window-reloaded")

      const before = {
        terminal: await terminalSizeOf(terminal.locator(".stream-frame")),
        file: await fontSizeOf(editor.locator(".cm-content")),
        body: await fontSizeOf(page.locator("body")),
      }
      await focusedPanel(page, terminal)
      await input.click()
      await menu(page, "zoom-in")
      await menu(page, "zoom-in")
      await expect.poll(() => terminalSizeOf(terminal.locator(".stream-frame"))).toBeGreaterThan(before.terminal)
      expect(await fontSizeOf(editor.locator(".cm-content"))).toBe(before.file)
      expect(await fontSizeOf(page.locator("body"))).toBe(before.body)
      expect(await page.evaluate(() => window.mozaic.zoom())).toBe(1)
      await terminal.hover()
      await expect(terminal.getByRole("button", { name: /Text size 120%/ })).toBeVisible()
      await shot(page, "6-terminal-text-larger")

      await focusedPanel(page, editor)
      await editor.locator(".cm-content").click()
      await menu(page, "zoom-out")
      await expect.poll(() => fontSizeOf(editor.locator(".cm-content"))).toBeLessThan(before.file)
      await shot(page, "7-file-text-smaller")

      await page.waitForTimeout(1_000)
      await page.reload()
      await page.getByRole("button", { name: "Fit all panels" }).click()
      await expect.poll(() => terminalSizeOf(terminal.locator(".stream-frame"))).toBeGreaterThan(before.terminal)
      await expect.poll(() => fontSizeOf(editor.locator(".cm-content"))).toBeLessThan(before.file)

      await focusedPanel(page, terminal)
      await input.click()
      await menu(page, "zoom-reset")
      await expect.poll(() => terminalSizeOf(terminal.locator(".stream-frame"))).toBe(before.terminal)

      await page.locator(".canvas").click({ position: { x: 5, y: 5 } })
      await menu(page, "zoom-in")
      await expect.poll(() => page.evaluate(() => window.mozaic.zoom())).toBeGreaterThan(1)
      await menu(page, "zoom-reset")
      await expect.poll(() => page.evaluate(() => window.mozaic.zoom())).toBe(1)
    })
  } finally {
    removed(you)
    fs.rmSync(path.join(folder, "long.txt"), { force: true })
  }
})
