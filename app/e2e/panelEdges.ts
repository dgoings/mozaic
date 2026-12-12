import fs from "node:fs"
import path from "node:path"
import { expect, type Locator, type Page } from "@playwright/test"
import { focusedPanel, settled } from "./mozaic.ts"

type Box = { x: number; y: number; width: number; height: number }

const boxOf = async (panel: Locator): Promise<Box> => {
  await settled(panel)
  const box = await panel.boundingBox()
  if (!box) throw new Error("the panel isn't on screen")
  return box
}

const dragFrom = async (page: Page, at: { x: number; y: number }, by: { x: number; y: number }) => {
  await page.mouse.move(at.x, at.y)
  await page.mouse.down()
  await page.mouse.move(at.x + by.x, at.y + by.y, { steps: 5 })
  await page.mouse.up()
}

const NEARLY = 3

const resizedBy = (after: Box, before: Box, by: { x: number; y: number }, edge: string) => {
  const wide = before.width + (edge.includes("left") ? -by.x : edge.includes("right") ? by.x : 0)
  const high = before.height + (edge.includes("top") ? -by.y : edge.includes("bottom") ? by.y : 0)
  return Math.abs(after.width - wide) < NEARLY && Math.abs(after.height - high) < NEARLY
}

const handles = (box: Box) => {
  const middle = { x: box.x + box.width / 2, y: box.y + box.height / 2 }
  return {
    top: { x: middle.x, y: box.y - 3 },
    bottom: { x: middle.x, y: box.y + box.height + 3 },
    left: { x: box.x - 3, y: middle.y },
    right: { x: box.x + box.width + 3, y: middle.y },
    "top-left": { x: box.x - 5, y: box.y - 5 },
    "top-right": { x: box.x + box.width + 5, y: box.y - 5 },
    "bottom-left": { x: box.x - 5, y: box.y + box.height + 5 },
  }
}

export const pullsFromEveryEdge = async (page: Page, shots?: string) => {
  await expect(page.locator(".canvas")).toBeVisible()
  const panel = await focusedPanel(page, page.locator("section[data-panel]").first())
  const first = await boxOf(panel)
  await dragFrom(page, handles(first).left, { x: 150, y: 0 })
  await dragFrom(page, handles(await boxOf(panel)).right, { x: -150, y: 0 })
  const start = await boxOf(panel)
  await dragFrom(page, { x: start.x + start.width / 2, y: start.y + 12 }, { x: 0, y: -150 })
  await expect
    .poll(async () => {
      const moved = await boxOf(panel)
      return (
        Math.abs(moved.width - start.width) < NEARLY &&
        Math.abs(moved.height - start.height) < NEARLY &&
        Math.abs(moved.x - start.x) < NEARLY &&
        Math.abs(moved.y - (start.y - 150)) < NEARLY
      )
    })
    .toBe(true)
  for (const edge of ["top", "bottom", "left", "right", "top-left", "top-right", "bottom-left"] as const) {
    const before = await boxOf(panel)
    const by = { x: edge.includes("left") ? -30 : 30, y: edge.includes("top") ? -30 : 30 }
    await dragFrom(page, handles(before)[edge], by)
    await expect.poll(async () => resizedBy(await boxOf(panel), before, by, edge)).toBe(true)
    if (shots) {
      fs.mkdirSync(shots, { recursive: true })
      await page.screenshot({ path: path.join(shots, `edge-${edge}.png`) })
    }
  }
}
