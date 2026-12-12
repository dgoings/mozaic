import { expect, type Locator, type Page, test } from "@playwright/test"
import { focusedPanel, inWindow, profile, removed } from "./mozaic.ts"

const middle = async (over: Locator) => {
  const box = await over.boundingBox()
  if (!box) throw new Error("it isn't on screen")
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 }
}

const draggedUntil = async (page: Page, from: Locator, to: Locator, during: () => Promise<unknown>) => {
  const start = await middle(from)
  const end = await middle(to)
  await page.mouse.move(start.x, start.y)
  await page.mouse.down()
  await page.mouse.move(end.x, end.y, { steps: 8 })
  await during()
  await page.mouse.up()
}

const dragged = async (page: Page, from: Locator, to: Locator) => {
  const start = await middle(from)
  const end = await middle(to)
  await page.mouse.move(start.x, start.y)
  await page.mouse.down()
  await page.mouse.move(end.x, end.y, { steps: 8 })
  await page.mouse.up()
}

test("Dock: a panel's tab dragged onto a rail lives in that sidebar until it's put back", async () => {
  const you = profile("dock")
  try {
    await inWindow(you, async (page) => {
      const input = page.getByRole("textbox", { name: "Terminal input" })
      const terminal = page.locator("section[data-panel]").filter({ has: input })
      await expect(terminal).toBeVisible({ timeout: 60_000 })
      await page.getByRole("button", { name: "Fit all panels" }).click()
      const name = (await terminal.getAttribute("aria-label")) ?? ""
      await (await focusedPanel(page, terminal)).getByRole("button", { name: `Open ${name} as a tab` }).click()
      const tab = page.getByRole("tablist", { name: "Workspace tabs" }).getByRole("tab", { name, exact: true })
      await expect(tab).toBeVisible()

      await draggedUntil(page, tab, page.locator('[data-zone="right"]').first(), async () => {
        await expect(page.locator("nav.rail.right[data-docking]")).toBeVisible()
      })
      await expect(page.locator("[data-docking]")).toHaveCount(0)
      const sidebar = page.getByRole("complementary", { name: "Right sidebar" })
      await expect(sidebar.getByRole("textbox", { name: "Terminal input" })).toBeVisible()
      await expect(tab).toHaveCount(0)
      await expect(page.getByRole("button", { name, exact: true })).toBeVisible()

      const putBack = sidebar.getByRole("button", { name: `Put ${name} back on the canvas` })
      await expect(putBack).toHaveCSS("opacity", "0")
      await sidebar.locator("header.app-head").hover()
      await expect(putBack).toHaveCSS("opacity", "1")
      await putBack.click()
      await expect(terminal).toBeVisible()
      await expect(sidebar.getByRole("textbox", { name: "Terminal input" })).toHaveCount(0)

      await page.getByRole("tab", { name: "Overview" }).click()
      await page.getByRole("button", { name: "Fit all panels" }).click()
      await (await focusedPanel(page, terminal)).getByRole("button", { name: `Actions for ${name}` }).click()
      await page.getByRole("menuitem", { name: "Dock in" }).click()
      await page.getByRole("menuitem", { name: "Left sidebar" }).click()
      const left = page.getByRole("complementary", { name: "Left sidebar" })
      await expect(left.getByRole("textbox", { name: "Terminal input" })).toBeVisible()
      await expect(terminal).toHaveCount(0)
      await expect(page.getByRole("button", { name, exact: true })).toHaveCount(1)

      await dragged(page, page.getByRole("button", { name, exact: true }), page.locator('[data-zone="workspace"]'))
      await expect(terminal).toBeVisible()
      await expect(left.getByRole("textbox", { name: "Terminal input" })).toHaveCount(0)
    })
  } finally {
    removed(you)
  }
})

test("Dock: a panel's title dragged onto a rail lives in that sidebar until it's put back", async () => {
  const you = profile("dock-title")
  try {
    await inWindow(you, async (page) => {
      const input = page.getByRole("textbox", { name: "Terminal input" })
      const terminal = page.locator("section[data-panel]").filter({ has: input })
      await expect(terminal).toBeVisible({ timeout: 60_000 })
      await page.getByRole("button", { name: "Fit all panels" }).click()
      const name = (await terminal.getAttribute("aria-label")) ?? ""

      await dragged(page, terminal.locator("header .grow"), page.locator('nav[data-zone="left"]'))
      const left = page.getByRole("complementary", { name: "Left sidebar" })
      await expect(terminal).toHaveCount(0)
      await expect(left.getByRole("textbox", { name: "Terminal input" })).toBeVisible()
      await expect(page.getByRole("button", { name, exact: true })).toBeVisible()

      await left.getByRole("button", { name: `Put ${name} back on the canvas` }).click()
      await expect(terminal).toBeVisible()
      await expect(left.getByRole("textbox", { name: "Terminal input" })).toHaveCount(0)
    })
  } finally {
    removed(you)
  }
})
