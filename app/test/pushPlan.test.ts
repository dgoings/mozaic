import { spawnSync } from "node:child_process"
import { describe, expect, it } from "vitest"
import { onlyUnder, pushedRefs } from "../../scripts/pushPlan.ts"

const sha = "a".repeat(40)
const none = "0".repeat(40)
const line = (ref: string) => `${ref} ${sha} ${ref} ${none}`
const push = (...refs: readonly string[]) => `${refs.map(line).join("\n")}\n`
const records = "refs/workbook/"

describe("the refs a push carries", () => {
  it("are the remote refs of each line git gives the hook", () => {
    expect(pushedRefs(`refs/heads/local ${sha} refs/heads/main ${none}\n`)).toEqual(["refs/heads/main"])
  })

  it("include a deleted ref", () => {
    expect(pushedRefs(`(delete) ${none} refs/workbook/tasks/a ${sha}\n`)).toEqual(["refs/workbook/tasks/a"])
  })

  it("are none when nothing is pushed", () => {
    expect(pushedRefs("")).toEqual([])
    expect(pushedRefs("\n")).toEqual([])
  })
})

describe("a push of only one kind of ref", () => {
  it("is one whose every ref is under the prefix", () => {
    expect(onlyUnder(push("refs/workbook/tasks/a", "refs/workbook/relics/b"), records)).toBe(true)
  })

  it("is not one that also carries a branch", () => {
    expect(onlyUnder(push("refs/workbook/tasks/a", "refs/heads/main"), records)).toBe(false)
  })

  it("is not one that carries a tag or a branch alone", () => {
    expect(onlyUnder(push("refs/tags/v1"), records)).toBe(false)
    expect(onlyUnder(push("refs/heads/main"), records)).toBe(false)
  })

  it("is not a branch whose name merely holds the prefix", () => {
    expect(onlyUnder(push("refs/heads/refs/workbook/x"), records)).toBe(false)
  })

  it("is not a push of nothing, or a check with no prefix", () => {
    expect(onlyUnder("", records)).toBe(false)
    expect(onlyUnder(push("refs/workbook/tasks/a"), "")).toBe(false)
  })
})

describe("scripts/unless-only-refs", () => {
  const run = (input: string) => {
    const result = spawnSync("scripts/unless-only-refs", [records, "sh", "-c", "echo ran; exit 7"], {
      cwd: `${import.meta.dirname}/../..`,
      input,
      encoding: "utf8",
    })
    return { status: result.status, lines: result.stdout.split("\n") }
  }

  it("skips the command when every pushed ref is under the prefix", () => {
    const result = run(push("refs/workbook/tasks/a"))
    expect(result.status).toBe(0)
    expect(result.lines).not.toContain("ran")
    expect(result.lines.some((line) => line.startsWith("Skipped: "))).toBe(true)
  })

  it("runs the command, and answers with its status, when a branch is pushed", () => {
    const result = run(push("refs/workbook/tasks/a", "refs/heads/main"))
    expect(result.lines).toContain("ran")
    expect(result.status).toBe(7)
  })

  it("runs the command when nothing says what is pushed", () => {
    const result = run("")
    expect(result.lines).toContain("ran")
    expect(result.status).toBe(7)
  })
})
