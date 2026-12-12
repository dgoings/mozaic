import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { expect, type Page } from "@playwright/test"
import { type Profile, REPO } from "./mozaic.ts"
import { showSketch } from "./tools.ts"

const TITLE = "Show the export page for every tenant in the new grid view"

const cards = (prefix: string) =>
  [TITLE, "Short title", `${TITLE}, then keep its filters and sorting on reload`].map((title, at) => ({
    key: `${prefix}${at}`,
    title,
    kind: `Story 120${at}`,
    color: "blue",
    people: ["Autumn Rockwell", "Grace Hopper"],
    badges: [{ text: "Blocked", tone: "bad" }, { text: "Backend" }],
  }))

const board = (label: string, compact: boolean) => ({
  board: {
    label,
    compact,
    columns: [
      { key: `${label}-doing`, title: "Doing", cards: cards(`${label}-d`) },
      { key: `${label}-done`, title: "Done", cards: cards(`${label}-n`) },
    ],
  },
})

const sketchFile = (folder: string) => {
  const file = path.join(folder, "boards.sketch.json")
  const blocks = [
    { heading: "Compact board" },
    board("Compact", true),
    { heading: "Regular board" },
    board("Regular", false),
  ]
  fs.writeFileSync(file, JSON.stringify({ sketch: 1, title: "Boards", terminal: REPO, blocks }))
  return file
}

const measured = (page: Page, label: string) =>
  page.evaluate((name) => {
    const board = document.querySelector(`.kit-board[aria-label="${name}"]`)
    const first = board?.querySelector(".board-card")
    const title = first?.querySelector(".board-card-title")
    return {
      card: (first as HTMLElement | null)?.offsetHeight ?? 0,
      column: (board?.querySelector(".board-column") as HTMLElement | null)?.offsetWidth ?? 0,
      lines: title
        ? Math.round((title as HTMLElement).offsetHeight / Number.parseFloat(getComputedStyle(title).lineHeight))
        : 0,
      hover: title?.getAttribute("title") ?? null,
    }
  }, label)

export const compactBoardIsDenser = async (page: Page, you: Profile, shots?: string) => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "mz-compact-board-"))
  try {
    await showSketch(page, you, sketchFile(folder))
    await expect(page.locator(".kit-board")).toHaveCount(2)
    await page.locator(".kit-board.compact").scrollIntoViewIfNeeded()
    const compact = await measured(page, "Compact")
    const regular = await measured(page, "Regular")
    if (shots) {
      fs.mkdirSync(shots, { recursive: true })
      await page.locator(".kit-board.compact").screenshot({ path: path.join(shots, "compact.png") })
      await page.locator(".kit-board:not(.compact)").screenshot({ path: path.join(shots, "regular.png") })
      await page.screenshot({ path: path.join(shots, "both.png") })
    }
    console.log(JSON.stringify({ compact, regular }))
    expect(compact.column).toBe(208)
    expect(regular.column).toBe(248)
    expect(compact.card).toBeLessThan(regular.card)
    expect(compact.lines).toBeLessThanOrEqual(2)
    expect(compact.hover).toBe(TITLE)
    expect(regular.hover).toBeNull()
    await expect(page.locator(".kit-board.compact .board-card-top .kit-badge").first()).toBeVisible()
    await expect(page.locator(".kit-board:not(.compact) .board-card-meta .kit-badge").first()).toBeVisible()
  } finally {
    fs.rmSync(path.join(folder, "boards.sketch.json"), { force: true })
    fs.rmdirSync(folder)
  }
}

export default (page: Page, you: Profile) => compactBoardIsDenser(page, you, "/tmp/mozaic-shots-compact-board")
