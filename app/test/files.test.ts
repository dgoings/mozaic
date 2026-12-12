import { describe, expect, it } from "vitest"
import {
  codePath,
  codeSpot,
  fileName,
  fileType,
  folderOf,
  imageType,
  linkedPath,
  linkedText,
  looksLikePath,
} from "../src/renderer/files.ts"

describe("file panels", () => {
  it("name a panel by its file", () => {
    expect(fileName("/Users/me/source/mozaic/plan.md")).toBe("plan.md")
  })

  it("know a file's type by its last extension, in lowercase", () => {
    expect(fileType("/data/People.CSV")).toBe("csv")
    expect(fileType("/data/archive.tar.gz")).toBe("gz")
    expect(fileType("/src/Makefile")).toBe("")
  })

  it("knows an image's type by its name, so it can be shown", () => {
    expect(imageType("/notes/diagram.png")).toBe("image/png")
    expect(imageType("/notes/Photo.JPG")).toBe("image/jpeg")
    expect(imageType("/notes/flow.svg")).toBe("image/svg+xml")
    expect(imageType("/notes/plan.md")).toBeUndefined()
    expect(imageType("/notes/README")).toBeUndefined()
  })

  it("follows a link to a file beside the doc, and leaves web links and anchors alone", () => {
    const from = folderOf("/notes/plan.md")
    expect(linkedPath("todo.md", from)).toBe("/notes/todo.md")
    expect(linkedPath("../src/app%20main.rs", from)).toBe("/src/app main.rs")
    expect(linkedPath("/etc/hosts", from)).toBe("/etc/hosts")
    expect(linkedPath("file:///tmp/x.md", from)).toBe("/tmp/x.md")
    expect(linkedPath("https://example.com/a.md", from)).toBeNull()
    expect(linkedPath("mailto:me@example.com", from)).toBeNull()
    expect(linkedPath("#later", from)).toBeNull()
  })

  it("reads a path Claude writes in code, with its line, from the turn's folder or home", () => {
    expect(codePath("src/app.rs:48", "/work", "/Users/me")).toEqual({ path: "/work/src/app.rs", line: 48 })
    expect(codePath("src/app.rs:48:7", "/work", "/Users/me")).toEqual({ path: "/work/src/app.rs", line: 48 })
    expect(codePath("app.toml", "/work/", "/Users/me")).toEqual({ path: "/work/app.toml", line: null })
    expect(codePath("~/notes/plan.md", "/work", "/Users/me")).toEqual({ path: "/Users/me/notes/plan.md", line: null })
    expect(codePath("/etc/hosts", "/work", "/Users/me")).toEqual({ path: "/etc/hosts", line: null })
    expect(codePath("https://example.com/a.rs", "/work", "/Users/me")).toBeNull()
  })

  it("keeps the path as written so the agent can look for it", () => {
    expect(codeSpot("src/app.rs:48", "/Users/me")).toEqual({ path: "src/app.rs", line: 48 })
    expect(codeSpot("~/notes/plan.md", "/Users/me")).toEqual({ path: "/Users/me/notes/plan.md", line: null })
    expect(codeSpot("settings-radio-row.component.ts", "/Users/me")).toEqual({
      path: "settings-radio-row.component.ts",
      line: null,
    })
    expect(codeSpot("https://example.com/a.rs", "/Users/me")).toBeNull()
    expect(linkedText("../src/app%20main.rs#L4")).toBe("../src/app main.rs")
    expect(linkedText("file:///tmp/x.md?plain=1")).toBe("/tmp/x.md")
    expect(linkedText("https://example.com/a.md")).toBeNull()
    expect(linkedText("#later")).toBeNull()
  })

  it("don't take a git ref for a path, but keep real files and folders", () => {
    for (const ref of [
      "origin/main",
      "upstream/x",
      "origin/feature/tune",
      "refs/heads/main",
      "remotes/origin/x",
      "HEAD~1",
    ])
      expect(looksLikePath(ref), ref).toBe(false)
    for (const path of [
      "extensions/agent/",
      "extensions/agent/src/x.rs",
      "origin/main.rs",
      "origin/",
      "app.toml",
      "~/notes/plan.md",
      "settings-radio-row.component.ts:12",
      "src/refs/a",
    ])
      expect(looksLikePath(path), path).toBe(true)
    expect(looksLikePath("two words.md")).toBe(false)
  })
})
