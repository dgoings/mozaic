import fs from "node:fs"
import path from "node:path"

export const MOST_PIXELS = 2576

export const LARGEST_BYTES = 3_750_000

export type Size = { readonly width: number; readonly height: number }

export type Box = { readonly x: number; readonly y: number; readonly width: number; readonly height: number }

export type Kept = { readonly path: string }

export type Fits = { readonly problem: string } | Kept

const KINDS = new Set(["png", "jpg", "jpeg", "gif"])

const startsWith = (bytes: Uint8Array, head: readonly number[]) => head.every((byte, at) => bytes[at] === byte)

export const kindOf = (bytes: Uint8Array): string | undefined => {
  if (startsWith(bytes, [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])) return "png"
  if (startsWith(bytes, [0xff, 0xd8, 0xff])) return "jpg"
  if (startsWith(bytes, [0x47, 0x49, 0x46, 0x38])) return "gif"
  return undefined
}

export const isPictureName = (name: string) => KINDS.has(path.extname(name).slice(1).toLowerCase())

export const scaledSize = ({ width, height }: Size, most = MOST_PIXELS): Size | null => {
  const long = Math.max(width, height)
  if (long <= most) return null
  const scale = most / long
  return { width: Math.max(1, Math.round(width * scale)), height: Math.max(1, Math.round(height * scale)) }
}

export const isBox = (value: unknown): value is Box =>
  typeof value === "object" &&
  value !== null &&
  ["x", "y", "width", "height"].every((key) => Number.isFinite((value as Record<string, unknown>)[key]))

export const wholePixels = (box: Box, zoom: number): Box => {
  const left = Math.floor(box.x * zoom)
  const top = Math.floor(box.y * zoom)
  return {
    x: left,
    y: top,
    width: Math.max(1, Math.ceil((box.x + box.width) * zoom) - left),
    height: Math.max(1, Math.ceil((box.y + box.height) * zoom) - top),
  }
}

export const within = (folder: string, file: string) => {
  const relative = path.relative(folder, file)
  return relative !== "" && !relative.startsWith("..") && !path.isAbsolute(relative)
}

export const pictureFolder = (profile: string) => path.join(profile, "pictures")

export const written = (folder: string, bytes: Uint8Array, extension: string, id: string) => {
  fs.mkdirSync(folder, { recursive: true })
  const file = path.join(folder, `${id}.${extension}`)
  fs.writeFileSync(file, bytes)
  return file
}

export const discard = (folder: string, file: string) => {
  if (within(folder, file)) fs.rmSync(file, { force: true })
}
