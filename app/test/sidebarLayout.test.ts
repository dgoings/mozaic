import { describe, expect, it } from "vitest"
import {
  clampedShare,
  draggedShare,
  FRESH_STATE,
  isShown,
  pairShown,
  paneToggled,
  paneToggling,
  railButton,
  railNumbered,
  railPressed,
  revealed,
  type SidebarState,
  shared,
  splitEnded,
  tabClosed,
  tabPressed,
  tabStripShown,
  titleClicked,
} from "../src/renderer/sidebarLayout.ts"

const OPEN = ["a", "b", "c"]

const showing = (shown: string | null, split: string | null = null, hidden = false): SidebarState => ({
  ...FRESH_STATE,
  right: { shown, split, share: 0.5, hidden },
})

describe("tabs", () => {
  it("shows the first open app until one is picked", () => {
    expect(pairShown(FRESH_STATE.right, OPEN)).toEqual({ upper: "a", lower: null })
    expect(pairShown(showing("zzz").right, OPEN)).toEqual({ upper: "a", lower: null })
  })

  it("shows a closed app's tab when its rail button opens it", () => {
    const press = railPressed("tabs", showing("a"), "right", ["a"], "b", false)
    expect(press.change).toBe("open")
    expect(press.state.right).toMatchObject({ shown: "b", split: null, hidden: false })
  })

  it("shows an open app that is not showing instead of closing it", () => {
    const press = railPressed("tabs", showing("a"), "right", OPEN, "c", false)
    expect(press.change).toBe("none")
    expect(press.state.right.shown).toBe("c")
  })

  it("hides the sidebar on the app that is showing, and brings it back as it was", () => {
    const split = showing("a", "b")
    const hidden = railPressed("tabs", split, "right", OPEN, "a", false)
    expect(hidden.state.right).toMatchObject({ shown: "a", split: "b", hidden: true })
    const back = railPressed("tabs", hidden.state, "right", OPEN, "a", false)
    expect(back.state.right).toMatchObject({ shown: "a", split: "b", hidden: false })
  })

  it("hides the sidebar on the lower app of a split too", () => {
    const press = railPressed("tabs", showing("a", "b"), "right", OPEN, "b", false)
    expect(press.state.right.hidden).toBe(true)
  })

  it("shows another app when its button brings a hidden sidebar back", () => {
    const press = railPressed("tabs", showing("a", "b", true), "right", OPEN, "c", false)
    expect(press.state.right).toMatchObject({ shown: "c", split: null, hidden: false })
  })

  it("splits under the showing app on an option press", () => {
    const press = railPressed("tabs", showing("a"), "right", OPEN, "c", true)
    expect(press.state.right).toMatchObject({ shown: "a", split: "c" })
    expect(tabPressed(press.state, "right", OPEN, "b", true).right).toMatchObject({ shown: "a", split: "b" })
  })

  it("splits a closed app as it opens", () => {
    const press = railPressed("tabs", showing("a"), "right", ["a"], "b", true)
    expect(press.change).toBe("open")
    expect(press.state.right).toMatchObject({ shown: "a", split: "b" })
  })

  it("does nothing on an option press of an app already showing", () => {
    const state = showing("a", "b")
    expect(railPressed("tabs", state, "right", OPEN, "a", true).state).toBe(state)
    expect(tabPressed(state, "right", OPEN, "b", true)).toBe(state)
  })

  it("goes back to one app on a plain tab press", () => {
    expect(tabPressed(showing("a", "b"), "right", OPEN, "b", false).right).toMatchObject({ shown: "b", split: null })
    expect(tabPressed(showing("a", "b"), "right", OPEN, "a", false).right).toMatchObject({ shown: "a", split: null })
  })

  it("shows the neighbor of a closed showing tab", () => {
    expect(tabClosed(showing("b"), "right", OPEN, "b").right.shown).toBe("c")
    expect(tabClosed(showing("c"), "right", OPEN, "c").right.shown).toBe("b")
    expect(tabClosed(showing("a"), "right", OPEN, "a").right.shown).toBe("b")
  })

  it("ends a split when either of its apps closes", () => {
    expect(tabClosed(showing("a", "b"), "right", OPEN, "b").right.split).toBeNull()
    expect(tabClosed(showing("a", "b"), "right", OPEN, "a").right).toMatchObject({ shown: "b", split: null })
  })

  it("shows a hidden sidebar again once its last app closes", () => {
    const closed = tabClosed(showing("a", null, true), "right", ["a"], "a")
    expect(closed.right).toMatchObject({ shown: null, hidden: false })
  })

  it("ends a split without closing its app", () => {
    expect(splitEnded(showing("a", "b"), "right").right).toMatchObject({ shown: "a", split: null })
  })

  it("marks only the apps showing as pressed", () => {
    const state = showing("a", "b")
    expect(["a", "b", "c"].map((app) => isShown("tabs", state, "right", OPEN, app))).toEqual([true, true, false])
    expect(isShown("tabs", showing("a", "b", true), "right", OPEN, "a")).toBe(false)
    expect(isShown("tabs", state, "right", OPEN, "gone")).toBe(false)
  })

  it("keeps each side's state to itself", () => {
    const press = railPressed("tabs", FRESH_STATE, "left", OPEN, "b", false)
    expect(press.state.right).toBe(FRESH_STATE.right)
  })
})

describe("folding", () => {
  it("opens a closed app unfolded", () => {
    const folded = { ...FRESH_STATE, folded: ["b"] }
    const press = railPressed("folding", folded, "right", ["a"], "b", false)
    expect(press).toMatchObject({ change: "open", state: { folded: [] } })
  })

  it("folds an unfolded app and unfolds a folded one", () => {
    const folded = railPressed("folding", FRESH_STATE, "right", OPEN, "b", false)
    expect(folded).toMatchObject({ change: "none", state: { folded: ["b"] } })
    expect(isShown("folding", folded.state, "right", OPEN, "b")).toBe(false)
    expect(railPressed("folding", folded.state, "right", OPEN, "b", false).state.folded).toEqual([])
  })

  it("treats an option press as a plain press", () => {
    expect(railPressed("folding", FRESH_STATE, "right", OPEN, "b", true)).toEqual(
      railPressed("folding", FRESH_STATE, "right", OPEN, "b", false),
    )
  })

  it("folds and unfolds on a title click", () => {
    expect(titleClicked(titleClicked(FRESH_STATE, "a"), "a").folded).toEqual([])
    expect(titleClicked(FRESH_STATE, "a").folded).toEqual(["a"])
  })

  it("unfolds an app and brings a hidden sidebar back when its button is pressed", () => {
    const hidden = { ...paneToggled({ ...FRESH_STATE, folded: ["b"] }, "right", OPEN) }
    const press = railPressed("folding", hidden, "right", OPEN, "b", false)
    expect(press.state).toMatchObject({ folded: [], right: { hidden: false } })
  })
})

describe("stack", () => {
  it("opens a closed app and closes an open one", () => {
    expect(railPressed("stack", FRESH_STATE, "right", ["a"], "b", false).change).toBe("open")
    expect(railPressed("stack", FRESH_STATE, "right", OPEN, "b", false).change).toBe("close")
  })

  it("treats an option press as a plain press", () => {
    expect(railPressed("stack", FRESH_STATE, "right", OPEN, "b", true).change).toBe("close")
  })

  it("shows a hidden sidebar before it closes anything", () => {
    const hidden = paneToggled(FRESH_STATE, "right", OPEN)
    const press = railPressed("stack", hidden, "right", OPEN, "b", false)
    expect(press).toMatchObject({ change: "none", state: { right: { hidden: false } } })
  })
})

describe("showing an app from the palette or a link", () => {
  it("shows an open tab without closing anything", () => {
    const press = revealed("tabs", showing("a"), "right", OPEN, "c")
    expect(press).toMatchObject({ change: "none", state: { right: { shown: "c" } } })
  })

  it("leaves a split alone when its app is already showing", () => {
    const state = showing("a", "b")
    expect(revealed("tabs", state, "right", OPEN, "b").state).toBe(state)
  })

  it("opens a closed app and brings a hidden sidebar back", () => {
    const press = revealed("tabs", showing("a", null, true), "right", ["a"], "b")
    expect(press).toMatchObject({ change: "open", state: { right: { shown: "b", hidden: false } } })
  })

  it("unfolds in folding and changes nothing else in stack", () => {
    const folded = { ...FRESH_STATE, folded: ["b"] }
    expect(revealed("folding", folded, "right", OPEN, "b").state.folded).toEqual([])
    expect(revealed("stack", FRESH_STATE, "right", OPEN, "b")).toEqual({ state: FRESH_STATE, change: "none" })
  })
})

describe("hiding a sidebar", () => {
  it("toggles it, and leaves an empty sidebar alone", () => {
    const hidden = paneToggled(FRESH_STATE, "left", OPEN)
    expect(hidden.left.hidden).toBe(true)
    expect(paneToggled(hidden, "left", OPEN).left.hidden).toBe(false)
    expect(paneToggled(FRESH_STATE, "left", [])).toBe(FRESH_STATE)
  })
})

describe("the divider", () => {
  it("keeps both parts on screen", () => {
    expect(clampedShare(0)).toBe(0.15)
    expect(clampedShare(2)).toBe(0.85)
    expect(shared(FRESH_STATE, "left", 0.3).left.share).toBe(0.3)
  })

  it("follows the pointer within the sidebar", () => {
    expect(draggedShare(100, 400, 300)).toBe(0.5)
    expect(draggedShare(100, 0, 300)).toBe(0.5)
  })
})

describe("rail keys", () => {
  it("counts the left rail's buttons, then the right rail's", () => {
    expect([1, 2, 3, 4, 5].map((n) => railButton(["w", "x"], ["y", "z"], n))).toEqual(["w", "x", "y", "z", undefined])
  })

  it("names no button before the first", () => {
    expect(railButton(["w"], [], 0)).toBeUndefined()
  })

  it("reads the menu commands", () => {
    expect(railNumbered("show-rail-3")).toBe(3)
    expect(railNumbered("show-rail-0")).toBeNull()
    expect(railNumbered("workspace-3")).toBeNull()
    expect(paneToggling("toggle-left-sidebar")).toBe("left")
    expect(paneToggling("toggle-right-sidebar")).toBe("right")
    expect(paneToggling("close")).toBeNull()
  })
})

describe("the tab strip", () => {
  it("shows only in tabs, and only once two apps are open", () => {
    expect(tabStripShown("tabs", [])).toBe(false)
    expect(tabStripShown("tabs", ["a"])).toBe(false)
    expect(tabStripShown("tabs", ["a", "b"])).toBe(true)
    expect(tabStripShown("folding", ["a", "b"])).toBe(false)
    expect(tabStripShown("stack", ["a", "b"])).toBe(false)
  })
})
