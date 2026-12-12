import fs from "node:fs"
import { expect, type Locator, type Page, test } from "@playwright/test"
import { fakeClaude, inWindow, profile, removed, type Sent } from "./mozaic.ts"
import { png, sizeOf } from "./pictures.ts"

const SHOTS = "/tmp/mozaic-shots-screenshots"
const MENU_ASK = "What is in the panel?"

const pasteInto = (box: Locator, bytes: Buffer) =>
  box.evaluate((element, data) => {
    const picture = Uint8Array.from(atob(data), (c) => c.charCodeAt(0))
    const transfer = new DataTransfer()
    transfer.items.add(new File([picture], "image.png", { type: "image/png" }))
    element.dispatchEvent(new ClipboardEvent("paste", { clipboardData: transfer, bubbles: true, cancelable: true }))
  }, bytes.toString("base64"))

const shot = (page: Page, name: string) => page.screenshot({ path: `${SHOTS}/${name}.png` })

test("Screenshots: paste a picture into Claude's field, see it as a chip, send it, and see it in the turn; Agent ▸ Attach a screenshot takes a panel", async () => {
  fs.mkdirSync(SHOTS, { recursive: true })
  const asked: { prompt: string; pictures: readonly Sent[] }[] = []
  const pictures = (question: string) => asked.find(({ prompt }) => prompt.includes(question))?.pictures
  const claude = await fakeClaude(({ prompt, pictures }) => {
    asked.push({ prompt, pictures })
    return { text: `I see ${pictures.length} pictures` }
  })
  const you = profile("screenshots", { api: claude.url })
  try {
    await inWindow(you, async (page) => {
      const input = page.getByRole("textbox", { name: "Terminal input" })
      await input.click()
      await page.keyboard.type("@")
      const box = page.getByRole("textbox", { name: "Claude" })
      await box.waitFor()
      const chips = page.locator(".picture-chip")

      await test.step("A pasted picture is a chip with a thumbnail, opens full size, and × removes it", async () => {
        await pasteInto(box, png(400, 300, 1))
        await expect(chips).toHaveCount(1)
        await expect(chips.first()).toContainText("Pasted picture")
        await expect(chips.first().locator("img.chip-thumb")).toBeVisible()
        await shot(page, "chip")
        await chips.first().locator(".chip-open").click()
        await expect(page.getByRole("dialog")).toBeVisible()
        await shot(page, "full-size")
        await page.keyboard.press("Escape")
        await chips
          .first()
          .getByRole("button", { name: /^Remove/ })
          .click()
        await expect(chips).toHaveCount(0)
      })

      await test.step("Sending it shows the picture above the answer, and Claude gets an image block", async () => {
        await pasteInto(box, png(400, 300, 2))
        await expect(chips).toHaveCount(1)
        await box.fill("What is in this picture?")
        await page.keyboard.press("Enter")
        await expect(page.getByText("I see 1 pictures")).toBeVisible({ timeout: 120_000 })
        await expect(page.getByText("showed the agent: a pasted picture")).toBeVisible()
        await expect(page.locator("figure.kit-image img").first()).toBeVisible()
        await shot(page, "turn")
        const [sent] = pictures("What is in this picture?") ?? []
        expect(sent?.mediaType).toBe("image/png")
        expect(sizeOf(sent?.data ?? "")).toEqual({ width: 400, height: 300 })
      })

      await test.step("A picture larger than 2,576 pixels reaches Claude smaller, in shape", async () => {
        await pasteInto(box, png(3000, 1800, 3))
        await expect(chips).toHaveCount(1)
        await box.fill("Look at this big one")
        await page.keyboard.press("Enter")
        await expect(page.getByText("showed the agent: a pasted picture").nth(1)).toBeVisible({ timeout: 120_000 })
        await expect.poll(() => pictures("Look at this big one")?.length).toBe(1)
        const { width, height } = sizeOf(pictures("Look at this big one")?.[0]?.data ?? "")
        expect(Math.max(width, height)).toBeLessThanOrEqual(2576)
        expect(width / height).toBeCloseTo(3000 / 1800, 1)
      })

      await test.step("The eleventh picture is refused, and chips leave the words room", async () => {
        for (let each = 0; each < 11; each++) await pasteInto(box, png(120, 80, 10 + each))
        await expect(chips).toHaveCount(10)
        await expect(page.getByText("At most 10 pictures go with one prompt")).toBeVisible()
        expect((await box.boundingBox())?.width ?? 0).toBeGreaterThan(150)
        await shot(page, "ten-chips")
        await box.fill("Ten of them")
        await page.keyboard.press("Enter")
        await expect.poll(() => pictures("Ten of them")?.length).toBe(10)
      })

      await test.step("Agent ▸ Attach a screenshot takes the panel for Claude", async () => {
        const panel = page.locator("[data-panel]").first()
        await panel.click({ button: "right", position: { x: 40, y: 12 } })
        await page.getByRole("menuitem", { name: /^Agent/ }).hover()
        await shot(page, "agent-menu")
        await page.getByRole("menuitem", { name: /Attach a screenshot/ }).click()
        await expect(chips).toHaveCount(1)
        await expect(chips.first()).toContainText("Screenshot of")
        await box.fill(MENU_ASK)
        await page.keyboard.press("Enter")
        await expect.poll(() => pictures(MENU_ASK)?.length).toBe(1)
        const { width, height } = sizeOf(pictures(MENU_ASK)?.[0]?.data ?? "")
        expect(width).toBeGreaterThan(200)
        expect(height).toBeGreaterThan(200)
        await shot(page, "agent-turn")
      })
    })
  } finally {
    await claude.close()
    removed(you)
  }
})
