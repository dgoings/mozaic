import { test } from "@playwright/test"
import { inWindow, profile, removed } from "./mozaic.ts"
import { pullsFromEveryEdge } from "./panelEdges.ts"

test("Resize a panel from any edge or corner, and dragging its header still moves it", async () => {
  const you = profile("panel-edges")
  try {
    await inWindow(you, (page) => pullsFromEveryEdge(page))
  } finally {
    removed(you)
  }
})
