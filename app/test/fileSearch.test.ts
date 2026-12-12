import { describe, expect, it } from "vitest"
import { type Candidate, candidatesIn, fuzzy, rankFiles, recentFiles } from "../src/renderer/fileSearch.ts"

const candidate = (shown: string): Candidate => ({ path: `/work/${shown}`, shown })

const ranked = (shown: readonly string[], query: string, recent: readonly string[] = [], limit = 50) =>
  rankFiles(shown.map(candidate), query, recent, limit).map(({ path }) => path.slice("/work/".length))

describe("fuzzy matching", () => {
  it("finds letters in order and says which ones matched", () => {
    expect(fuzzy("authts", "auth.ts")?.marks).toEqual([0, 1, 2, 3, 5, 6])
    expect(fuzzy("AUTH", "src/auth.ts")?.marks).toEqual([4, 5, 6, 7])
    expect(fuzzy("tsa", "auth.ts")).toBeNull()
  })

  it("prefers the tightest run of letters", () => {
    expect(fuzzy("ab", "a-x-ab")?.marks).toEqual([4, 5])
    expect(fuzzy("ab", "ab")?.cost).toBeLessThan(fuzzy("ab", "a-b")?.cost ?? 0)
  })
})

describe("finding files", () => {
  it("matches letters spread through a name", () => {
    expect(ranked(["src/auth.ts", "src/main.ts"], "authts")).toEqual(["src/auth.ts"])
  })

  it("puts files you opened recently first, most recent first", () => {
    const files = ["auth.ts", "src/auth.ts", "lib/oauth.ts"]
    expect(ranked(files, "auth", ["/work/lib/oauth.ts", "/work/src/auth.ts"])).toEqual([
      "lib/oauth.ts",
      "src/auth.ts",
      "auth.ts",
    ])
  })

  it("then ranks a match on the name above one on the path", () => {
    expect(ranked(["auth/readme.md", "lib/oauth.ts"], "auth")).toEqual(["lib/oauth.ts", "auth/readme.md"])
  })

  it("then the tighter match, then the shortest path", () => {
    expect(ranked(["deep/er/auth.ts", "auth.ts", "a-u-t-h.ts"], "auth")).toEqual([
      "auth.ts",
      "deep/er/auth.ts",
      "a-u-t-h.ts",
    ])
  })

  it("matches a typed folder against the path", () => {
    expect(ranked(["src/auth.ts", "test/auth.ts", "src/main.ts"], "src/au")).toEqual(["src/auth.ts"])
  })

  it("with nothing typed lists recent files, then the shortest paths", () => {
    expect(ranked(["a/b/c.ts", "z.ts", "m/n.ts"], "", ["/work/m/n.ts"])).toEqual(["m/n.ts", "z.ts", "a/b/c.ts"])
  })

  it("splits each match into the name and the folder, marking letters in the part they fall in", () => {
    const [byName] = rankFiles([candidate("src/auth.ts")], "ath", [], 5)
    expect([byName?.name, byName?.folder, byName?.nameMarks, byName?.folderMarks]).toEqual([
      "auth.ts",
      "src",
      [0, 2, 3],
      [],
    ])
    const [byPath] = rankFiles([candidate("src/auth.ts")], "sr/au", [], 5)
    expect([byPath?.nameMarks, byPath?.folderMarks]).toEqual([
      [0, 1],
      [0, 1],
    ])
  })

  it("shows at most the limit", () => {
    expect(ranked(["a.ts", "b.ts", "c.ts"], "", [], 2)).toHaveLength(2)
  })

  it("stays quick over fifty thousand files", () => {
    const many = Array.from({ length: 50_000 }, (_, at) => `packages/pkg${at % 300}/src/module${at}/file${at}.ts`)
    const files = many.map(candidate)
    const started = performance.now()
    const found = rankFiles(files, "mod12file", [], 50)
    const took = performance.now() - started
    expect(found.length).toBeGreaterThan(0)
    expect(took).toBeLessThan(500)
    const nothing = performance.now()
    rankFiles(files, "", [], 50)
    expect(performance.now() - nothing).toBeLessThan(500)
  })
})

describe("what a workspace offers", () => {
  it("lists each folder's files as candidates, naming the folder when there are several", () => {
    const listed = [
      { folder: "/work/app", text: "a.ts\nsrc/b.ts" },
      { folder: "/work/docs", text: "c.md" },
    ]
    expect(candidatesIn(listed.slice(0, 1))).toEqual([
      { path: "/work/app/a.ts", shown: "a.ts" },
      { path: "/work/app/src/b.ts", shown: "src/b.ts" },
    ])
    expect(candidatesIn(listed).map(({ shown }) => shown)).toEqual(["app/a.ts", "app/src/b.ts", "docs/c.md"])
  })

  it("lists the files open in this workspace, the focused one and then the newest first, as recent", () => {
    const panels = [
      { panel: "p1", kind: "mozaic:file" },
      { panel: "p2", kind: "mozaic:terminal" },
      { panel: "p3", kind: "mozaic:file" },
      { panel: "p4", kind: "mozaic:file" },
    ]
    const keys = new Map([
      ["p1", "/work/one.ts"],
      ["p3", "/work/three.ts"],
      ["p4", "/work/four.ts"],
    ])
    expect(recentFiles(panels, keys, "p3")).toEqual(["/work/three.ts", "/work/four.ts", "/work/one.ts"])
    expect(recentFiles(panels, keys, null)).toEqual(["/work/four.ts", "/work/three.ts", "/work/one.ts"])
  })
})
