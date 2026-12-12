import path from "node:path"
import { expect, test } from "@playwright/test"
import { extensionRow, extensionsSidebar, inWindow, mouseBack, profile, REPO, removed } from "./mozaic.ts"

test("See: an extension's page says what it adds, what it listens to, and what other extensions can build on, on their own page", async () => {
  const you = profile("see")
  try {
    await inWindow(you, async (page) => {
      await page.getByRole("button", { name: "Extensions", exact: true }).click()
      const extensions = extensionsSidebar(page)
      await expect(extensions).toBeVisible()
      await extensions.getByRole("searchbox", { name: "Search extensions" }).fill("agent")
      await expect(extensionRow(extensions, "git")).toHaveCount(0)
      await extensionRow(extensions, "agent").click()
      await expect(extensions.getByRole("heading", { name: "agent", exact: true })).toBeVisible()
      const adds = extensions.getByRole("region", { name: "What it adds" })
      await expect(adds.getByText("Settings", { exact: true })).toBeVisible()
      await extensions.getByRole("button", { name: "For extension authors ›" }).click()
      await expect(extensions.getByRole("heading", { name: "For extension authors" })).toBeVisible()
      const listens = extensions.getByRole("region", { name: "What it listens to" })
      await expect(listens.getByText("session-started", { exact: true })).toBeVisible()
      const wit = extensions.getByRole("tab", { name: "WIT" })
      await wit.click()
      await expect(wit).toHaveAttribute("aria-selected", "true")
      await mouseBack(page, extensions)
      await expect(extensions.getByRole("button", { name: "For extension authors ›" })).toBeVisible()
      await mouseBack(page, extensions)
      await expect(extensionRow(extensions, "agent")).toBeVisible()
      await extensions.getByRole("button", { name: "How they fit together ›" }).click()
      await expect(extensions.getByRole("heading", { name: "How they fit together" })).toBeVisible()

      const left = page.getByRole("complementary", { name: "Left sidebar" })
      await left.getByRole("tab", { name: "Files" }).click()
      const files = left.getByRole("tree", { name: "Files" })
      await expect(files).toBeAttached({ timeout: 60_000 })
      await page.getByRole("textbox", { name: "Terminal input" }).click()
      await page.keyboard.type(`cd '${REPO}'`)
      await page.keyboard.press("Enter")
      await expect(files.getByRole("treeitem", { name: path.basename(REPO), exact: true })).toBeVisible({
        timeout: 30_000,
      })
      await expect(files.getByRole("treeitem", { name: "extensions", exact: true })).toBeVisible()
    })
  } finally {
    removed(you)
  }
})
