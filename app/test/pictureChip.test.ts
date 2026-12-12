// @vitest-environment jsdom
import { Effect } from "effect"
import { act, createElement } from "react"
import { createRoot, type Root } from "react-dom/client"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"
import type { Connection } from "../src/renderer/connection.ts"
import { PictureChip } from "../src/renderer/PictureChip.tsx"

const roots: Root[] = []

beforeEach(() => {
  URL.createObjectURL = vi.fn((blob: Blob) => `blob:${blob.size}`)
})

afterEach(() => {
  for (const root of roots.splice(0)) act(() => root.unmount())
  document.body.replaceChildren()
})

const stored = (data: Uint8Array | null) => ({ readBytes: () => Effect.succeed(data) }) as unknown as Connection

const draw = async (image: string, connection: Connection, onRemove = () => {}) => {
  Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true)
  const host = document.createElement("div")
  document.body.append(host)
  const root = createRoot(host)
  roots.push(root)
  await act(async () => {
    root.render(createElement(PictureChip, { connection, label: "Screenshot of Extensions", image, onRemove }))
  })
  return host
}

describe("a picture's chip in Claude's field", () => {
  it("starts with a thumbnail of the picture, then its name", async () => {
    const host = await draw("chip-one", stored(new Uint8Array([1, 2, 3])))
    expect(host.querySelector("img.chip-thumb")?.getAttribute("src")).toBe("blob:3")
    expect(host.querySelector(".chip-open")?.textContent).toBe("Screenshot of Extensions")
  })

  it("opens the picture full size, in the dialog every picture has", async () => {
    const host = await draw("chip-two", stored(new Uint8Array([1])))
    expect(document.querySelector("[role=dialog]")).toBeNull()
    await act(async () => host.querySelector<HTMLButtonElement>(".chip-open")?.click())
    const dialog = document.querySelector("[role=dialog]")
    expect(dialog?.getAttribute("aria-label")).toBe("Screenshot of Extensions")
    expect(dialog?.querySelector("img")?.getAttribute("src")).toBe("blob:1")
  })

  it("is removed by ×, which names what it removes", async () => {
    const removed = vi.fn()
    const host = await draw("chip-three", stored(new Uint8Array([1])), removed)
    const remove = host.querySelector<HTMLButtonElement>('button[aria-label="Remove Screenshot of Extensions"]')
    await act(async () => remove?.click())
    expect(removed).toHaveBeenCalledOnce()
  })

  it("can't be opened while its picture is not there, but can still be removed", async () => {
    const host = await draw("chip-gone", stored(null))
    expect(host.querySelector("img")).toBeNull()
    expect(host.querySelector<HTMLButtonElement>(".chip-open")?.disabled).toBe(true)
    expect(host.querySelector('button[aria-label^="Remove"]')).not.toBeNull()
  })
})
