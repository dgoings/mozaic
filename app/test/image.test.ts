// @vitest-environment jsdom
import { Effect } from "effect"
import { act, createElement } from "react"
import { createRoot, type Root } from "react-dom/client"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"
import type { Image } from "../src/generated/mozaic_ui.ts"
import type { Connection } from "../src/renderer/connection.ts"
import { ImageBlock } from "../src/renderer/ImageBlock.tsx"
import { sourceOf } from "../src/renderer/picture.ts"

const roots: Root[] = []

beforeEach(() => {
  URL.createObjectURL = vi.fn((blob: Blob) => `blob:${blob.type}`)
})

afterEach(() => {
  for (const root of roots.splice(0)) act(() => root.unmount())
  document.body.replaceChildren()
})

const picture = (overrides: Partial<Image>): Image => ({
  alt: "The sketch bar over a drawing",
  caption: null,
  width: null,
  content: null,
  format: null,
  path: null,
  load: null,
  ...overrides,
})

const bytes = (data: Uint8Array | null) => ({ readBytes: () => Effect.succeed(data) }) as unknown as Connection

const draw = async (image: Image, connection: Connection) => {
  Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true)
  const host = document.createElement("div")
  document.body.append(host)
  const root = createRoot(host)
  roots.push(root)
  await act(async () => {
    root.render(createElement(ImageBlock, { connection, stream: "panel:one", pkg: "mozaic:sketch", image }))
  })
  return host
}

describe("an image block", () => {
  it("shows the picture with its alt text and its caption under it", async () => {
    const host = await draw(
      picture({ content: "abc", format: "png", caption: "Claude's sketch, tinted" }),
      bytes(new Uint8Array([1])),
    )
    const shown = host.querySelector("figure.kit-image img")
    expect(shown?.getAttribute("alt")).toBe("The sketch bar over a drawing")
    expect(shown?.getAttribute("src")).toBe("blob:image/png")
    expect(host.querySelector("figcaption")?.textContent).toBe("Claude's sketch, tinted")
    expect(host.querySelector("button.kit-image-open")?.getAttribute("aria-label")).toBe(
      "The sketch bar over a drawing. Claude's sketch, tinted. Show full size",
    )
  })

  it("draws an SVG as an image of its own type, never as markup", async () => {
    const host = await draw(picture({ content: "svg-hash", format: "svg" }), bytes(new Uint8Array([60])))
    expect(host.querySelector("img")?.getAttribute("src")).toBe("blob:image/svg+xml")
    expect(host.querySelector("svg")).toBeNull()
    expect(host.querySelector("figcaption")).toBeNull()
  })

  it("is as wide as asked when it has a width", async () => {
    const host = await draw(picture({ content: "w", format: "gif", width: 320 }), bytes(new Uint8Array([1])))
    expect(host.querySelector<HTMLElement>("figure")?.style.width).toBe("320px")
  })

  it("says a picture the store cleared was cleared from storage", async () => {
    const host = await draw(picture({ content: "gone", format: "png" }), bytes(null))
    expect(host.querySelector("img")).toBeNull()
    expect(host.querySelector(".missing-image")?.textContent).toBe("This was cleared from storage.")
    expect(host.querySelector(".missing-image")?.getAttribute("title")).toContain("gone from Mozaic's store")
  })

  it("opens full size in a window that Done closes, and switches between fit and full size", async () => {
    const host = await draw(picture({ content: "big", format: "png" }), bytes(new Uint8Array([1])))
    expect(document.querySelector("[role=dialog]")).toBeNull()
    await act(async () => host.querySelector<HTMLButtonElement>("button.kit-image-open")?.click())
    const dialog = document.querySelector("[role=dialog]")
    expect(dialog?.getAttribute("aria-label")).toBe("The sketch bar over a drawing")
    const zoom = () => dialog?.querySelector<HTMLButtonElement>("button.kit-image-zoom")
    expect(zoom()?.classList.contains("actual")).toBe(false)
    await act(async () => zoom()?.click())
    expect(zoom()?.classList.contains("actual")).toBe(true)
    await act(async () => dialog?.querySelector<HTMLButtonElement>("[data-done]")?.click())
    expect(document.querySelector("[role=dialog]")).toBeNull()
  })
})

describe("where a picture comes from", () => {
  it("is its content with its format, else the type its file name gives", () => {
    expect(sourceOf(picture({ content: "h", format: "jpeg" }), "mozaic:sketch")).toEqual({
      kind: "content",
      hash: "h",
      type: "image/jpeg",
      name: "The picture",
    })
    expect(sourceOf(picture({ content: "h", path: "shots/a.svg" }), "mozaic:sketch")).toMatchObject({
      type: "image/svg+xml",
      name: "a.svg",
    })
  })

  it("is a path asked of the drawing extension's request, and says so when it names neither", () => {
    expect(sourceOf(picture({ path: "a.png", load: "image" }), "mozaic:file")).toEqual({
      kind: "file",
      path: "a.png",
      load: "mozaic:file/image",
    })
    expect(sourceOf(picture({ path: "a.png" }), "mozaic:file")).toEqual({
      kind: "none",
      problem: "This picture names no source",
    })
  })
})
