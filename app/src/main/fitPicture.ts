import { nativeImage } from "electron"
import { kindOf, LARGEST_BYTES, scaledSize } from "./pictures.ts"

export type Fitted = { readonly bytes: Uint8Array; readonly extension: string } | { readonly problem: string }

const JPEG_QUALITIES = [90, 75, 60]

export const NOT_A_PICTURE = "That isn't a PNG, JPEG, or GIF picture"

export const TOO_LARGE = "That picture is too large to shrink for Claude"

export const fitted = (bytes: Uint8Array): Fitted => {
  const kind = kindOf(bytes)
  const image = nativeImage.createFromBuffer(Buffer.from(bytes))
  if (kind === undefined || image.isEmpty()) return { problem: NOT_A_PICTURE }
  const target = scaledSize(image.getSize())
  if (target === null && bytes.length <= LARGEST_BYTES) return { bytes, extension: kind }
  const scaled = target === null ? image : image.resize({ ...target, quality: "best" })
  const png = scaled.toPNG()
  if (png.length <= LARGEST_BYTES) return { bytes: png, extension: "png" }
  for (const quality of JPEG_QUALITIES) {
    const jpeg = scaled.toJPEG(quality)
    if (jpeg.length <= LARGEST_BYTES) return { bytes: jpeg, extension: "jpg" }
  }
  return { problem: TOO_LARGE }
}
