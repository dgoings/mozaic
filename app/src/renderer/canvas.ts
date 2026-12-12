export type Point = { readonly x: number; readonly y: number }
export type Rect = { readonly x: number; readonly y: number; readonly w: number; readonly h: number }
export type Camera = { readonly x: number; readonly y: number; readonly zoom: number }
export type Stored = { readonly x: number; readonly y: number; readonly zoom: number }
type Placed = Rect & { readonly panel: string }

export const ZOOM = { least: 0.1, most: 4 }
export const SMALLEST = { w: 160, h: 100 }
export const PANEL_SIZE = { w: 720, h: 460 }
export const TITLE_H = 34
export const STARTING_CAMERA: Camera = { x: 40, y: 40, zoom: 1 }
const GAP = 40
const MARGIN = 40

export const clampZoom = (zoom: number) => Math.min(ZOOM.most, Math.max(ZOOM.least, zoom))

export const toWorld = (camera: Camera, point: Point): Point => ({
  x: (point.x - camera.x) / camera.zoom,
  y: (point.y - camera.y) / camera.zoom,
})

export const zoomAround = (camera: Camera, factor: number, point: Point): Camera => {
  const zoom = clampZoom(camera.zoom * factor)
  const world = toWorld(camera, point)
  return { x: point.x - world.x * zoom, y: point.y - world.y * zoom, zoom }
}

export const panned = (camera: Camera, by: Point): Camera => ({ ...camera, x: camera.x + by.x, y: camera.y + by.y })

export type Wheel = { readonly deltaX: number; readonly deltaY: number; readonly deltaMode: number }

const LINE = 16
const PAN_STEP = 40
const ZOOM_STEP = 20
const WHEEL_ZOOM = 0.01

const steady = (delta: number, mode: number, most: number) => {
  const pixels = mode === 1 ? delta * LINE : delta
  return Math.max(-most, Math.min(most, pixels))
}

export const wheelPan = (camera: Camera, wheel: Wheel): Camera =>
  panned(camera, {
    x: -steady(wheel.deltaX, wheel.deltaMode, PAN_STEP),
    y: -steady(wheel.deltaY, wheel.deltaMode, PAN_STEP),
  })

export const wheelZoom = (camera: Camera, wheel: Wheel, point: Point): Camera =>
  zoomAround(camera, Math.exp(-steady(wheel.deltaY, wheel.deltaMode, ZOOM_STEP) * WHEEL_ZOOM), point)

export const transformOf = (camera: Camera) => `translate(${camera.x}px, ${camera.y}px) scale(${camera.zoom})`

const bounds = (rects: readonly Rect[]) => ({
  left: Math.min(...rects.map((rect) => rect.x)),
  top: Math.min(...rects.map((rect) => rect.y)),
  right: Math.max(...rects.map((rect) => rect.x + rect.w)),
  bottom: Math.max(...rects.map((rect) => rect.y + rect.h)),
})

export const fitAll = (rects: readonly Rect[], viewport: { readonly w: number; readonly h: number }): Camera => {
  if (rects.length === 0) return STARTING_CAMERA
  const { left, top, right, bottom } = bounds(rects)
  const zoom = clampZoom(
    Math.min(1, (viewport.w - 2 * MARGIN) / (right - left), (viewport.h - 2 * MARGIN) / (bottom - top)),
  )
  return {
    x: (viewport.w - (right - left) * zoom) / 2 - left * zoom,
    y: (viewport.h - (bottom - top) * zoom) / 2 - top * zoom,
    zoom,
  }
}

const along = (start: number, size: number, room: number, zoom: number) =>
  size * zoom <= room ? room / 2 - (start + size / 2) * zoom : MARGIN - start * zoom

export const shown = (camera: Camera, rect: Rect, viewport: { readonly w: number; readonly h: number }): Camera => {
  const left = camera.x + rect.x * camera.zoom
  const top = camera.y + rect.y * camera.zoom
  const inside =
    left >= 0 && top >= 0 && left + rect.w * camera.zoom <= viewport.w && top + rect.h * camera.zoom <= viewport.h
  if (inside) return camera
  return {
    ...camera,
    x: along(rect.x, rect.w, viewport.w, camera.zoom),
    y: along(rect.y, rect.h, viewport.h, camera.zoom),
  }
}

export const shownWith = (
  camera: Camera,
  rect: Rect,
  companions: readonly Rect[],
  viewport: { readonly w: number; readonly h: number },
): Camera => {
  const { left, top, right, bottom } = bounds([rect, ...companions])
  const together = { x: left, y: top, w: right - left, h: bottom - top }
  const fits =
    together.w * camera.zoom <= viewport.w - 2 * MARGIN && together.h * camera.zoom <= viewport.h - 2 * MARGIN
  return shown(camera, fits ? together : rect, viewport)
}

const FRAME = { side: 14, top: 40, bottom: 14 }
export const CHIP = { w: 260, h: 40 }

export const frameOf = (members: readonly Rect[]): Rect | undefined => {
  if (members.length === 0) return undefined
  const { left, top, right, bottom } = bounds(members)
  return {
    x: left - FRAME.side,
    y: top - FRAME.top,
    w: right - left + 2 * FRAME.side,
    h: bottom - top + FRAME.top + FRAME.bottom,
  }
}

export const chipOf = (frame: Rect): Rect => ({ x: frame.x, y: frame.y, ...CHIP })

export const under = (frame: Rect, rect: Rect): Rect => ({
  ...rect,
  x: frame.x + FRAME.side,
  y: frame.y + frame.h + FRAME.side,
})

export const clearOf = (rects: readonly Rect[], rect: Rect): Rect =>
  rects.length === 0 ? rect : { ...rect, x: bounds(rects).right + GAP }

type Grouped = { readonly group: string; readonly panels: readonly string[] }

export const grouped = (
  groups: readonly Grouped[],
  collapsed: ReadonlySet<string>,
  rects: ReadonlyMap<string, Rect>,
) => {
  const folded = new Set(groups.filter(({ group }) => collapsed.has(group)).flatMap(({ panels }) => panels))
  const frames = new Map(
    groups.flatMap(({ group, panels }) => {
      const frame = frameOf(panels.flatMap((panel) => rects.get(panel) ?? []))
      return frame ? [[group, collapsed.has(group) ? chipOf(frame) : frame] as const] : []
    }),
  )
  const visible = new Map([...rects].filter(([panel]) => !folded.has(panel)))
  return { frames, visible }
}

export const toFront = (order: readonly string[], panels: readonly string[]) => [
  ...order.filter((panel) => !panels.includes(panel)),
  ...panels.filter((panel) => !order.includes(panel)),
  ...order.filter((panel) => panels.includes(panel)),
]

export const between = (from: Point, to: Point): Rect => ({
  x: Math.min(from.x, to.x),
  y: Math.min(from.y, to.y),
  w: Math.abs(to.x - from.x),
  h: Math.abs(to.y - from.y),
})

export const overlap = (a: Rect, b: Rect) =>
  Math.max(0, Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x)) *
  Math.max(0, Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y))

export const touched = (box: Rect, rects: ReadonlyMap<string, Rect>) =>
  [...rects].filter(([, rect]) => overlap(box, rect) > 0).map(([id]) => id)

export const mostTouched = (box: Rect, rects: ReadonlyMap<string, Rect>) =>
  [...rects]
    .map(([id, rect]) => ({ id, area: overlap(box, rect) }))
    .filter(({ area }) => area > 0)
    .sort((a, b) => b.area - a.area)[0]?.id

export type PanelSize = { readonly w: number; readonly h: number }

export const besideOf = (near: Rect | undefined, rects: readonly Rect[], size: PanelSize = PANEL_SIZE): Rect =>
  near ? clearSpot(near, size, [], rects) : nextPlace(rects, size)

export const viewCenter = (camera: Camera, viewport: { readonly w: number; readonly h: number }): Point =>
  toWorld(camera, { x: viewport.w / 2, y: viewport.h / 2 })

const centeredOn = (middle: Point, size: PanelSize): Rect => ({
  ...size,
  x: middle.x - size.w / 2,
  y: middle.y - size.h / 2,
})

const aroundRect = (near: Rect, size: PanelSize, middle: Point): readonly Rect[] => {
  const level = middle.y - size.h / 2
  const across = middle.x - size.w / 2
  return [
    { ...size, x: near.x + near.w + GAP, y: level },
    { ...size, x: near.x - size.w - GAP, y: level },
    { ...size, x: across, y: near.y + near.h + GAP },
    { ...size, x: across, y: near.y - size.h - GAP },
  ]
}

const apart = (spot: Rect, middle: Point) => Math.hypot(spot.x + spot.w / 2 - middle.x, spot.y + spot.h / 2 - middle.y)

export const nearestFree = (middle: Point, size: PanelSize, rects: readonly Rect[]): Rect => {
  const wanted = centeredOn(middle, size)
  if (clear(wanted, rects)) return wanted
  const candidates = rects.flatMap((rect) => aroundRect(rect, size, middle)).filter((spot) => clear(spot, rects))
  const [closest] = candidates.sort((a, b) => apart(a, middle) - apart(b, middle))
  return closest ?? nextPlace(rects, size)
}

export const nextPlace = (rects: readonly Rect[], size: PanelSize = PANEL_SIZE): Rect => {
  if (rects.length === 0) return { x: 0, y: 0, ...size }
  const { top, right } = bounds(rects)
  return { x: right + GAP, y: top, ...size }
}

export type Spread = {
  readonly origin: Rect
  readonly rects: readonly Rect[]
  readonly at: number
}

export const BATCH_MS = 10_000
const ACROSS = 2
const RINGS = 8

const clear = (rect: Rect, others: readonly Rect[]) => others.every((other) => overlap(rect, other) === 0)

const sidesOf = (near: Rect, size: PanelSize, ring: number): readonly Rect[] => {
  const farther = { x: ring * (size.w + GAP), y: ring * (size.h + GAP) }
  return [
    { ...size, x: near.x + near.w + GAP + farther.x, y: near.y },
    { ...size, x: near.x, y: near.y + near.h + GAP + farther.y },
    { ...size, x: near.x - size.w - GAP - farther.x, y: near.y },
    { ...size, x: near.x, y: near.y - size.h - GAP - farther.y },
  ]
}

const spots = (near: Rect, size: PanelSize): readonly Rect[] =>
  Array.from({ length: RINGS }, (_, ring) => sidesOf(near, size, ring)).flat()

export const clearSpot = (near: Rect, size: PanelSize, members: readonly Rect[], others: readonly Rect[]): Rect => {
  const everyone = [...members, ...others]
  const candidates = spots(near, size).filter((rect) => clear(rect, everyone))
  const framed = candidates.find((rect) => {
    const frame = frameOf([...members, rect])
    return frame !== undefined && clear(frame, others)
  })
  return framed ?? candidates[0] ?? { ...size, x: bounds(everyone).right + GAP, y: near.y }
}

export const freshSpread = <S extends Spread>(spread: S | undefined, now: number) =>
  spread !== undefined && now - spread.at <= BATCH_MS ? spread : undefined

export const spreadSpot = (
  near: Rect,
  size: PanelSize,
  members: readonly Rect[],
  others: readonly Rect[],
  spread: Spread | undefined,
): Rect => {
  if (spread !== undefined) {
    const at = spread.rects.length
    const cell = {
      ...size,
      x: spread.origin.x + (at % ACROSS) * (size.w + GAP),
      y: spread.origin.y + Math.floor(at / ACROSS) * (size.h + GAP),
    }
    const frame = frameOf([...members, cell])
    if (clear(cell, [...members, ...others]) && frame !== undefined && clear(frame, others)) return cell
  }
  return clearSpot(near, size, members, others)
}

export const arranged = (panels: readonly string[], placed: readonly Placed[]): ReadonlyMap<string, Rect> => {
  const rects = new Map<string, Rect>()
  for (const panel of panels) {
    const found = placed.find((place) => place.panel === panel)
    if (found) rects.set(panel, { x: found.x, y: found.y, w: found.w, h: found.h })
  }
  for (const panel of panels) if (!rects.has(panel)) rects.set(panel, nextPlace([...rects.values()]))
  return rects
}

export const moved = (rect: Rect, by: Point, zoom: number): Rect => ({
  ...rect,
  x: rect.x + by.x / zoom,
  y: rect.y + by.y / zoom,
})

export const resized = (rect: Rect, by: Point, zoom: number): Rect => ({
  ...rect,
  w: Math.max(SMALLEST.w, rect.w + by.x / zoom),
  h: Math.max(SMALLEST.h, rect.h + by.y / zoom),
})

export const snapDefaulted = (settings: unknown): unknown =>
  typeof settings === "object" && settings !== null && !("canvasSnap" in settings)
    ? { ...settings, canvasSnap: "off" }
    : settings

export type Change = "move" | "resize"

export type Guide = { readonly axis: "x" | "y"; readonly at: number; readonly from: number; readonly to: number }

export type Snapping = { readonly others: readonly Rect[]; readonly gap: number }

export type Snapped = { readonly rect: Rect; readonly guides: readonly Guide[] }

const SNAP_PX = 8

type Pull = { readonly delta: number; readonly at: number; readonly other: Rect }

const startOf = (rect: Rect, axis: Guide["axis"]) => (axis === "x" ? rect.x : rect.y)

const sizeOf = (rect: Rect, axis: Guide["axis"]) => (axis === "x" ? rect.w : rect.h)

const nearest = (
  rect: Rect,
  axis: Guide["axis"],
  both: boolean,
  others: readonly Rect[],
  gap: number,
  reach: number,
): Pull | undefined => {
  const start = startOf(rect, axis)
  const end = start + sizeOf(rect, axis)
  let best: Pull | undefined
  const consider = (edge: number, target: number, other: Rect) => {
    const delta = target - edge
    if (Math.abs(delta) <= reach && (best === undefined || Math.abs(delta) < Math.abs(best.delta))) {
      best = { delta, at: target, other }
    }
  }
  for (const other of others) {
    const from = startOf(other, axis)
    const to = from + sizeOf(other, axis)
    if (both) {
      consider(start, from, other)
      consider(start, to, other)
      consider(start, to + gap, other)
    }
    consider(end, to, other)
    consider(end, from, other)
    consider(end, from - gap, other)
  }
  return best
}

const guideFor = (rect: Rect, axis: Guide["axis"], pull: Pull): Guide => {
  const across = axis === "x" ? "y" : "x"
  const from = Math.min(startOf(rect, across), startOf(pull.other, across))
  const to = Math.max(
    startOf(rect, across) + sizeOf(rect, across),
    startOf(pull.other, across) + sizeOf(pull.other, across),
  )
  return { axis, at: pull.at, from, to }
}

export const edgeSnapped = (
  rect: Rect,
  change: Change,
  others: readonly Rect[],
  gap: number,
  zoom: number,
): Snapped => {
  const reach = SNAP_PX / zoom
  const both = change === "move"
  const across = nearest(rect, "x", both, others, gap, reach)
  const down = nearest(rect, "y", both, others, gap, reach)
  if (across === undefined && down === undefined) return { rect, guides: [] }
  const dx = across?.delta ?? 0
  const dy = down?.delta ?? 0
  const next =
    change === "move"
      ? { ...rect, x: rect.x + dx, y: rect.y + dy }
      : { ...rect, w: Math.max(SMALLEST.w, rect.w + dx), h: Math.max(SMALLEST.h, rect.h + dy) }
  return {
    rect: next,
    guides: [
      ...(across === undefined ? [] : [guideFor(next, "x", across)]),
      ...(down === undefined ? [] : [guideFor(next, "y", down)]),
    ],
  }
}

export const nearby = (
  rects: ReadonlyMap<string, Rect>,
  skip: string,
  camera: Camera,
  viewport: { readonly w: number; readonly h: number },
): readonly Rect[] => {
  const left = -camera.x / camera.zoom
  const top = -camera.y / camera.zoom
  const right = left + viewport.w / camera.zoom
  const bottom = top + viewport.h / camera.zoom
  const found: Rect[] = []
  for (const [panel, rect] of rects) {
    if (panel !== skip && rect.x < right && rect.x + rect.w > left && rect.y < bottom && rect.y + rect.h > top) {
      found.push(rect)
    }
  }
  return found
}

export const reshaped = (
  rect: Rect,
  by: Point,
  zoom: number,
  change: Change,
  snapping: Snapping | undefined,
): Snapped => {
  const free = change === "move" ? moved(rect, by, zoom) : resized(rect, by, zoom)
  return snapping === undefined
    ? { rect: free, guides: [] }
    : edgeSnapped(free, change, snapping.others, snapping.gap, zoom)
}

const EDGES = ["top", "right", "bottom", "left", "top-left", "top-right", "bottom-left", "bottom-right"] as const

export type Edge = (typeof EDGES)[number]

export const OTHER_EDGES = EDGES.filter((edge) => edge !== "bottom-right")

const outward = (edge: Edge, towards: string, back: string, by: number) =>
  edge.includes(towards) ? by : edge.includes(back) ? -by : 0

export const pulled =
  (edge: Edge) =>
  (rect: Rect, by: Point, zoom: number): Rect => {
    const { w, h } = resized(
      rect,
      { x: outward(edge, "right", "left", by.x), y: outward(edge, "bottom", "top", by.y) },
      zoom,
    )
    return {
      x: edge.includes("left") ? rect.x + rect.w - w : rect.x,
      y: edge.includes("top") ? rect.y + rect.h - h : rect.y,
      w,
      h,
    }
  }

export const grabbed = (target: EventTarget, handle: Element) => {
  const control = target instanceof Element ? target.closest("button, input") : null
  return control === null || control === handle
}

const DIRECTIONS = ["left", "right", "up", "down"] as const

export type Direction = (typeof DIRECTIONS)[number]

export const isDirection = (text: string | undefined): text is Direction => DIRECTIONS.some((each) => each === text)

const ARROW_STEP = 40

const ROW_SLACK = 40

const TOWARDS: Readonly<Record<Direction, Point>> = {
  left: { x: -ARROW_STEP, y: 0 },
  right: { x: ARROW_STEP, y: 0 },
  up: { x: 0, y: -ARROW_STEP },
  down: { x: 0, y: ARROW_STEP },
}

export const nudged = (rect: Rect, direction: Direction): Rect => moved(rect, TOWARDS[direction], 1)

export const stretched = (rect: Rect, direction: Direction): Rect => resized(rect, TOWARDS[direction], 1)

const SNAP_GAP = 8

export const snapped = (camera: Camera, viewport: PanelSize, direction: Direction, clearance: number): Rect => {
  const sideways = direction === "left" || direction === "right"
  const below = viewport.h - clearance
  const room = { w: sideways ? viewport.w / 2 : viewport.w, h: sideways ? below : below / 2 }
  const corner = toWorld(camera, {
    x: (direction === "right" ? room.w : 0) + SNAP_GAP,
    y: clearance + (direction === "down" ? room.h : 0) + SNAP_GAP,
  })
  return {
    ...corner,
    w: Math.max(SMALLEST.w, (room.w - 2 * SNAP_GAP) / camera.zoom),
    h: Math.max(SMALLEST.h, (room.h - 2 * SNAP_GAP) / camera.zoom),
  }
}

export const readingOrder = (rects: ReadonlyMap<string, Rect>): readonly string[] =>
  [...rects].sort(([, a], [, b]) => (Math.abs(a.y - b.y) < ROW_SLACK ? a.x - b.x : a.y - b.y)).map(([panel]) => panel)

export const cycled = <A>(order: readonly A[], current: A | undefined, by: 1 | -1): A | undefined => {
  if (order.length === 0) return undefined
  const at = current === undefined ? -1 : order.indexOf(current)
  if (at < 0) return by > 0 ? order[0] : order.at(-1)
  return order[(at + by + order.length) % order.length]
}

export const whole = (rect: Rect): Rect => ({
  x: Math.round(rect.x),
  y: Math.round(rect.y),
  w: Math.round(rect.w),
  h: Math.round(rect.h),
})

export const sameRect = (a: Rect, b: Rect) => a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h

export const stored = (camera: Camera): Stored => ({
  x: Math.round(camera.x),
  y: Math.round(camera.y),
  zoom: Math.round(camera.zoom * 100),
})

export const restored = (camera: Stored | null): Camera =>
  camera === null ? STARTING_CAMERA : { x: camera.x, y: camera.y, zoom: camera.zoom / 100 }

export const folder = (cwd: string, home: string) => {
  if (home !== "" && cwd === home) return "~"
  return cwd.split("/").filter(Boolean).at(-1) ?? "/"
}

export const folded = (rects: ReadonlyMap<string, Rect>, collapsed: ReadonlySet<string>): ReadonlyMap<string, Rect> =>
  new Map([...rects].map(([panel, rect]) => [panel, collapsed.has(panel) ? { ...rect, h: TITLE_H } : rect]))

type Linked = { readonly panel: string; readonly terminal: string }

export const ownerOf = (beside: string | null, owns: (panel: string) => boolean, links: readonly Linked[]) => {
  if (beside === null) return undefined
  if (owns(beside)) return beside
  return links.find((link) => link.panel === beside)?.terminal
}
