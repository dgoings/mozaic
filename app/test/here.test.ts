import { describe, expect, it } from "vitest"
import type { Workspace } from "../src/generated/mozaic_workspace.ts"
import { frontOf, hereOf, nearby } from "../src/renderer/here.ts"

const workspace: Workspace = {
  workspace: "main",
  name: "Main",
  glyph: "◆",
  color: "peach",
  panels: [
    { panel: "terminal:1", kind: "mozaic:terminal" },
    { panel: "file:1", kind: "mozaic:file" },
  ],
  groups: [],
  folders: ["/Users/me/web", "/Users/me/Notes"],
}

describe("where you are, for an app that asks", () => {
  it("lists the workspace's panels with each one's title, its folder, and whether it's in front", () => {
    const abouts = new Map([
      ["terminal:1", { cwd: "/Users/me/web", key: null, name: null }],
      ["file:1", { cwd: null, key: "/Users/me/web/README.md", name: null }],
    ])
    const titleOf = (kind: string) => (kind === "mozaic:file" ? "README.md" : "web")
    expect(nearby(workspace, { abouts, front: ["file:1"], titleOf })).toEqual([
      { panel: "terminal:1", kind: "mozaic:terminal", title: "web", folder: "/Users/me/web", front: false },
      { panel: "file:1", kind: "mozaic:file", title: "README.md", folder: null, front: true },
    ])
    expect(nearby(undefined, { abouts, front: [], titleOf })).toEqual([])
  })

  it("carries the workspace's folders, as its Files shows them, or none outside a workspace", () => {
    const around = { abouts: new Map(), front: [], titleOf: () => "" }
    expect(hereOf(workspace, around, null, "/Users/me").folders).toEqual(["/Users/me/web", "/Users/me/Notes"])
    expect(hereOf(undefined, around, null, "/Users/me").folders).toBeNull()
  })

  it("marks only the focused panel in front among those of its kind, and leaves other kinds as they were", () => {
    const two: Workspace = {
      ...workspace,
      panels: [
        { panel: "terminal:1", kind: "mozaic:terminal" },
        { panel: "terminal:2", kind: "mozaic:terminal" },
        { panel: "file:1", kind: "mozaic:file" },
        { panel: "file:2", kind: "mozaic:file" },
      ],
    }
    const front = ["terminal:1", "terminal:2", "file:1", "file:2"]
    const around = { abouts: new Map(), front, titleOf: () => "" }
    const fronts = (focused: string | null) =>
      nearby(two, { ...around, focused })
        .filter((each) => each.front)
        .map((each) => each.panel)
    expect(fronts(null)).toEqual(front)
    expect(fronts("terminal:2")).toEqual(["terminal:2", "file:1", "file:2"])
    expect(fronts("file:1")).toEqual(["terminal:1", "terminal:2", "file:1"])
    expect(fronts("terminal:9")).toEqual(front)
    expect(
      nearby(two, { ...around, front: ["terminal:1", "file:1"], focused: "terminal:2" })
        .filter((each) => each.front)
        .map((each) => each.panel),
    ).toEqual(["terminal:1", "file:1"])
  })

  it("sends a palette command to the focused panel of its kind when it's in front", () => {
    const panels = [
      { panel: "terminal:1", kind: "mozaic:terminal" },
      { panel: "terminal:2", kind: "mozaic:terminal" },
    ]
    const front = ["terminal:1", "terminal:2"]
    expect(frontOf(panels, front, "mozaic:terminal")).toBe("terminal:1")
    expect(frontOf(panels, front, "mozaic:terminal", "terminal:2")).toBe("terminal:2")
    expect(frontOf(panels, ["terminal:1"], "mozaic:terminal", "terminal:2")).toBe("terminal:1")
    expect(frontOf(panels, front, "mozaic:file", "terminal:2")).toBeNull()
  })
})
