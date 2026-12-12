import path from "node:path"
import { test } from "@playwright/test"
import { inWindow, profile, removed } from "./mozaic.ts"
import { filesIn, paletteFiles } from "./paletteFiles.ts"

test("⌘P: a slash and part of a name lists files, and Return opens one near the middle of the view, focused", async () => {
  const you = profile("palette-files")
  try {
    const folder = path.join(you.root, "home")
    filesIn(folder)
    await inWindow(you, (page) => paletteFiles(page, you, folder))
  } finally {
    removed(you)
  }
})
