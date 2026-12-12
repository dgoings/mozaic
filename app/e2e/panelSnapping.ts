import fs from "node:fs"
import path from "node:path"
import { expect, type Locator, type Page } from "@playwright/test"
import { focusedPanel, settled } from "./mozaic.ts"

const SNAP_GAP = 8

const menu = (page: Page, command: string) => page.evaluate((menu) => postMessage({ menu }, "*"), command)

const surface = async (page: Page) => {
  const found = await page.locator(".canvas").boundingBox()
  if (!found) throw new Error("the canvas isn't on screen")
  return found
}

const near = (found: number, wanted: number) => Math.abs(found - wanted) < 2

const sitsAs = async (page: Page, panel: Locator, direction: "left" | "right" | "up" | "down", clearance: number) => {
  const view = await surface(page)
  const box = await panel.boundingBox()
  if (!box) return false
  const sideways = direction === "left" || direction === "right"
  const below = view.height - clearance
  const room = { w: sideways ? view.width / 2 : view.width, h: sideways ? below : below / 2 }
  return (
    near(box.x - view.x, (direction === "right" ? room.w : 0) + SNAP_GAP) &&
    near(box.y - view.y, clearance + (direction === "down" ? room.h : 0) + SNAP_GAP) &&
    near(box.width, room.w - 2 * SNAP_GAP) &&
    near(box.height, room.h - 2 * SNAP_GAP)
  )
}

const clearanceOf = async (page: Page) => {
  const view = await surface(page)
  const tools = await page.locator(".view-tools:not(.zoom-corner)").boundingBox()
  if (!tools) throw new Error("the view's tools aren't on screen")
  return tools.y + tools.height - view.y
}

const shoot = async (page: Page, shots: string | undefined, name: string) => {
  if (!shots) return
  fs.mkdirSync(shots, { recursive: true })
  await page.screenshot({ path: path.join(shots, name) })
}

export const snapsToHalves = async (page: Page, shots?: string) => {
  await expect(page.locator(".canvas")).toBeVisible()
  const panel = await focusedPanel(page, page.locator("section[data-panel]").first())
  const clearance = await clearanceOf(page)
  for (const direction of ["left", "right", "up", "down"] as const) {
    await menu(page, `snap-${direction}`)
    await expect.poll(() => settled(panel).then(() => sitsAs(page, panel, direction, clearance))).toBe(true)
    await shoot(page, shots, `snap-${direction}.png`)
  }
}

export const opensFileSearch = async (page: Page, shots?: string) => {
  await menu(page, "open-file")
  const field = page.getByPlaceholder(/^Type a command/)
  await expect(field).toHaveValue("/")
  await shoot(page, shots, "open-file.png")
  await field.press("Escape")
  await expect(field).toHaveCount(0)
}
