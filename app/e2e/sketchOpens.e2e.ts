import { test } from "@playwright/test"
import { inWindow, profile, removed } from "./mozaic.ts"
import { sketchOpensBeside } from "./sketchOpens.ts"

test("Sketch opens: what its actions open sits beside it in order, each its own panel, grouped, all in view", async () => {
  const you = profile("sketch-opens")
  try {
    await inWindow(you, (page) => sketchOpensBeside(page, you))
  } finally {
    removed(you)
  }
})
