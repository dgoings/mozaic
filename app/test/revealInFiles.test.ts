import { describe, expect, it } from "vitest"
import { frontFile, revealChoice } from "../src/renderer/revealInFiles.ts"

const panels = [
  { panel: "terminal:1", kind: "mozaic:terminal" },
  { panel: "file:1", kind: "mozaic:file" },
  { panel: "web:1", kind: "mozaic:web" },
]
const keys = new Map([
  ["file:1", "/repo/README.md"],
  ["web:1", "https://example.com"],
])

describe("the file in front, for the palette", () => {
  it("is the focused file panel's path", () => {
    expect(frontFile(panels, "file:1", keys)).toBe("/repo/README.md")
  })

  it("is nothing for a panel that isn't a file, or none focused", () => {
    expect(frontFile(panels, "web:1", keys)).toBeNull()
    expect(frontFile(panels, "terminal:1", keys)).toBeNull()
    expect(frontFile(panels, null, keys)).toBeNull()
  })

  it("is nothing for a panel that isn't in this workspace", () => {
    expect(frontFile(panels.slice(2), "file:1", keys)).toBeNull()
  })
})

describe("Reveal in Files in a menu", () => {
  it("is offered for a path when Files is docked", () => {
    const ran: string[] = []
    const choice = revealChoice((path) => ran.push(path), "/repo/a.rs")
    expect(choice?.label).toBe("Reveal in Files")
    choice?.run()
    expect(ran).toEqual(["/repo/a.rs"])
  })

  it("is left out with no path, or with Files not docked", () => {
    expect(revealChoice(() => {}, null)).toBeNull()
    expect(revealChoice(null, "/repo/a.rs")).toBeNull()
  })
})
