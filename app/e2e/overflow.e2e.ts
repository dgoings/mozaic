import { expect, type Locator, type Page, test } from "@playwright/test"
import { longSketch } from "./longSketch.ts"
import { focusedPanel, inWindow, profile, removed } from "./mozaic.ts"
import { overflowing } from "./overflow.ts"
import { showSketch } from "./tools.ts"

const NARROW = 320

const middle = async (over: Locator) => {
  const box = await over.boundingBox()
  if (!box) throw new Error("it isn't on screen")
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 }
}

const sketchPanel = (page: Page, title: string) =>
  page.locator("section[data-panel]").filter({ hasText: title }).first()

const dockedRight = async (page: Page, panel: Locator) => {
  const name = (await panel.getAttribute("aria-label")) ?? ""
  await panel.hover()
  await page.getByRole("button", { name: `Open ${name} as a tab` }).click({ force: true })
  const tab = page.getByRole("tablist", { name: "Workspace tabs" }).getByRole("tab", { name, exact: true })
  const from = await middle(tab)
  const to = await middle(page.locator('[data-zone="right"]').first())
  await page.mouse.move(from.x, from.y)
  await page.mouse.down()
  await page.mouse.move(to.x, to.y, { steps: 8 })
  await page.mouse.up()
  const sidebar = page.getByRole("complementary", { name: "Right sidebar" })
  await expect(sidebar).toBeVisible()
  await page.evaluate(
    (width) => document.querySelector<HTMLElement>(".with-right")?.style.setProperty("--right", `${width}px`),
    NARROW,
  )
  return sidebar
}

test("Overflow: long content wraps, cuts with a title, or scrolls inside its own block, and no panel scrolls sideways", async () => {
  const { file, asked } = longSketch()
  const you = profile("overflow")
  try {
    await inWindow(you, async (page) => {
      await showSketch(page, you, file)
      const sketch = sketchPanel(page, "Long Super")
      await expect(sketch).toBeVisible()
      await page.getByRole("button", { name: "Fit all panels" }).click()
      await sketch.evaluate((el: HTMLElement, width) => {
        el.style.width = `${width}px`
        el.style.height = "1400px"
      }, NARROW)
      await expect(sketch.getByText("A heading with").first()).toBeVisible()
      await expect.poll(() => overflowing(sketch)).toEqual([])

      const focused = await focusedPanel(page, sketch)
      await focused.getByRole("button", { name: "Say why" }).click()
      await expect(focused.locator("textarea.ask-lines")).toBeVisible()
      await page.keyboard.press("Escape")
      await focused.getByRole("button", { name: "Name it" }).click()
      await expect(focused.getByRole("textbox", { name: "A name" })).toBeVisible()
      await page.keyboard.press("Escape")

      await showSketch(page, you, asked)
      const question = sketchPanel(page, "Asked Super")
      await expect(question).toBeVisible()
      await question.evaluate((el: HTMLElement, width) => {
        el.style.width = `${width}px`
        el.style.height = "1400px"
      }, NARROW)
      await expect.poll(() => overflowing(question)).toEqual([])
      await (await focusedPanel(page, question)).getByRole("tab", { name: "Review" }).click()
      await expect.poll(() => overflowing(question)).toEqual([])

      const sidebar = await dockedRight(page, sketch)
      await expect.poll(() => overflowing(sidebar.locator(".docked-body"))).toEqual([])
      await expect.poll(() => overflowing(sidebar.locator(".app-head"))).toEqual([])
    })
  } finally {
    removed(you)
  }
})
