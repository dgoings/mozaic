import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { expect, type Locator, type Page } from "@playwright/test"
import { focusedPanel, type Profile, REPO } from "./mozaic.ts"
import { showSketch } from "./tools.ts"

const FILES = ["README.md", "CLAUDE.md", "package.json"].map((name) => path.join(REPO, name))

const opener = (file: string) => ({
  action: { label: path.basename(file), request: "mozaic:file/open-at", payload: { path: file, line: 1 } },
})

const sketchFile = (folder: string) => {
  const file = path.join(folder, "opens.sketch.json")
  const blocks = [{ heading: "Opens three files" }, ...FILES.map(opener)]
  fs.writeFileSync(file, JSON.stringify({ sketch: 1, title: "Opens three", terminal: REPO, blocks }))
  return file
}

const panelFor = (page: Page, title: string) => page.locator("section[data-panel]").filter({ hasText: title }).first()

const box = async (panel: Locator) => {
  const found = await panel.boundingBox()
  if (!found) throw new Error("it isn't on screen")
  return found
}

export const sketchOpensBeside = async (page: Page, you: Profile, shots?: string) => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "mz-sketch-opens-"))
  try {
    await showSketch(page, you, sketchFile(folder))
    const sketch = panelFor(page, "Opens three")
    await expect(sketch).toBeVisible()
    for (let step = 0; step < 5; step++) await page.getByRole("button", { name: "Zoom out", exact: true }).click()
    const zoomBefore = await page.getByRole("button", { name: /^Zoom \d+%, back to 100%$/ }).getAttribute("aria-label")
    if (!zoomBefore) throw new Error("the canvas has no zoom")
    for (const file of FILES) {
      await expect(async () => {
        const focused = await focusedPanel(page, sketch)
        await focused.getByRole("button", { name: path.basename(file), exact: true }).click({ timeout: 2_000 })
      }).toPass({ timeout: 20_000 })
    }
    const opened = FILES.map((file) => page.locator(`section[data-panel][aria-label*="${path.basename(file)}"]`))
    for (const panel of opened) await expect(panel).toBeVisible()
    const sketchBox = await box(sketch)
    const [first, second, third] = await Promise.all(opened.map(box))
    expect(first?.x).toBeGreaterThan(sketchBox.x + sketchBox.width)
    expect(second?.x).toBeGreaterThan(first?.x ?? 0)
    expect(third?.y).toBeGreaterThan(first?.y ?? 0)
    const view = await page.evaluate(() => ({ width: window.innerWidth, height: window.innerHeight }))
    const inView = (each: { x: number; y: number; width: number; height: number } | undefined) =>
      (each?.x ?? -1) >= 0 &&
      (each?.y ?? -1) >= 0 &&
      (each?.x ?? 0) + (each?.width ?? 0) <= view.width &&
      (each?.y ?? 0) + (each?.height ?? 0) <= view.height
    expect(inView(third)).toBe(true)
    await expect(page.getByRole("button", { name: zoomBefore, exact: true })).toBeVisible()
    await expect(page.locator("[data-group]")).toHaveCount(1)
    if (shots) {
      fs.mkdirSync(shots, { recursive: true })
      await page.screenshot({ path: path.join(shots, "opened-beside-sketch.png") })
    }
  } catch (error) {
    if (shots) {
      fs.mkdirSync(shots, { recursive: true })
      await page.screenshot({ path: path.join(shots, "failed.png") })
    }
    throw error
  } finally {
    fs.rmSync(path.join(folder, "opens.sketch.json"), { force: true })
    fs.rmdirSync(folder)
  }
}

export default (page: Page, you: Profile) => sketchOpensBeside(page, you, process.env.SKETCH_OPENS_SHOTS)
