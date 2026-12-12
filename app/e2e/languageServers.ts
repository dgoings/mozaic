import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { expect, type Locator, type Page } from "@playwright/test"
import { focusedPanel, mozaic, type Profile, REPO } from "./mozaic.ts"
import { tool } from "./tools.ts"

const FAKE = path.join(REPO, "fixtures/language-servers/fake-lsp.mjs")

export type Project = {
  readonly folder: string
  readonly file: string
  readonly log: string
  readonly wrapper: string
  readonly missing: string
}

export const project = (you: Profile): Project => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "mz-language-servers-"))
  const log = path.join(folder, "server.log")
  const wrapper = path.join(folder, "fake-lsp")
  fs.writeFileSync(wrapper, `#!/bin/sh\nexec node '${FAKE}' --log '${log}' "$@"\n`, { mode: 0o755 })
  const file = path.join(folder, "sample.fake")
  fs.writeFileSync(file, "define greet\nTODO say hello\nuse greet\nBROKEN line\nTODO again\n")
  mozaic(you, [
    "setting",
    "mozaic:language-servers",
    "servers",
    JSON.stringify([`.fake = ${wrapper}`, ".nope = zzz-no-such-language-server --stdio"]),
  ])
  const missing = path.join(folder, "other.nope")
  fs.writeFileSync(missing, "nothing serves this file\n")
  return { folder, file, log, wrapper, missing }
}

export const openFile = async (page: Page, you: Profile, file: string) => {
  const terminal = await page.locator("section[data-panel]").first().getAttribute("data-panel")
  await tool(you, "acts", "file_open_at", { path: file, line: 1, terminal: terminal?.replace(/^panel:/, "") })
  const panel = page.locator(`section[data-panel][aria-label*="${path.basename(file)}"]`)
  await expect(panel).toBeVisible()
  return focusedPanel(page, panel)
}

export const problemsShown = async (panel: Locator) => {
  const shown = panel.locator('.cm-problem-gutter .cm-gutterElement:not([style*="hidden"])')
  await expect(shown.locator(".cm-problem-bad")).toHaveCount(1)
  await expect(shown.locator(".cm-problem-warn")).toHaveCount(2)
  await expect(panel.locator(".cm-mark.cm-mark-bad")).toHaveCount(1)
  await expect(panel.locator(".editor-problems")).toHaveAccessibleName("1 error, 2 warnings")
  await expect(panel.locator(".editor-problems")).toHaveText("⚠ 2 · ✕ 1")
}

export const languageServers = async (page: Page, you: Profile, shots?: string) => {
  const made = project(you)
  try {
    const panel = await openFile(page, you, made.file)
    await problemsShown(panel)
    const chip = panel.locator(".editor-chip .segment")
    await expect(chip).toContainText("fake-lsp")
    await expect(chip).toContainText("running")
    if (shots) {
      fs.mkdirSync(shots, { recursive: true })
      await page.screenshot({ path: path.join(shots, "problems.png") })
    }
    fs.appendFileSync(made.file, "BROKEN too\n")
    await expect(panel.locator(".editor-problems")).toHaveText("⚠ 2 · ✕ 2")
    await chip.click()
    await page.getByRole("menuitemradio", { name: "Stop", exact: true }).click()
    await expect(chip).toContainText("stopped")
    await expect(panel.locator(".editor-problems")).toHaveCount(0)
    await chip.click()
    await page.getByRole("menuitemradio", { name: "Start", exact: true }).click()
    await expect(chip).toContainText("running")
    await expect(panel.locator(".editor-problems")).toHaveText("⚠ 2 · ✕ 2")
    expect(fs.readFileSync(made.log, "utf8")).toContain("initialize")
    const missing = await openFile(page, you, made.missing)
    const quiet = missing.locator(".editor-chip .segment")
    await expect(quiet).toContainText("zzz-no-such-language-server")
    await expect(quiet).toContainText("not found")
    await quiet.click()
    await expect(page.getByText(/isn't on your PATH/)).toBeVisible()
    await expect(page.getByRole("menuitemradio", { name: "Check again" })).toBeVisible()
    await expect(page.getByText(/Change the command in Settings/)).toBeVisible()
    if (shots) await page.screenshot({ path: path.join(shots, "not-found.png") })
    await page.keyboard.press("Escape")
  } finally {
    for (const left of [made.file, made.log, made.wrapper, made.missing]) fs.rmSync(left, { force: true })
    fs.rmdirSync(made.folder)
  }
}

export default (page: Page, you: Profile) => languageServers(page, you, process.env.LANGUAGE_SERVERS_SHOTS)
