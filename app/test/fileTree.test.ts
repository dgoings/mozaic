import { describe, expect, it } from "vitest"
import type { TreeNode } from "../src/generated/mozaic_ui.ts"
import { lookOf, typeOf } from "../src/renderer/fileIcons.tsx"
import {
  changedIn,
  closedGone,
  collapsed,
  everyFolderAgain,
  folderToAdd,
  foldingFor,
  goneFrom,
  inside,
  isOpen,
  NOTHING_FOLDED,
  NOTHING_RELISTED,
  nodeKey,
  revealedIn,
  selectionKept,
  shown,
  timesChanged,
  toggled,
  within,
} from "../src/renderer/fileTree.ts"

const node = (label: string, hidden: boolean | null = null): TreeNode => ({
  label,
  action: null,
  opens: null,
  branch: null,
  path: `/repo/${label}`,
  hidden,
  link: null,
})

describe("a file tree's open folders", () => {
  it("start with every root open and every folder shut", () => {
    expect(isOpen(NOTHING_FOLDED, "/repo", true)).toBe(true)
    expect(isOpen(NOTHING_FOLDED, "/repo/src", false)).toBe(false)
  })

  it("open and shut one at a time, roots apart from folders", () => {
    const opened = toggled(NOTHING_FOLDED, "/repo/src", false)
    expect(isOpen(opened, "/repo/src", false)).toBe(true)
    const shut = toggled(opened, "/repo", true)
    expect(shut).toEqual({ opened: ["/repo/src"], closed: ["/repo"] })
    expect(toggled(toggled(shut, "/repo", true), "/repo/src", false)).toEqual(NOTHING_FOLDED)
  })

  it("all shut at once, roots too", () => {
    expect(collapsed(["/repo", "/Users/me/Notes"])).toEqual({ opened: [], closed: ["/repo", "/Users/me/Notes"] })
  })

  it("forget folders under a root that's gone", () => {
    const folding = { opened: ["/repo/src", "/Users/me/Notes/2026", "/repository/src"], closed: ["/old", "/repo"] }
    expect(foldingFor(folding, ["/repo"])).toEqual({ opened: ["/repo/src"], closed: ["/repo"] })
  })

  it("count a folder as inside itself and its parents only", () => {
    expect(inside("/repo", "/repo")).toBe(true)
    expect(inside("/repo/src/lib.rs", "/repo")).toBe(true)
    expect(inside("/repository", "/repo")).toBe(false)
    expect(inside("/tmp", "/")).toBe(true)
  })
})

describe("a folder's entries", () => {
  it("leave out hidden ones until the tree shows them", () => {
    const entries = [node("src"), node(".env", true), node("README.md")]
    expect(shown(entries, false).map(({ label }) => label)).toEqual(["src", "README.md"])
    expect(shown(entries, true)).toEqual(entries)
  })

  it("are known by their path, or their label when they have none", () => {
    expect(nodeKey(node("src"))).toBe("/repo/src")
    expect(nodeKey({ ...node("and 3 more"), path: null })).toBe("and 3 more")
  })
})

describe("a folder listed again", () => {
  const listed = (labels: readonly string[]) => labels.map((label) => node(label))

  it("keeps what's still there and finds nothing gone when an entry is new", () => {
    expect(goneFrom(listed(["src", "README.md"]), listed(["docs", "src", "README.md"]))).toEqual([])
  })

  it("finds an entry that's gone, leaving the open folders and the selection alone", () => {
    const gone = goneFrom(listed(["src", "a", "README.md"]), listed(["src", "README.md"]))
    expect(gone).toEqual(["/repo/a"])
    const folding = { opened: ["/repo/src"], closed: [] }
    expect(closedGone(folding, gone)).toBe(folding)
    expect(selectionKept("/repo/README.md", gone)).toBe("/repo/README.md")
  })

  it("finds a renamed entry gone under its old name, so a selection on it goes", () => {
    const gone = goneFrom(listed(["plan.md", "src"]), listed(["notes.md", "src"]))
    expect(gone).toEqual(["/repo/plan.md"])
    expect(selectionKept("/repo/plan.md", gone)).toBeNull()
    expect(selectionKept(null, gone)).toBeNull()
  })

  it("shuts a gone folder that was open and everything open inside it", () => {
    const gone = goneFrom(listed(["src", "target"]), listed(["src"]))
    const folding = { opened: ["/repo/src", "/repo/target", "/repo/target/debug"], closed: ["/repo"] }
    expect(closedGone(folding, gone)).toEqual({ opened: ["/repo/src"], closed: ["/repo"] })
    expect(selectionKept("/repo/target/debug/mozaicd", gone)).toBeNull()
  })

  it("counts each folder's changes, and every folder's when the extension restarts", () => {
    const once = changedIn(NOTHING_RELISTED, ["/repo", "/repo/src"])
    const twice = changedIn(once, ["/repo/src"])
    expect(timesChanged(twice, "/repo/src")).toBe(2)
    expect(timesChanged(twice, "/repo")).toBe(1)
    expect(timesChanged(twice, "/repo/docs")).toBe(0)
    const restarted = everyFolderAgain(twice)
    expect(timesChanged(restarted, "/repo/docs")).toBe(1)
    expect(timesChanged(restarted, "/repo/src")).toBe(3)
    expect(timesChanged(restarted, null)).toBe(1)
    expect(timesChanged(NOTHING_RELISTED, "/repo")).toBe(0)
  })
})

describe("a file's icon", () => {
  it("comes from its name, then its type, then a plain page", () => {
    expect(typeOf("browse.rs")).toBe("rs")
    expect(typeOf(".env")).toBe("")
    expect(typeOf(".eslintrc.json")).toBe("json")
    expect(lookOf("Cargo.toml")).toEqual({ shape: "toml", color: "orange" })
    expect(lookOf("lib.rs")).toEqual({ text: "RS", color: "orange" })
    expect(lookOf("Makefile")).toEqual({ shape: "file", color: "faint" })
  })
})

describe("revealing a file", () => {
  const roots = ["/repo", "/repo/crates/inner", "/notes"]

  it("opens each folder between its root and it, keeping what was open", () => {
    const before = { opened: ["/repo/docs"], closed: [] }
    expect(revealedIn(before, roots, "/repo/src/render/view.ts")).toEqual({
      opened: ["/repo/docs", "/repo/src", "/repo/src/render"],
      closed: [],
    })
  })

  it("opens its root again when it was shut", () => {
    expect(revealedIn({ opened: [], closed: ["/repo", "/notes"] }, roots, "/repo/a.rs")).toEqual({
      opened: [],
      closed: ["/notes"],
    })
  })

  it("goes by the innermost root that holds it, and opens nothing twice", () => {
    const once = revealedIn({ opened: [], closed: [] }, roots, "/repo/crates/inner/src/lib.rs")
    expect(once.opened).toEqual(["/repo/crates/inner/src"])
    expect(revealedIn(once, roots, "/repo/crates/inner/src/lib.rs")).toEqual(once)
  })

  it("leaves everything as it was for a file no root holds", () => {
    const before = { opened: ["/repo/src"], closed: ["/notes"] }
    expect(revealedIn(before, roots, "/elsewhere/a.rs")).toBe(before)
    expect(within(roots, "/elsewhere/a.rs")).toBe(false)
    expect(within(roots, "/notes/today.md")).toBe(true)
    expect(within(roots, "/repository/a.rs")).toBe(false)
  })
})

describe("the folder Files offers for a file it doesn't show", () => {
  it("is the repository the file is in", () => {
    expect(folderToAdd("/Users/me/other/src/lib.rs", "/Users/me/other")).toBe("/Users/me/other")
  })

  it("is the file's own folder when it is in no repository", () => {
    expect(folderToAdd("/Users/me/Notes/today.md", null)).toBe("/Users/me/Notes")
    expect(folderToAdd("/todo.md", null)).toBe("/")
  })

  it("ignores a repository that doesn't hold the file", () => {
    expect(folderToAdd("/Users/me/Notes/today.md", "/Users/me/web")).toBe("/Users/me/Notes")
  })

  it("is the folder itself when a folder is revealed", () => {
    expect(folderToAdd("/Users/me/other", "/Users/me/other")).toBe("/Users/me/other")
  })
})
