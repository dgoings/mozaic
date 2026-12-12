import fs from "node:fs"
import path from "node:path"
import { expect, type Page } from "@playwright/test"
import { openPalette, type Profile, settled } from "./mozaic.ts"
import { tool } from "./tools.ts"

export const filesIn = (home: string) => {
  fs.mkdirSync(path.join(home, "src"), { recursive: true })
  fs.writeFileSync(path.join(home, "src", "authorize.ts"), "export const authorize = true\n")
  fs.writeFileSync(path.join(home, "src", "main.ts"), "export const main = 1\n")
  fs.writeFileSync(path.join(home, "notes.md"), "# Notes\n")
}

const nearMiddle = async (page: Page, panel: ReturnType<Page["locator"]>) => {
  const view = await page.locator(".canvas").boundingBox()
  const found = await panel.boundingBox()
  if (!view || !found) return false
  const offX = Math.abs(found.x + found.width / 2 - (view.x + view.width / 2))
  const offY = Math.abs(found.y + found.height / 2 - (view.y + view.height / 2))
  return offX < view.width * 0.4 && offY < view.height * 0.4
}

const addFolder = async (you: Profile, folder: string) => {
  const listed = await tool(you, "reads", "workspace_workspaces", {})
  const workspace = /"workspace"\s*:\s*"([^"]+)"/.exec(listed)?.[1]
  if (!workspace) throw new Error(`no workspace in ${listed}`)
  await tool(you, "acts", "workspace_add_folder", { workspace, folder })
}

export const paletteFiles = async (page: Page, you: Profile, folder: string, shots?: string) => {
  await expect(page.locator(".canvas")).toBeVisible()
  await addFolder(you, folder)
  const field = await openPalette(page)
  await field.fill("/")
  await expect(page.getByRole("option", { name: /authorize\.ts/ })).toBeVisible()
  await field.fill("/authts")
  const options = page.getByRole("option")
  await expect(options.first()).toContainText("authorize.ts")
  await expect(options.first()).toContainText("src")
  await expect(page.getByRole("option", { name: /main\.ts/ })).toHaveCount(0)
  await expect(page.locator(".palette-mark").first()).toBeVisible()
  if (shots) {
    fs.mkdirSync(shots, { recursive: true })
    await page.screenshot({ path: path.join(shots, "palette-files.png") })
  }
  await field.press("Enter")
  await expect(field).toHaveCount(0)
  const panel = page.locator("section[data-panel]").filter({ hasText: "export const authorize" }).first()
  await expect(panel).toBeVisible()
  await settled(panel)
  await expect.poll(() => nearMiddle(page, panel)).toBe(true)
  await expect.poll(() => panel.evaluate((each) => each.contains(document.activeElement))).toBe(true)
  if (shots) await page.screenshot({ path: path.join(shots, "palette-files-opened.png") })

  const again = await openPalette(page)
  await again.fill("/authts")
  await again.press("Enter")
  await expect(again).toHaveCount(0)
  await expect(page.locator("section[data-panel]").filter({ hasText: "export const authorize" })).toHaveCount(1)
}

export default async (page: Page, you: Profile) => {
  const folder = path.join(you.root, "home")
  filesIn(folder)
  await paletteFiles(page, you, folder, process.env.PALETTE_FILES_SHOTS)
}
