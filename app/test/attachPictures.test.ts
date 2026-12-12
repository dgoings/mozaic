import { beforeEach, describe, expect, it, vi } from "vitest"

const bridge = vi.hoisted(() => ({
  discardPicture: vi.fn(),
  fitPicture: vi.fn(),
  keepPicture: vi.fn(),
}))

vi.mock("../src/renderer/bridge.ts", () => bridge)

const { attachAll, dropped, dropWords, hasFiles, isPicture, pasted, picturesIn } = await import(
  "../src/renderer/attachPictures.ts"
)

const file = (name: string, type: string) => new File([new Uint8Array([1, 2, 3])], name, { type })

beforeEach(() => {
  bridge.discardPicture.mockReset()
  bridge.fitPicture.mockReset()
  bridge.keepPicture.mockReset()
})

describe("what Claude's field takes as a picture", () => {
  it("is a PNG, JPEG, or GIF", () => {
    expect(isPicture({ type: "image/png" })).toBe(true)
    expect(isPicture({ type: "image/jpeg" })).toBe(true)
    expect(isPicture({ type: "image/gif" })).toBe(true)
    expect(isPicture({ type: "image/svg+xml" })).toBe(false)
    expect(isPicture({ type: "text/plain" })).toBe(false)
  })

  it("leaves other files out of a drop", () => {
    const files = [file("a.png", "image/png"), file("notes.txt", "text/plain"), file("b.gif", "image/gif")]
    expect(picturesIn(files).map(({ name }) => name)).toEqual(["a.png", "b.gif"])
  })

  it("knows a drag carries files from its types before it lands", () => {
    expect(hasFiles(["text/plain", "Files"])).toBe(true)
    expect(hasFiles(["text/plain"])).toBe(false)
    expect(hasFiles(undefined)).toBe(false)
  })

  it("says what dropping does in the field's own name", () => {
    expect(dropWords("Claude")).toBe("Drop to attach it for Claude")
  })
})

describe("attaching what was pasted or dropped", () => {
  it("calls a paste Pasted picture and hands the window's file to the request", async () => {
    bridge.keepPicture.mockResolvedValue({ path: "/cache/pictures/one.png" })
    const attach = vi.fn().mockResolvedValue(undefined)
    const problem = await attachAll([pasted(file("image.png", "image/png"))], attach)
    expect(problem).toBeUndefined()
    expect(attach).toHaveBeenCalledWith("/cache/pictures/one.png", "Pasted picture")
    expect(bridge.keepPicture).toHaveBeenCalledWith(new Uint8Array([1, 2, 3]))
    expect(bridge.discardPicture).toHaveBeenCalledWith("/cache/pictures/one.png")
  })

  it("keeps a dropped file's name", async () => {
    bridge.fitPicture.mockResolvedValue({ path: "/cache/pictures/two.png" })
    const attach = vi.fn().mockResolvedValue(undefined)
    await attachAll([dropped(file("Screenshot 2026-12-07 at 2.32.10 PM.png", "image/png"))], attach)
    expect(attach).toHaveBeenCalledWith("/cache/pictures/two.png", "Screenshot 2026-12-07 at 2.32.10 PM.png")
  })

  it("attaches each picture in the order dropped", async () => {
    bridge.fitPicture.mockResolvedValueOnce({ path: "/cache/a.png" }).mockResolvedValueOnce({ path: "/cache/b.png" })
    const attach = vi.fn().mockResolvedValue(undefined)
    await attachAll([dropped(file("a.png", "image/png")), dropped(file("b.png", "image/png"))], attach)
    expect(attach.mock.calls.map(([path]) => path)).toEqual(["/cache/a.png", "/cache/b.png"])
  })

  it("says why the window couldn't make a picture of it, and attaches nothing", async () => {
    bridge.fitPicture.mockResolvedValue({ problem: "That isn't a PNG, JPEG, or GIF picture" })
    const attach = vi.fn()
    const problem = await attachAll([dropped(file("a.png", "image/png"))], attach)
    expect(problem).toBe("That isn't a PNG, JPEG, or GIF picture")
    expect(attach).not.toHaveBeenCalled()
  })

  it("says what agent refused, such as the eleventh picture, forgets the file, and stops there", async () => {
    bridge.fitPicture.mockResolvedValue({ path: "/cache/a.png" })
    const attach = vi.fn().mockResolvedValue("At most 10 pictures go with one prompt")
    const problem = await attachAll([dropped(file("a.png", "image/png")), dropped(file("b.png", "image/png"))], attach)
    expect(problem).toBe("At most 10 pictures go with one prompt")
    expect(attach).toHaveBeenCalledTimes(1)
    expect(bridge.discardPicture).toHaveBeenCalledWith("/cache/a.png")
  })
})
