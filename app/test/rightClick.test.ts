// @vitest-environment jsdom
import { describe, expect, it } from "vitest"
import type { Selection } from "../src/generated/mozaic_ui.ts"
import { type MenuChoice, notOffered, pageMenuAt, plainMenu } from "../src/renderer/textMenu.ts"

const run = () => {}

const rightClicked = (html: string, offered: readonly MenuChoice[], workspace: string | null = "workspace:1") => {
  document.body.innerHTML = html
  getSelection()?.removeAllRanges()
  const target = document.getElementById("clicked") as Element
  const selected = document.getElementById("selected")
  if (selected) getSelection()?.selectAllChildren(selected)
  const asked: Selection[] = []
  const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 40, clientY: 60 })
  Object.defineProperty(event, "target", { value: target })
  const menu = plainMenu(event, workspace, (selection) => {
    asked.push(selection)
    return offered
  })
  return { menu, asked }
}

const agent = [{ label: "Agent", choices: [{ label: "Send feedback…", run }] }]

describe("right-clicking with nothing selected", () => {
  it("offers what the panel's title bar would, about the extension that drew what you clicked and named by it", () => {
    const { menu, asked } = rightClicked(
      `<div data-panel="p1"><div data-about="mozaic:agent"><span id="clicked">Effort</span></div></div>`,
      agent,
    )
    expect(menu?.label).toBe("Actions for Effort")
    expect(menu?.at).toEqual({ x: 40, y: 60 })
    expect(menu?.items.map((item) => item.kind)).toEqual(["submenu"])
    expect(asked).toEqual([expect.objectContaining({ panel: "p1", about: "mozaic:agent", text: "", title: "Effort" })])
  })

  it("shows nothing when no extension offers an action without a selection", () => {
    expect(rightClicked(`<div data-panel="p1"><span id="clicked">Effort</span></div>`, []).menu).toBeNull()
  })

  it("outside a panel, is about the workspace in front and names what you clicked and the extension that drew it", () => {
    const { menu, asked } = rightClicked(
      `<nav aria-label="Left rail"><button data-about="mozaic:attention" aria-label="Inbox, 3"><span id="clicked"></span></button></nav>`,
      agent,
    )
    expect(menu?.label).toBe("Actions for Inbox, 3")
    expect(asked).toEqual([
      expect.objectContaining({ panel: "workspace:1", about: "mozaic:attention", text: "", title: "Inbox, 3" }),
    ])
  })

  it("is about Mozaic's window when no extension drew what you clicked", () => {
    const { asked } = rightClicked(`<nav aria-label="Left rail"><span id="clicked"></span></nav>`, agent)
    expect(asked).toEqual([expect.objectContaining({ panel: "workspace:1", about: null, title: "Left rail" })])
  })

  it("names the file when you click inside one", () => {
    const { asked } = rightClicked(
      `<div data-panel="p1"><div data-path="/repo/a.rs"><span id="clicked">fn main</span></div></div>`,
      agent,
    )
    expect(asked).toEqual([expect.objectContaining({ panel: "p1", path: "/repo/a.rs" })])
  })

  it("names the panel's file when you click its cover", () => {
    const { asked } = rightClicked(
      `<div data-panel="p1"><div data-path="/repo/a.rs"></div><div id="clicked" class="tp-shield"></div></div>`,
      agent,
    )
    expect(asked).toEqual([expect.objectContaining({ panel: "p1", path: "/repo/a.rs" })])
  })

  it("names a tab's panel", () => {
    const { asked } = rightClicked(`<span data-tab="p2"><button id="clicked">Notes</button></span>`, agent)
    expect(asked).toEqual([expect.objectContaining({ panel: "p2", title: "Notes" })])
  })

  it("names what you clicked by what holds it when its own text is too long to be a label", () => {
    const { asked } = rightClicked(
      `<section data-panel="p1" aria-label="Terminal"><p id="clicked">${"output ".repeat(20)}</p></section>`,
      agent,
    )
    expect(asked).toEqual([expect.objectContaining({ panel: "p1", title: "Terminal" })])
  })

  it("shows nothing outside a panel with no workspace open", () => {
    const { menu, asked } = rightClicked(`<span id="clicked">Effort</span>`, agent, null)
    expect(menu).toBeNull()
    expect(asked).toEqual([])
  })
})

describe("right-clicking text or a field", () => {
  it("offers the bare actions under the edits in a field with nothing selected", () => {
    const { menu, asked } = rightClicked(`<div data-panel="p1"><input id="clicked" /></div>`, agent)
    expect(menu?.label).toBe("Text")
    expect(menu?.items.map((item) => item.kind)).toEqual([
      "edit",
      "edit",
      "edit",
      "separator",
      "edit",
      "separator",
      "submenu",
    ])
    expect(asked).toEqual([expect.objectContaining({ panel: "p1", text: "" })])
  })

  it("offers what's selected outside a panel, about the workspace in front", () => {
    const { menu, asked } = rightClicked(
      `<section data-about="mozaic:attention"><p id="selected"><span id="clicked">Approve the plan?</span></p></section>`,
      agent,
    )
    expect(menu?.label).toBe("Text")
    expect(asked).toEqual([
      expect.objectContaining({ panel: "workspace:1", about: "mozaic:attention", text: "Approve the plan?" }),
    ])
  })
})

describe("every menu you right-click", () => {
  const other = { label: "Copy link", run }

  it("adds what you right-clicked's actions, leaving out a group it already offers", () => {
    const clicked = [...agent, other]
    expect(notOffered(clicked, [])).toEqual(clicked)
    expect(notOffered(clicked, [{ label: "Agent", choices: [{ label: "Prompt…", run }] }])).toEqual([other])
    expect(notOffered([], agent)).toEqual([])
  })
})

describe("right-clicking a web page", () => {
  it("opens the menu at the pointer, which the page gives in the window's points whatever the panel's place or the canvas's zoom", () => {
    expect(pageMenuAt({ x: 400, y: 200 }, 1)).toEqual({ x: 400, y: 200 })
  })

  it("scales the pointer down by the window's zoom", () => {
    expect(pageMenuAt({ x: 475, y: 225 }, 1.25)).toEqual({ x: 380, y: 180 })
  })
})
