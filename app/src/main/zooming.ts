export const ZOOM_WAYS = ["in", "out", "reset"] as const

export type ZoomWay = (typeof ZOOM_WAYS)[number]

export const isZoomWay = (way: unknown): way is ZoomWay => ZOOM_WAYS.some((each) => each === way)

const STEP = 0.5

export const zoomedLevel = (level: number, way: ZoomWay) =>
  way === "reset" ? 0 : level + (way === "in" ? STEP : -STEP)
