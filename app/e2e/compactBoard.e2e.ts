import { test } from "@playwright/test"
import { compactBoardIsDenser } from "./compactBoard.ts"
import { inWindow, profile, removed } from "./mozaic.ts"

test("Compact board: tighter cards, titles cut at two lines, kind, people, and badges on one line, narrower columns", async () => {
  const you = profile("compact-board")
  try {
    await inWindow(you, (page) => compactBoardIsDenser(page, you))
  } finally {
    removed(you)
  }
})
