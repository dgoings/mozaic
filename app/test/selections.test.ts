import { Schema } from "effect"
import { describe, expect, it } from "vitest"
import { SelectionAction } from "../src/generated/mozaic_ui.ts"
import { filled } from "../src/renderer/panelPicture.ts"
import {
  bareSelection,
  entrySelection,
  fileLines,
  headingOf,
  headingText,
  labelled,
  offeredFor,
  pageSelection,
  previewOf,
  shownActions,
  threadStarter,
  trimmedText,
  wholeFile,
} from "../src/renderer/selections.ts"

const action = (label: string, more: { group?: string; bare?: boolean; captures?: boolean } = {}) => ({
  pkg: "me:x",
  value: Schema.decodeUnknownSync(SelectionAction)({ label, request: label, ...more }),
})

describe("an action that takes a picture of the panel", () => {
  const offered = [action("Attach a screenshot", { group: "Agent", bare: true, captures: true })]
  const labels = (selection: Parameters<typeof offeredFor>[1]) =>
    offeredFor(offered, selection).map(({ value }) => value.label)

  it("is offered on a panel, a file, a page, or a block, since the picture is of the panel", () => {
    expect(labels(bareSelection("p", "mozaic:catalog"))).toEqual(["Attach a screenshot"])
    expect(labels(wholeFile("p", "/repo/app.rs"))).toEqual(["Attach a screenshot"])
    expect(labels(entrySelection("p", "mozaic:terminal", "17", "npm test"))).toEqual(["Attach a screenshot"])
  })

  it("is never offered over selected text, where the bar and the menu are about the words", () => {
    expect(labels({ ...bareSelection("p"), text: "hello" })).toEqual([])
  })

  it("starts a selection with no picture", () => {
    expect(bareSelection("p").picture).toBeNull()
  })
})

describe("the words under an action that names the panel", () => {
  it("name the panel you right-clicked, or this panel when it has no name", () => {
    expect(filled("Of {panel}, to Claude in mozaic", "Extensions")).toBe("Of Extensions, to Claude in mozaic")
    expect(filled("Of {panel}", null)).toBe("Of this panel")
    expect(filled("Hand it over", "Extensions")).toBe("Hand it over")
  })
})

describe("what's offered for what you right-clicked", () => {
  const offered = [action("Prompt…", { group: "Agent" }), action("Send feedback…", { group: "Agent", bare: true })]
  const labels = (selection: Parameters<typeof offeredFor>[1]) =>
    offeredFor(offered, selection).map(({ value }) => value.label)

  it("offers every action for text, a file, a page, or a block in a stream", () => {
    const every = ["Prompt…", "Send feedback…"]
    expect(labels({ ...bareSelection("p"), text: "hello" })).toEqual(every)
    expect(labels(wholeFile("p", "/repo/app.rs"))).toEqual(every)
    expect(labels(pageSelection("p", "mozaic:web", "http://localhost:4201/", "Docs", ""))).toEqual(every)
    expect(labels(entrySelection("p", "mozaic:terminal", "17", "npm test"))).toEqual(every)
  })

  it("offers only the bare ones for a panel with nothing in it to point at, or what you right-clicked by its label", () => {
    expect(labels(bareSelection("p", "mozaic:catalog"))).toEqual(["Send feedback…"])
    expect(labels({ ...bareSelection("workspace:1", "mozaic:attention"), title: "Inbox" })).toEqual(["Send feedback…"])
  })

  it("names a title bar's panel by its name when the panel shows nothing else to point at", () => {
    expect(labelled(bareSelection("p", "mozaic:catalog"), "Extensions")).toEqual({
      ...bareSelection("p", "mozaic:catalog"),
      title: "Extensions",
    })
    expect(labelled({ ...bareSelection("p"), title: "Effort" }, "Terminal").title).toBe("Effort")
    expect(labelled(wholeFile("p", "/repo/app.rs"), "app.rs").title).toBeNull()
    expect(labelled(pageSelection("p", "mozaic:web", "http://localhost:4201/", "", ""), "localhost").title).toBeNull()
    expect(labelled(entrySelection("p", "mozaic:terminal", "17", "npm test"), "mozaic").title).toBe("npm test")
    expect(labelled(bareSelection("p"), null).title).toBeNull()
  })

  it("names a page by its address and title, leaving out a title it doesn't have", () => {
    expect(pageSelection("p", "mozaic:web", "http://localhost:4201/", "", "")).toMatchObject({
      url: "http://localhost:4201/",
      title: null,
      about: "mozaic:web",
    })
  })
})

describe("a page's visible text", () => {
  it("stays whole when it's short, trailing blank lines dropped", () => {
    expect(trimmedText("Sign in\nForgot?\n\n  \n")).toBe("Sign in\nForgot?")
  })

  it("keeps its first 10 KB and last 40 KB of lines, saying how many were cut", () => {
    const lines = Array.from({ length: 6000 }, (_, at) => `line ${String(at).padStart(5, "0")}`)
    const kept = trimmedText(lines.join("\n")).split("\n")
    const cut = kept.find((line) => line.startsWith("… "))
    const head = kept.indexOf(cut ?? "")
    const tail = kept.length - head - 1
    expect(kept[0]).toBe("line 00000")
    expect(kept.at(-1)).toBe("line 05999")
    expect(head * 11).toBeLessThanOrEqual(10 * 1024)
    expect(tail * 11).toBeLessThanOrEqual(40 * 1024)
    expect(cut).toBe(`… ${6000 - head - tail} lines cut …`)
  })

  it("cuts inside a line too long for either end", () => {
    const kept = trimmedText("x".repeat(80 * 1024)).split("\n")
    expect(kept[0]).toBe(`${"x".repeat(10 * 1024)}…`)
    expect(kept[1]).toBe("… 1 line cut …")
    expect(kept[2]).toBe(`…${"x".repeat(40 * 1024)}`)
  })
})

describe("what a menu or card says you right-clicked", () => {
  const text = (value: string) => ({ ...bareSelection("p"), text: value })

  it("names a file by its name and the lines picked in it", () => {
    expect(headingOf(fileLines("p", "/repo/src/config.rs", "a\nb\nc", 2, 4))).toEqual({
      name: "config.rs",
      detail: "lines 2–4",
    })
    expect(headingOf(fileLines("p", "/repo/src/config.rs", "a", 7, 7))).toEqual({ name: "config.rs", detail: "line 7" })
    expect(headingOf(wholeFile("p", "/repo/src/config.rs"))).toEqual({ name: "config.rs", detail: null })
  })

  it("names a page by its title and host, a block by its title, and text by how many lines it is", () => {
    expect(headingOf(pageSelection("p", "mozaic:web", "http://localhost:4201/finance", "Finance", ""))).toEqual({
      name: "Finance",
      detail: "localhost:4201",
    })
    expect(headingOf(pageSelection("p", "mozaic:web", "http://localhost:4201/", "", ""))).toEqual({
      name: "localhost:4201",
      detail: null,
    })
    expect(headingOf(entrySelection("p", "mozaic:terminal", "17", "npm test"))).toEqual({
      name: "npm test",
      detail: null,
    })
    expect(headingOf(text("one\ntwo\n"))).toEqual({ name: "Selected text", detail: "2 lines" })
    expect(headingOf(text("one"))).toEqual({ name: "Selected text", detail: null })
  })

  it("has no heading for a panel with nothing in it to point at", () => {
    expect(headingOf(bareSelection("p", "mozaic:catalog"))).toBeNull()
  })

  it("names what you right-clicked by its label, and selected text in it as text", () => {
    const labelled = { ...bareSelection("workspace:1"), title: "Left rail" }
    expect(headingOf(labelled)).toEqual({ name: "Left rail", detail: null })
    expect(headingOf({ ...labelled, text: "one" })).toEqual({ name: "Selected text", detail: null })
  })

  it("joins a heading's name and detail for a chip", () => {
    expect(headingText({ name: "config.rs", detail: "lines 2–4" })).toBe("config.rs · lines 2–4")
    expect(headingText({ name: "npm test", detail: null })).toBe("npm test")
  })

  it("previews the first four lines of what you selected, and nothing when it's only a place", () => {
    expect(previewOf(text("1\n2\n3\n4\n5\n6"))).toBe("1\n2\n3\n4\n…")
    expect(previewOf(text("only\n\n"))).toBe("only")
    expect(previewOf(wholeFile("p", "/repo/app.rs"))).toBeNull()
  })
})

describe("actions you hid", () => {
  it("leaves out the actions named in Hidden actions, whatever their case or spaces", () => {
    const offered = [action("Copy as context"), action("Add as context"), action("Prompt…")]
    expect(shownActions(offered, [" copy as context", "ADD AS CONTEXT"]).map(({ value }) => value.label)).toEqual([
      "Prompt…",
    ])
    expect(shownActions(offered, [])).toEqual(offered)
  })
})

describe("the key that starts a thread", () => {
  const thread = {
    pkg: "mozaic:threads",
    value: Schema.decodeUnknownSync(SelectionAction)({ label: "Start a thread…", request: "start-thread", bare: true }),
  }
  const offered = [action("Prompt…", { group: "Agent" }), thread]
  const selected = { ...bareSelection("p"), text: "resolve_path" }

  it("starts it on the words selected, with the threads extension's own action", () => {
    expect(threadStarter(offered, selected)).toBe(thread)
  })

  it("starts nothing without words, or when threads isn't there to offer it", () => {
    expect(threadStarter(offered, bareSelection("p"))).toBeUndefined()
    expect(threadStarter(offered, { ...bareSelection("p"), text: "  \n" })).toBeUndefined()
    expect(threadStarter([action("Start a thread…")], selected)).toBeUndefined()
  })
})
