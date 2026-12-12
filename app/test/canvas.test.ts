// @vitest-environment jsdom
import { describe, expect, it } from "vitest"
import {
  arranged,
  besideOf,
  between,
  chipOf,
  clearOf,
  clearSpot,
  cycled,
  edgeSnapped,
  fitAll,
  folded,
  folder,
  frameOf,
  freshSpread,
  grabbed,
  grouped,
  mostTouched,
  moved,
  nearby,
  nearestFree,
  nextPlace,
  nudged,
  overlap,
  ownerOf,
  PANEL_SIZE,
  pulled,
  readingOrder,
  reshaped,
  resized,
  restored,
  SMALLEST,
  STARTING_CAMERA,
  shown,
  shownWith,
  snapDefaulted,
  snapped,
  spreadSpot,
  stored,
  stretched,
  TITLE_H,
  toFront,
  touched,
  toWorld,
  under,
  viewCenter,
  wheelPan,
  wheelZoom,
  zoomAround,
} from "../src/renderer/canvas.ts"

describe("the canvas", () => {
  it("frames a group around its panels, with room for its header, and folds it to a chip", () => {
    const frame = frameOf([
      { x: 0, y: 100, w: 400, h: 300 },
      { x: 500, y: 0, w: 200, h: 200 },
    ])
    expect(frame).toEqual({ x: -14, y: -40, w: 728, h: 454 })
    expect(frame && chipOf(frame)).toEqual({ x: -14, y: -40, w: 260, h: 40 })
    expect(frameOf([])).toBeUndefined()
  })

  it("brings panels to the front in the order they were stacked, after any never stacked", () => {
    expect(toFront(["a", "b", "c", "d"], ["c", "a"])).toEqual(["b", "d", "a", "c"])
    expect(toFront(["a", "b"], ["z", "a"])).toEqual(["b", "z", "a"])
    expect(toFront([], ["x"])).toEqual(["x"])
  })

  it("puts a panel joining a group under its frame, and one leaving clear of every panel", () => {
    const panel = { x: 900, y: 300, w: 400, h: 200 }
    expect(under({ x: -14, y: -40, w: 728, h: 454 }, panel)).toEqual({ x: 0, y: 428, w: 400, h: 200 })
    expect(clearOf([{ x: 0, y: 0, w: 1000, h: 100 }, panel], panel)).toEqual({ x: 1340, y: 300, w: 400, h: 200 })
    expect(clearOf([], panel)).toBe(panel)
  })

  it("hides a folded group's panels and keeps a frame only for groups with panels here", () => {
    const rects = new Map([
      ["a", { x: 0, y: 40, w: 100, h: 100 }],
      ["b", { x: 200, y: 40, w: 100, h: 100 }],
      ["c", { x: 400, y: 40, w: 100, h: 100 }],
    ])
    const groups = [
      { group: "open", panels: ["a"] },
      { group: "folded", panels: ["b", "c"] },
      { group: "elsewhere", panels: ["z"] },
    ]
    const { frames, visible } = grouped(groups, new Set(["folded"]), rects)
    expect([...visible.keys()]).toEqual(["a"])
    expect(frames.get("open")).toEqual({ x: -14, y: 0, w: 128, h: 154 })
    expect(frames.get("folded")).toEqual({ x: 186, y: 0, w: 260, h: 40 })
    expect(frames.has("elsewhere")).toBe(false)
  })

  it("groups the panels a box touches, joining the group it overlaps most", () => {
    const box = between({ x: 300, y: 250 }, { x: 50, y: 50 })
    expect(box).toEqual({ x: 50, y: 50, w: 250, h: 200 })
    const rects = new Map([
      ["a", { x: 0, y: 0, w: 100, h: 100 }],
      ["b", { x: 200, y: 200, w: 100, h: 100 }],
      ["c", { x: 400, y: 0, w: 100, h: 100 }],
    ])
    expect(touched(box, rects)).toEqual(["a", "b"])
    expect(mostTouched(box, rects)).toBe("b")
    expect(mostTouched({ x: 1000, y: 1000, w: 10, h: 10 }, rects)).toBeUndefined()
  })

  it("brings a panel into view only when it isn't, centered if it fits and from its corner if not", () => {
    const camera = { x: 0, y: 0, zoom: 1 }
    const viewport = { w: 1000, h: 800 }
    const inside = { x: 100, y: 100, w: 400, h: 300 }
    expect(shown(camera, inside, viewport)).toBe(camera)
    const away = { x: 3000, y: -900, w: 400, h: 300 }
    expect(shown(camera, away, viewport)).toEqual({ x: 500 - 3200, y: 400 + 750, zoom: 1 })
    const big = { x: 0, y: 2000, w: 2000, h: 300 }
    expect(shown({ ...camera, zoom: 0.5 }, big, viewport)).toEqual({ x: 0, y: 400 - 1075, zoom: 0.5 })
    expect(shown(camera, big, viewport)).toEqual({ x: 40, y: 400 - 2150, zoom: 1 })
  })

  it("brings a panel into view with the one it came from when both fit, and alone when they don't, never changing the zoom", () => {
    const camera = { x: 0, y: 0, zoom: 1 }
    const viewport = { w: 1000, h: 800 }
    const sketch = { x: 100, y: 100, w: 400, h: 300 }
    const near = { x: 600, y: 400, w: 300, h: 300 }
    const both = shownWith({ ...camera, x: -450 }, near, [sketch], viewport)
    expect(both.zoom).toBe(1)
    for (const rect of [sketch, near]) {
      expect(both.x + rect.x).toBeGreaterThanOrEqual(0)
      expect(both.x + rect.x + rect.w).toBeLessThanOrEqual(viewport.w)
    }
    const far = { x: 3000, y: 100, w: 400, h: 300 }
    expect(shownWith(camera, far, [sketch], viewport)).toEqual(shown(camera, far, viewport))
    expect(shownWith({ ...camera, zoom: 0.4 }, far, [sketch], viewport).zoom).toBe(0.4)
  })

  it("zooms around the cursor, keeping what's under it in place, within its limits", () => {
    const camera = { x: 100, y: 50, zoom: 1 }
    const point = { x: 400, y: 300 }
    const zoomed = zoomAround(camera, 2, point)
    expect(zoomed.zoom).toBe(2)
    expect(toWorld(zoomed, point)).toEqual(toWorld(camera, point))
    expect(zoomAround(camera, 100, point).zoom).toBe(4)
    expect(zoomAround(camera, 0.001, point).zoom).toBe(0.1)
  })

  it("moves a steady distance per wheel event, however fast the wheel spins", () => {
    const camera = { x: 0, y: 0, zoom: 1 }
    expect(wheelPan(camera, { deltaX: 0, deltaY: 12, deltaMode: 0 })).toEqual({ x: 0, y: -12, zoom: 1 })
    expect(wheelPan(camera, { deltaX: -300, deltaY: 900, deltaMode: 0 })).toEqual({ x: 40, y: -40, zoom: 1 })
    expect(wheelPan(camera, { deltaX: 0, deltaY: 1, deltaMode: 1 })).toEqual({ x: 0, y: -16, zoom: 1 })
    const once = wheelZoom(camera, { deltaX: 0, deltaY: -20, deltaMode: 0 }, { x: 0, y: 0 }).zoom
    expect(wheelZoom(camera, { deltaX: 0, deltaY: -2000, deltaMode: 0 }, { x: 0, y: 0 }).zoom).toBe(once)
    expect(once).toBeCloseTo(Math.exp(0.2))
  })

  it("fits every panel in view, never past 100%", () => {
    const rects = [
      { x: 0, y: 0, w: 400, h: 300 },
      { x: 1600, y: 600, w: 400, h: 300 },
    ]
    const camera = fitAll(rects, { w: 1080, h: 540 })
    expect(camera.zoom).toBeCloseTo(0.5)
    expect(camera.x).toBeCloseTo(40)
    expect(camera.y).toBeCloseTo(45)
    expect(fitAll([{ x: 0, y: 0, w: 100, h: 100 }], { w: 1000, h: 1000 }).zoom).toBe(1)
    expect(fitAll([], { w: 1000, h: 1000 })).toEqual(STARTING_CAMERA)
  })

  it("places a new panel to the right of the others, and unplaced ones the same way", () => {
    expect(nextPlace([])).toEqual({ x: 0, y: 0, ...PANEL_SIZE })
    expect(nextPlace([{ x: 10, y: 20, w: 300, h: 200 }])).toEqual({ x: 350, y: 20, ...PANEL_SIZE })
    const rects = arranged(["a", "b"], [{ panel: "a", x: 10, y: 20, w: 300, h: 200 }])
    expect(rects.get("a")).toEqual({ x: 10, y: 20, w: 300, h: 200 })
    expect(rects.get("b")).toEqual({ x: 350, y: 20, ...PANEL_SIZE })
  })

  it("moves and resizes in world units at any zoom, never below the smallest panel", () => {
    const rect = { x: 0, y: 0, w: 400, h: 300 }
    expect(moved(rect, { x: 50, y: -20 }, 0.5)).toEqual({ x: 100, y: -40, w: 400, h: 300 })
    expect(resized(rect, { x: 100, y: 100 }, 2)).toEqual({ x: 0, y: 0, w: 450, h: 350 })
    expect(resized(rect, { x: -1000, y: -1000 }, 1)).toEqual({ x: 0, y: 0, ...SMALLEST })
  })

  it("snaps a moved panel's edges to its neighbours' edges: aligned, flush, or one gap apart", () => {
    const other = { x: 500, y: 0, w: 300, h: 200 }
    const mine = { x: 0, y: 400, w: 200, h: 100 }
    expect(edgeSnapped({ ...mine, x: 505 }, "move", [other], 10, 1).rect).toEqual({ ...mine, x: 500 })
    expect(edgeSnapped({ ...mine, x: 303 }, "move", [other], 10, 1).rect).toEqual({ ...mine, x: 300 })
    expect(edgeSnapped({ ...mine, x: 292 }, "move", [other], 10, 1).rect).toEqual({ ...mine, x: 290 })
    expect(edgeSnapped({ ...mine, x: 803 }, "move", [other], 10, 1).rect).toEqual({ ...mine, x: 800 })
    expect(edgeSnapped({ ...mine, x: 808 }, "move", [other], 10, 1).rect).toEqual({ ...mine, x: 810 })
    expect(edgeSnapped({ ...mine, y: 208 }, "move", [other], 10, 1).rect).toEqual({ ...mine, y: 210 })
  })

  it("leaves a panel more than eight screen pixels away alone, and scales the eight by zoom", () => {
    const other = { x: 500, y: 0, w: 300, h: 200 }
    const far = { x: 520, y: 400, w: 200, h: 100 }
    expect(edgeSnapped(far, "move", [other], 10, 1)).toEqual({ rect: far, guides: [] })
    const near = { ...far, x: 515 }
    expect(edgeSnapped(near, "move", [other], 10, 1).rect).toEqual(near)
    expect(edgeSnapped(near, "move", [other], 10, 0.5).rect).toEqual({ ...near, x: 500 })
    expect(edgeSnapped(near, "move", [other], 10, 2).rect).toEqual(near)
  })

  it("snaps only the right and bottom edges of a resized panel, and says where the guides go", () => {
    const other = { x: 500, y: 0, w: 300, h: 200 }
    const mine = { x: 502, y: 100, w: 295, h: 97 }
    const result = edgeSnapped(mine, "resize", [other], 10, 1)
    expect(result.rect).toEqual({ x: 502, y: 100, w: 298, h: 100 })
    expect(result.guides).toEqual([
      { axis: "x", at: 800, from: 0, to: 200 },
      { axis: "y", at: 200, from: 500, to: 800 },
    ])
  })

  it("compares only the panels in view, never the one being dragged", () => {
    const rects = new Map([
      ["me", { x: 0, y: 0, w: 100, h: 100 }],
      ["here", { x: 400, y: 300, w: 100, h: 100 }],
      ["edge", { x: 950, y: 0, w: 200, h: 100 }],
      ["gone", { x: 5000, y: 0, w: 100, h: 100 }],
    ])
    const found = nearby(rects, "me", { x: 0, y: 0, zoom: 1 }, { w: 1000, h: 800 })
    expect(found).toEqual([rects.get("here"), rects.get("edge")])
    expect(nearby(rects, "me", { x: -4900, y: 0, zoom: 1 }, { w: 1000, h: 800 })).toEqual([rects.get("gone")])
  })

  it("is exactly a move or a resize with no neighbours to snap to", () => {
    const rect = { x: 3, y: 4, w: 400, h: 300 }
    const by = { x: 37, y: -21 }
    expect(reshaped(rect, by, 0.5, "move", undefined)).toEqual({ rect: moved(rect, by, 0.5), guides: [] })
    expect(reshaped(rect, by, 2, "resize", undefined)).toEqual({ rect: resized(rect, by, 2), guides: [] })
    expect(reshaped(rect, by, 1, "move", { others: [], gap: 10 })).toEqual({ rect: moved(rect, by, 1), guides: [] })
  })

  it("resizes from any edge or corner, keeping the opposite side where it was", () => {
    const rect = { x: 100, y: 100, w: 400, h: 300 }
    expect(pulled("right")(rect, { x: 50, y: 70 }, 1)).toEqual({ ...rect, w: 450 })
    expect(pulled("bottom")(rect, { x: 50, y: 70 }, 1)).toEqual({ ...rect, h: 370 })
    expect(pulled("left")(rect, { x: -50, y: 70 }, 1)).toEqual({ x: 50, y: 100, w: 450, h: 300 })
    expect(pulled("top")(rect, { x: 50, y: 40 }, 2)).toEqual({ x: 100, y: 120, w: 400, h: 280 })
    expect(pulled("top-right")(rect, { x: 20, y: -30 }, 1)).toEqual({ x: 100, y: 70, w: 420, h: 330 })
    expect(pulled("bottom-left")(rect, { x: 20, y: -30 }, 1)).toEqual({ x: 120, y: 100, w: 380, h: 270 })
    expect(pulled("top-left")(rect, { x: 1000, y: 1000 }, 1)).toEqual({ x: 340, y: 300, ...SMALLEST })
    expect(pulled("bottom-right")(rect, { x: 10, y: 10 }, 1)).toEqual(resized(rect, { x: 10, y: 10 }, 1))
  })

  it("drags from a handle, even one that's a button, but not from a button or field inside it", () => {
    const panel = document.createElement("section")
    const header = panel.appendChild(document.createElement("header"))
    const title = header.appendChild(document.createElement("span"))
    const close = header.appendChild(document.createElement("button"))
    const name = header.appendChild(document.createElement("input"))
    const corner = panel.appendChild(document.createElement("button"))
    expect(grabbed(title, header)).toBe(true)
    expect(grabbed(header, header)).toBe(true)
    expect(grabbed(close, header)).toBe(false)
    expect(grabbed(name, header)).toBe(false)
    expect(grabbed(corner, corner)).toBe(true)
  })

  it("stores the camera's zoom as a whole percent", () => {
    expect(stored({ x: 10.6, y: -3.2, zoom: 0.756 })).toEqual({ x: 11, y: -3, zoom: 76 })
    expect(restored({ x: 11, y: -3, zoom: 76 })).toEqual({ x: 11, y: -3, zoom: 0.76 })
    expect(restored(null)).toEqual(STARTING_CAMERA)
  })

  it("titles a terminal by its folder", () => {
    expect(folder("/Users/me/source/mozaic", "/Users/me")).toBe("mozaic")
    expect(folder("/Users/me", "/Users/me")).toBe("~")
    expect(folder("/", "/Users/me")).toBe("/")
  })

  it("measures a collapsed panel by its title bar and keeps the rest of its size", () => {
    const rects = new Map([
      ["terminal:a", { x: 0, y: 0, w: 720, h: 460 }],
      ["file:b", { x: 800, y: 0, w: 600, h: 400 }],
    ])
    const seen = folded(rects, new Set(["file:b"]))
    expect(seen.get("file:b")).toEqual({ x: 800, y: 0, w: 600, h: TITLE_H })
    expect(seen.get("terminal:a")).toBe(rects.get("terminal:a"))
    expect(rects.get("file:b")?.h).toBe(400)
  })
})

describe("a panel's terminal", () => {
  it("is the panel itself, or the terminal it was opened beside", () => {
    const owns = (panel: string) => panel.startsWith("terminal:")
    const links = [{ panel: "file:plan", terminal: "terminal:api" }]
    expect(ownerOf("terminal:work", owns, links)).toBe("terminal:work")
    expect(ownerOf("file:plan", owns, links)).toBe("terminal:api")
    expect(ownerOf("file:app", owns, links)).toBeUndefined()
    expect(ownerOf(null, owns, links)).toBeUndefined()
  })
})

describe("arranging from the keyboard", () => {
  const rect = { x: 100, y: 100, w: 400, h: 300 }

  it("moves a panel a step each way, and resizes it from its corner no smaller than the smallest", () => {
    expect(nudged(rect, "left")).toEqual({ ...rect, x: 60 })
    expect(nudged(rect, "down")).toEqual({ ...rect, y: 140 })
    expect(stretched(rect, "right")).toEqual({ ...rect, w: 440 })
    expect(stretched(rect, "up")).toEqual({ ...rect, h: 260 })
    expect(stretched({ ...rect, ...SMALLEST }, "left")).toEqual({ ...rect, ...SMALLEST })
  })

  it("snaps a panel to a half of what's in view, clear of the view's tools, at any zoom and pan", () => {
    const viewport = { w: 1000, h: 800 }
    const camera = { x: 0, y: 0, zoom: 1 }
    expect(snapped(camera, viewport, "left", 46)).toEqual({ x: 8, y: 54, w: 484, h: 738 })
    expect(snapped(camera, viewport, "right", 46)).toEqual({ x: 508, y: 54, w: 484, h: 738 })
    expect(snapped(camera, viewport, "up", 46)).toEqual({ x: 8, y: 54, w: 984, h: 361 })
    expect(snapped(camera, viewport, "down", 46)).toEqual({ x: 8, y: 431, w: 984, h: 361 })
    expect(snapped({ x: 100, y: -200, zoom: 0.5 }, viewport, "right", 46)).toEqual({ x: 816, y: 508, w: 968, h: 1476 })
    expect(snapped(camera, { w: 200, h: 100 }, "left", 46)).toEqual({ x: 8, y: 54, ...SMALLEST })
    expect(snapped(camera, viewport, "left", 0)).toEqual({ x: 8, y: 8, w: 484, h: 784 })
  })

  it("goes through panels in reading order, rows first, wrapping around", () => {
    const rects = new Map([
      ["below", { x: 0, y: 500, w: 100, h: 100 }],
      ["right", { x: 600, y: 10, w: 100, h: 100 }],
      ["left", { x: 0, y: 0, w: 100, h: 100 }],
    ])
    const order = readingOrder(rects)
    expect(order).toEqual(["left", "right", "below"])
    expect(cycled(order, "right", 1)).toBe("below")
    expect(cycled(order, "below", 1)).toBe("left")
    expect(cycled(order, "left", -1)).toBe("below")
    expect(cycled(order, undefined, 1)).toBe("left")
    expect(cycled(order, undefined, -1)).toBe("below")
    expect(cycled([], undefined, 1)).toBeUndefined()
  })
})

const SIZE = { w: 400, h: 300 }
const at = (x: number, y: number, w = SIZE.w, h = SIZE.h) => ({ x, y, w, h })
const noneOverlap = (rect: ReturnType<typeof at>, others: readonly ReturnType<typeof at>[]) =>
  others.every((other) => overlap(rect, other) === 0)

describe("the nearest clear spot beside a terminal", () => {
  const terminal = at(0, 0)

  it("is to its right when that's clear", () => {
    expect(clearSpot(terminal, SIZE, [terminal], [])).toEqual(at(440, 0))
  })

  it("tries below, then left, then above when the side before it is taken", () => {
    const right = at(440, 0)
    expect(clearSpot(terminal, SIZE, [terminal], [right])).toEqual(at(0, 340))
    expect(clearSpot(terminal, SIZE, [terminal], [right, at(0, 340)])).toEqual(at(-440, 0))
    expect(clearSpot(terminal, SIZE, [terminal], [right, at(0, 340), at(-440, 0)])).toEqual(at(0, -340))
  })

  it("goes further out when all four sides are taken, and never lands on anything", () => {
    const around = [at(440, 0), at(0, 340), at(-440, 0), at(0, -340)]
    const spot = clearSpot(terminal, SIZE, [terminal], around)
    expect(noneOverlap(spot, [terminal, ...around])).toBe(true)
    expect(spot).toEqual(at(880, 0))
  })

  it("skips a spot whose group frame would cover another panel", () => {
    const edge = at(500, 310, 100, 20)
    expect(clearSpot(terminal, SIZE, [terminal], [edge])).toEqual(at(0, 340))
    expect(clearSpot(terminal, SIZE, [terminal], [edge, at(405, 645, 50, 20)])).toEqual(at(-440, 0))
  })

  it("falls back to a spot that only covers nothing itself when every frame would cover something", () => {
    const blocks = [at(440, 310, 100, 20), at(-300, 310, 100, 20), at(0, 340, 100, 20), at(0, -340, 100, 20)]
    const spot = clearSpot(terminal, SIZE, [terminal], blocks)
    expect(noneOverlap(spot, [terminal, ...blocks])).toBe(true)
  })
})

describe("a panel opened beside another", () => {
  const terminal = at(0, 0)

  it("lands to its right, or on the next free side when something is already there", () => {
    expect(besideOf(terminal, [terminal], SIZE)).toEqual(at(440, 0))
    expect(besideOf(terminal, [terminal, at(440, 0)], SIZE)).toEqual(at(0, 340))
  })
})

describe("panels opened together", () => {
  const terminal = at(0, 0)
  const first = at(440, 0)

  it("count as one batch for ten seconds after the last, and not after", () => {
    const spread = { origin: first, rects: [first], at: 1_000 }
    expect(freshSpread(spread, 10_999)).toBe(spread)
    expect(freshSpread(spread, 11_000)).toBe(spread)
    expect(freshSpread(spread, 11_001)).toBeUndefined()
    expect(freshSpread(undefined, 0)).toBeUndefined()
  })

  it("spread in a grid two across from the first", () => {
    const placed: ReturnType<typeof at>[] = []
    let spread: { origin: ReturnType<typeof at>; rects: ReturnType<typeof at>[]; at: number } | undefined
    for (let each = 0; each < 5; each++) {
      const spot = spreadSpot(terminal, SIZE, [terminal, ...placed], [], spread)
      placed.push(spot)
      spread = { origin: spread?.origin ?? spot, rects: [...(spread?.rects ?? []), spot], at: 0 }
    }
    expect(placed).toEqual([at(440, 0), at(880, 0), at(440, 340), at(880, 340), at(440, 680)])
  })

  it("never land on or cover what's already there, which stays where it is", () => {
    const wall = at(880, 0, 100, 700)
    const placed: ReturnType<typeof at>[] = []
    let spread: { origin: ReturnType<typeof at>; rects: ReturnType<typeof at>[]; at: number } | undefined
    for (let each = 0; each < 4; each++) {
      const spot = spreadSpot(terminal, SIZE, [terminal, ...placed], [wall], spread)
      expect(noneOverlap(spot, [terminal, wall, ...placed])).toBe(true)
      placed.push(spot)
      spread = { origin: spread?.origin ?? spot, rects: [...(spread?.rects ?? []), spot], at: 0 }
    }
  })
})

describe("settings stored before Snap existed", () => {
  it("read as Snap off", () => {
    expect(snapDefaulted({ tileGap: 10 })).toEqual({ tileGap: 10, canvasSnap: "off" })
  })

  it("keep a Snap that is set", () => {
    expect(snapDefaulted({ canvasSnap: "edges" })).toEqual({ canvasSnap: "edges" })
  })
})

describe("nearestFree", () => {
  const size = { w: 200, h: 100 }
  const viewport = { w: 1000, h: 800 }

  it("centers on the middle of the view when it is empty there", () => {
    const camera = { x: -500, y: 100, zoom: 0.5 }
    const place = nearestFree(viewCenter(camera, viewport), size, [])
    expect({ x: place.x + place.w / 2, y: place.y + place.h / 2 }).toEqual({ x: 2000, y: 600 })
    expect(place).toMatchObject(size)
  })

  it("finds the closest clear spot to the middle when something covers it", () => {
    const covering = { x: 0, y: 0, w: 1000, h: 800 }
    const place = nearestFree({ x: 500, y: 400 }, size, [covering])
    expect(overlap(place, covering)).toBe(0)
    const far = Math.hypot(place.x + 100 - 500, place.y + 50 - 400)
    expect(far).toBeLessThan(700)
  })

  it("never overlaps anything and stays next to what is nearest", () => {
    const rects = [
      { x: 400, y: 340, w: 200, h: 120 },
      { x: 640, y: 340, w: 200, h: 120 },
    ]
    const place = nearestFree({ x: 500, y: 400 }, size, rects)
    expect(rects.every((rect) => overlap(place, rect) === 0)).toBe(true)
    expect(Math.abs(place.y + 50 - 400)).toBeLessThanOrEqual(190)
  })
})
