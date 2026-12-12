import { test } from "@playwright/test"
import { languageServers } from "./languageServers.ts"
import { inWindow, profile, removed } from "./mozaic.ts"

test("Language servers: a file's server starts, its problems show as squiggles, gutter marks and a count, and the chip stops and starts it", async () => {
  const you = profile("language-servers")
  try {
    await inWindow(you, (page) => languageServers(page, you, process.env.LANGUAGE_SERVERS_SHOTS))
  } finally {
    removed(you)
  }
})
