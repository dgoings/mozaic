import { describe, expect, it } from "vitest"
import { branched } from "../src/renderer/branchChip.ts"

const repo = (root: string, branch: string) => ({ root, branch, ahead: 0, behind: 0, changed: 0 })

describe("a file panel's branch chip", () => {
  it("shows the file's branch when its checkout isn't the terminal's", () => {
    expect(branched(repo("/tmp/app-tune", "tune"), repo("/work/app", "main"))).toEqual({
      branch: "tune",
      title: "On tune in /tmp/app-tune, not the terminal's main",
    })
  })

  it("shows nothing for a file in the terminal's own checkout", () => {
    expect(branched(repo("/work/app", "main"), repo("/work/app", "main"))).toBeNull()
  })

  it("shows nothing when the file or the terminal isn't in a repository", () => {
    expect(branched(null, repo("/work/app", "main"))).toBeNull()
    expect(branched(repo("/tmp/app-tune", "tune"), null)).toBeNull()
  })
})
