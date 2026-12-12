// @vitest-environment jsdom
import { act } from "react"
import { createRoot, type Root } from "react-dom/client"
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest"
import { Dropdown } from "../src/renderer/Dropdown.tsx"

const roots: Root[] = []

beforeAll(() => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
})

afterEach(() => {
  for (const root of roots.splice(0)) act(() => root.unmount())
  document.body.innerHTML = ""
})

const choice = (value: string, group: string | null, closed?: boolean) => ({
  value,
  name: value,
  description: null,
  group,
  fold: closed === undefined ? undefined : { closed },
})

const opened = (choices: ReturnType<typeof choice>[]) => {
  const host = document.createElement("div")
  document.body.append(host)
  const root = createRoot(host)
  roots.push(root)
  act(() =>
    root.render(
      <Dropdown label="Agent" current="" choices={choices} onChoose={() => undefined}>
        Claude
      </Dropdown>,
    ),
  )
  act(() => host.querySelector<HTMLButtonElement>("[aria-haspopup=menu]")?.click())
  return () => [...document.querySelectorAll("[role=menuitem]")].map((each) => each.textContent)
}

describe("a dropdown's group that folds", () => {
  const choices = [
    choice("here", null),
    choice("far", "Other workspaces", true),
    choice("farther", "Other workspaces", true),
  ]

  it("starts folded when its entries say closed, showing only its heading", () => {
    expect(opened(choices)()).toEqual(["here"])
    expect(document.querySelector(".option-fold")?.getAttribute("aria-expanded")).toBe("false")
  })

  it("opens its entries when its heading is pressed, and folds them again", () => {
    const shown = opened(choices)
    act(() => document.querySelector<HTMLButtonElement>(".option-fold")?.click())
    expect(shown()).toEqual(["here", "far", "farther"])
    act(() => document.querySelector<HTMLButtonElement>(".option-fold")?.click())
    expect(shown()).toEqual(["here"])
  })

  it("starts open when its entries don't say closed", () => {
    expect(opened([choice("a", "Recent", false), choice("b", "Recent", false)])()).toEqual(["a", "b"])
  })

  it("leaves a plain group a plain heading", () => {
    opened([choice("a", "Calm"), choice("b", "Calm")])
    expect(document.querySelector(".option-fold")).toBeNull()
    expect(document.querySelector(".option-group")?.textContent).toBe("Calm")
  })
})
