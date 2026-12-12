import { test } from "@playwright/test"
import { keepInView } from "./keepInView.ts"
import { inWindow, profile, removed } from "./mozaic.ts"

test("Keep in view: a kept answer lands near the middle of the view, alone and focused, and switches a list to the canvas", async () => {
  const you = profile("keep-in-view")
  try {
    await inWindow(you, (page) => keepInView(page))
  } finally {
    removed(you)
  }
})
