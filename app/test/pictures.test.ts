import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { describe, expect, it } from "vitest"
import {
  discard,
  isBox,
  isPictureName,
  kindOf,
  LARGEST_BYTES,
  MOST_PIXELS,
  pictureFolder,
  scaledSize,
  wholePixels,
  within,
  written,
} from "../src/main/pictures.ts"

describe("how big a picture goes to Claude", () => {
  it("is at most 2,576 pixels on the long side, the most Claude reads", () => {
    expect(MOST_PIXELS).toBe(2576)
  })

  it("leaves a picture alone that fits, and never scales one up", () => {
    expect(scaledSize({ width: 2400, height: 1560 })).toBeNull()
    expect(scaledSize({ width: 2576, height: 100 })).toBeNull()
    expect(scaledSize({ width: 300, height: 200 })).toBeNull()
  })

  it("scales a wide one down to 2,576 wide, keeping its shape", () => {
    expect(scaledSize({ width: 5120, height: 2880 })).toEqual({ width: 2576, height: 1449 })
  })

  it("scales a tall one down on its height", () => {
    expect(scaledSize({ width: 1000, height: 5152 })).toEqual({ width: 500, height: 2576 })
  })

  it("never rounds a thin side to nothing", () => {
    expect(scaledSize({ width: 100000, height: 1 })).toEqual({ width: 2576, height: 1 })
  })

  it("stays under what Claude takes in bytes", () => {
    expect(LARGEST_BYTES).toBe(3_750_000)
  })
})

describe("what the window takes as a picture", () => {
  it("is a PNG, JPEG, or GIF by its name", () => {
    expect(isPictureName("shot.PNG")).toBe(true)
    expect(isPictureName("a.jpeg")).toBe(true)
    expect(isPictureName("a.gif")).toBe(true)
    expect(isPictureName("notes.txt")).toBe(false)
    expect(isPictureName("png")).toBe(false)
  })

  it("is told from its first bytes, whatever its file is called", () => {
    expect(kindOf(new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1]))).toBe("png")
    expect(kindOf(new Uint8Array([0xff, 0xd8, 0xff, 0xe0]))).toBe("jpg")
    expect(kindOf(new TextEncoder().encode("GIF89a"))).toBe("gif")
    expect(kindOf(new TextEncoder().encode("<svg></svg>"))).toBeUndefined()
    expect(kindOf(new Uint8Array())).toBeUndefined()
  })
})

describe("the box of a panel the window captures", () => {
  it("is four numbers", () => {
    expect(isBox({ x: 1, y: 2, width: 3, height: 4 })).toBe(true)
    expect(isBox({ x: 1, y: 2, width: 3 })).toBe(false)
    expect(isBox({ x: "1", y: 2, width: 3, height: 4 })).toBe(false)
    expect(isBox(null)).toBe(false)
  })

  it("is in whole pixels at the window's zoom, covering the panel's edges", () => {
    expect(wholePixels({ x: 10.4, y: 20.6, width: 100.2, height: 50 }, 1)).toEqual({
      x: 10,
      y: 20,
      width: 101,
      height: 51,
    })
    expect(wholePixels({ x: 10, y: 10, width: 100, height: 40 }, 1.5)).toEqual({
      x: 15,
      y: 15,
      width: 150,
      height: 60,
    })
  })
})

describe("the folder pictures are written to", () => {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), "mz-pictures-"))
  const folder = pictureFolder(profile)

  it("is inside the window's own folder", () => {
    expect(folder).toBe(path.join(profile, "pictures"))
  })

  it("keeps a picture as a file and forgets it again", () => {
    const file = written(folder, new Uint8Array([1, 2, 3]), "png", "abc")
    expect(file).toBe(path.join(folder, "abc.png"))
    expect(fs.readFileSync(file)).toEqual(Buffer.from([1, 2, 3]))
    discard(folder, file)
    expect(fs.existsSync(file)).toBe(false)
  })

  it("never deletes a file that is not in it", () => {
    const outside = path.join(profile, "keep.png")
    fs.writeFileSync(outside, "x")
    discard(folder, outside)
    discard(folder, path.join(folder, "..", "keep.png"))
    discard(folder, folder)
    expect(fs.existsSync(outside)).toBe(true)
    expect(within(folder, outside)).toBe(false)
    expect(within(folder, path.join(folder, "a.png"))).toBe(true)
  })
})
