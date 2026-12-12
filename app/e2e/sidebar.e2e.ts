import { expect, test } from "@playwright/test"
import { inWindow, profile, removed } from "./mozaic.ts"

test("Sidebar: apps open in tabs, split by an option-click, and the sidebar hides and shows from its rail", async () => {
  const you = profile("sidebar")
  try {
    await inWindow(you, async (page) => {
      const left = page.getByRole("complementary", { name: "Left sidebar" })
      const rail = page.getByRole("navigation", { name: "Left rail" })
      const tabs = left.getByRole("tablist", { name: "Open apps" })
      await expect(left).toBeVisible({ timeout: 60_000 })
      await expect(tabs.getByRole("tab")).toHaveCount(2)
      await expect(tabs.getByRole("tab", { name: "Workspaces" })).toHaveAttribute("aria-selected", "true")

      await rail.getByRole("button", { name: "Files" }).click()
      await expect(tabs.getByRole("tab", { name: "Files" })).toHaveAttribute("aria-selected", "true")
      await expect(tabs.getByRole("tab")).toHaveCount(2)
      await expect(left.getByRole("tabpanel")).toHaveCount(1)

      await tabs.getByRole("tab", { name: "Files" }).press("ArrowLeft")
      await expect(tabs.getByRole("tab", { name: "Workspaces" })).toHaveAttribute("aria-selected", "true")

      await tabs.getByRole("tab", { name: "Files" }).click({ modifiers: ["Alt"] })
      await expect(left.getByRole("separator", { name: "Resize the split" })).toBeVisible()
      await expect(left.getByRole("button", { name: "End the split, keep Files open" })).toBeVisible()

      await left.getByRole("button", { name: "End the split, keep Files open" }).click()
      await expect(left.getByRole("separator", { name: "Resize the split" })).toHaveCount(0)
      await expect(tabs.getByRole("tab")).toHaveCount(2)

      await rail.getByRole("button", { name: "Workspaces" }).click()
      await expect(left).toHaveCount(0)
      await rail.getByRole("button", { name: "Files" }).click()
      await expect(left).toBeVisible()
      await expect(tabs.getByRole("tab", { name: "Files" })).toHaveAttribute("aria-selected", "true")

      const putBack = tabs.getByRole("button", { name: "Put Files back on the canvas" })
      await expect(putBack).toHaveCSS("opacity", "0")
      await tabs.getByRole("tab", { name: "Files" }).hover()
      await expect(putBack).toHaveCSS("opacity", "1")

      await tabs.getByRole("button", { name: "Close Files" }).click()
      await expect(tabs).toHaveCount(0)
      await expect(left.getByRole("heading", { name: "Workspaces" })).toBeVisible()
      await expect(left.getByRole("button", { name: "Close Workspaces" })).toBeVisible()
    })
  } finally {
    removed(you)
  }
})
