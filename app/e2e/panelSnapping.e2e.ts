import { test } from "@playwright/test"
import { inWindow, profile, removed } from "./mozaic.ts"
import { opensFileSearch, snapsToHalves } from "./panelSnapping.ts"

test("Snap a panel to a half of the view with the menu's commands, and ⌘O opens ⌘P with / typed", async () => {
  const you = profile("panel-snapping")
  try {
    await inWindow(you, async (page) => {
      await snapsToHalves(page)
      await opensFileSearch(page)
    })
  } finally {
    removed(you)
  }
})
