import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { expect, type Locator, type Page } from "@playwright/test"
import { focusedPanel, type Profile, REPO } from "./mozaic.ts"
import { tool } from "./tools.ts"

const TITLE = "Sidebar design"
const WAITING = `${TITLE} · 2 questions waiting`

const option = (value: string, label: string, preview: string) => ({
  value,
  label,
  blocks: [{ text: preview }],
})

const prototype = () => ({
  sketch: 1,
  title: TITLE,
  terminal: REPO,
  blocks: [
    { heading: "1. Layout" },
    {
      tabs: {
        state: "layout",
        label: "Layout",
        options: [option("one", "One at a time", "One app shows"), option("tiled", "Tiled", "Apps tile")],
      },
    },
    { heading: "2. Extras" },
    {
      picks: {
        state: "extras",
        many: true,
        options: [{ value: "keys", label: "Keys", description: "A key per app" }],
      },
    },
  ],
})

const inbox = (page: Page) => page.getByRole("button", { name: /^Inbox/ })

const sketchPanel = (page: Page) => page.locator("section[data-panel]").filter({ hasText: TITLE }).first()

const firstPanel = async (page: Page) => {
  const panel = await page.locator("section[data-panel]").first().getAttribute("data-panel")
  if (!panel) throw new Error("the window has no panel")
  return panel
}

const terminalAt = async (page: Page, you: Profile, terminal: string, folder: string) => {
  await page.getByRole("textbox", { name: "Terminal input" }).click()
  await page.keyboard.type(`cd '${folder}'`)
  await page.keyboard.press("Enter")
  await expect
    .poll(() => tool(you, "reads", "terminal_cwd", { terminal }), { timeout: 30_000 })
    .toContain(path.basename(folder))
}

const openedInbox = async (page: Page) => {
  const listing = page.getByRole("dialog", { name: "Inbox" })
  if (!(await listing.isVisible())) await inbox(page).click()
  return listing
}

export const sketchInbox = async (page: Page, you: Profile, shots?: string) => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "mz-sketch-inbox-"))
  const file = path.join(folder, "sidebar.sketch.json")
  const shot = async (name: string) => {
    if (!shots) return
    fs.mkdirSync(shots, { recursive: true })
    await page.screenshot({ path: path.join(shots, `${name}.png`) })
  }
  try {
    fs.writeFileSync(file, JSON.stringify(prototype()))
    const terminal = await firstPanel(page)
    await terminalAt(page, you, terminal, REPO)
    await tool(you, "acts", "sketch_show", { path: file, terminal })
    const sketch = sketchPanel(page)
    await expect(sketch).toBeVisible()

    let listing: Locator = await openedInbox(page)
    await expect(listing.getByText(WAITING)).toBeVisible({ timeout: 30_000 })
    await shot("waiting-in-the-inbox")

    await listing.getByRole("button", { name: `Open: ${WAITING}` }).click()
    await expect(sketch.getByText("One app shows")).toBeVisible()

    await focusedPanel(page, sketch)
    await sketch.getByRole("radio", { name: "Tiled" }).click()
    listing = await openedInbox(page)
    await expect(listing.getByText(`${WAITING} · 1 of 2 answered`)).toBeVisible()
    await shot("one-answered")

    await listing.getByRole("button", { name: new RegExp(`^Open: ${TITLE}`) }).click()
    await expect(sketch.getByRole("checkbox", { name: /Keys/ })).toBeVisible()
    await focusedPanel(page, sketch)
    await sketch.getByRole("checkbox", { name: /Keys/ }).click()
    await sketch.getByRole("button", { name: "Review", exact: true }).last().click()
    await sketch.getByRole("button", { name: "Send my picks" }).click()
    await expect(sketch.getByText(/sent/i).first()).toBeVisible({ timeout: 30_000 })

    listing = await openedInbox(page)
    await expect(listing.getByText("Nothing needs you")).toBeVisible()
    await shot("gone-once-sent")
  } catch (error) {
    await shot("failed")
    throw error
  } finally {
    fs.rmSync(folder, { recursive: true, force: true })
  }
}
