import fs from "node:fs"
import path from "node:path"
import { expect, type Locator, type Page } from "@playwright/test"
import { openPalette, settled } from "./mozaic.ts"

const panels = (page: Page) => page.locator("section[data-panel]")

const zoomLabel = async (page: Page) => {
  const label = await page.getByRole("button", { name: /^Zoom \d+%, back to 100%$/ }).getAttribute("aria-label")
  if (!label) throw new Error("the canvas has no zoom")
  return label
}

const keptAnswer = async (page: Page, command: string) => {
  const field = await openPalette(page)
  await field.fill(command)
  await page.getByRole("option", { name: `Run in a shell: ${command}` }).click()
  await page.getByRole("button", { name: /^Keep in / }).click()
  await expect(field).toHaveCount(0)
  return panels(page)
    .filter({ hasText: command.replace(/^echo /, "") })
    .first()
}

const surface = async (page: Page) => {
  const found = await page.locator(".canvas").boundingBox()
  if (!found) throw new Error("the canvas isn't on screen")
  return found
}

const nearMiddle = async (page: Page, panel: Locator) => {
  const view = await surface(page)
  const found = await panel.boundingBox()
  if (!found) return false
  const inside =
    found.x >= view.x &&
    found.y >= view.y &&
    found.x + found.width <= view.x + view.width &&
    found.y + found.height <= view.y + view.height
  const offX = Math.abs(found.x + found.width / 2 - (view.x + view.width / 2))
  const offY = Math.abs(found.y + found.height / 2 - (view.y + view.height / 2))
  return inside && offX < view.width * 0.4 && offY < view.height * 0.4
}

const expectNearMiddle = async (page: Page, panel: Locator) => {
  await settled(panel)
  await expect.poll(() => nearMiddle(page, panel)).toBe(true)
}

const stands = async (page: Page, panel: Locator) => {
  await expect(page.locator("[data-group]")).toHaveCount(0)
  await expect.poll(() => panel.evaluate((each) => each.contains(document.activeElement))).toBe(true)
}

const shoot = async (page: Page, shots: string | undefined, name: string) => {
  if (!shots) return
  fs.mkdirSync(shots, { recursive: true })
  await page.screenshot({ path: path.join(shots, name) })
}

export const keepInView = async (page: Page, shots?: string) => {
  await expect(page.locator(".canvas")).toBeVisible()
  await page.getByRole("button", { name: "Zoom out", exact: true }).click()
  const zoom = await zoomLabel(page)
  const view = await surface(page)
  await page.mouse.move(view.x + view.width / 2, view.y + view.height / 2)
  await page.mouse.wheel(900, 500)
  await expect(page.getByRole("button", { name: zoom, exact: true })).toBeVisible()
  const onCanvas = await keptAnswer(page, "echo kept on the canvas")
  await expect(onCanvas).toBeVisible()
  await expectNearMiddle(page, onCanvas)
  await expect(page.getByRole("button", { name: zoom, exact: true })).toBeVisible()
  await stands(page, onCanvas)
  await shoot(page, shots, "kept-on-canvas.png")

  const fieldset = page.getByRole("group", { name: "Show as" })
  await fieldset.getByRole("button", { name: "List" }).click()
  await expect(page.locator(".canvas")).toHaveCount(0)
  const fromList = await keptAnswer(page, "echo kept from the list")
  await expect(page.locator(".canvas")).toBeVisible()
  await expect(fromList).toBeVisible()
  await expectNearMiddle(page, fromList)
  await expect(page.getByRole("button", { name: zoom, exact: true })).toBeVisible()
  await stands(page, fromList)
  await shoot(page, shots, "kept-from-list.png")
}

export default (page: Page) => keepInView(page, process.env.KEEP_IN_VIEW_SHOTS)
