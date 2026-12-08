import { describe, expect, it } from "vitest"
import { agentIcon, agentNamed } from "../src/renderer/agentName.ts"

describe("the agent a line names", () => {
  it("is Claude, with Claude's mark, when none is named", () => {
    expect([agentNamed(null), agentIcon(null)]).toEqual(["Claude", "claude"])
    expect([agentNamed("Claude"), agentIcon("Claude")]).toEqual(["Claude", "claude"])
  })

  it("is the one named, with a plain agent mark", () => {
    expect([agentNamed("Codex"), agentIcon("Codex")]).toEqual(["Codex", "agent"])
  })
})
