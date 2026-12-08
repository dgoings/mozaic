// @vitest-environment jsdom
import { RegistryContext } from "@effect/atom-react"
import { AtomRegistry } from "effect/reactivity"
import { act, createElement } from "react"
import { createRoot, type Root } from "react-dom/client"
import { afterEach, describe, expect, it, vi } from "vitest"
import type { Action, MadeBar } from "../src/generated/mozaic_ui.ts"
import type { Connection } from "../src/renderer/connection.ts"
import { MadeBarView, makerSaid } from "../src/renderer/MadeBar.tsx"

const roots: Root[] = []

afterEach(() => {
  for (const root of roots.splice(0)) act(() => root.unmount())
})

const keep: Action = {
  label: "Keep in mozaic",
  request: "mozaic:sketch/keep",
  payload: '{"path":"/data/recent/flow.sketch.json"}',
  strm: null,
  confirm: null,
}

const bar = (overrides: Partial<MadeBar>): MadeBar => ({
  maker: null,
  label: "Claude",
  tinted: true,
  live: true,
  revision: "r1",
  actions: [],
  agentName: null,
  ...overrides,
})

const draw = (made: MadeBar, pending?: string, onAct = vi.fn(() => Promise.resolve(true))) => {
  Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true)
  const host = document.createElement("div")
  const root = createRoot(host)
  roots.push(root)
  const view = (next: MadeBar) =>
    createElement(
      RegistryContext.Provider,
      { value: AtomRegistry.make() },
      createElement(MadeBarView, { connection: {} as Connection, made: next, pending, onAct, onProblem: () => {} }),
    )
  act(() => root.render(view(made)))
  return { host, onAct, again: (next: MadeBar) => act(() => root.render(view(next))) }
}

describe("a sketch's bar", () => {
  it("is tinted for Claude's sketches, naming Claude when its terminal is gone, and says it's live", () => {
    const { host } = draw(bar({ maker: "terminal:gone" }))
    const group = host.querySelector("div.sk-bar")
    expect(group?.className).toBe("sk-bar")
    expect(host.querySelector(".sk-source")?.textContent).toBe("Claude")
    expect(host.querySelector(".sk-source svg[data-icon='claude']")).not.toBeNull()
    expect(host.querySelector(".sk-live")?.textContent).toBe("Live")
    expect(host.querySelector("button.sk-maker")).toBeNull()
  })

  it("is plain for yours and for one that came with a repo, saying so", () => {
    const { host } = draw(bar({ tinted: false, label: "Yours" }))
    expect(host.querySelector("div.sk-bar")?.className).toBe("sk-bar plain")
    expect(host.querySelector(".sk-source")?.textContent).toBe("Yours")
    expect(host.querySelector(".sk-source svg[data-icon='folder']")).not.toBeNull()
  })

  it("leaves Live out when the sketch isn't followed and a source out when nothing says one", () => {
    const { host } = draw(bar({ live: false, label: null }))
    expect(host.querySelector(".sk-live")).toBeNull()
    expect(host.querySelector(".sk-source")).toBeNull()
  })

  it("pulses the Live dot again each time the sketch draws again", () => {
    const { host, again } = draw(bar({}))
    const first = host.querySelector(".sk-live .dot")
    again(bar({ revision: "r1" }))
    expect(host.querySelector(".sk-live .dot")).toBe(first)
    again(bar({ revision: "r2" }))
    expect(host.querySelector(".sk-live .dot")).not.toBe(first)
  })

  it("sends a button's action when it's clicked and greys it while it's pending", () => {
    const { host, onAct } = draw(bar({ actions: [keep] }))
    const button = host.querySelector<HTMLButtonElement>("button.btn")
    expect(button?.textContent).toBe("Keep in mozaic")
    expect(button?.disabled).toBe(false)
    act(() => button?.click())
    expect(onAct).toHaveBeenCalledWith(keep)
    const pending = draw(bar({ actions: [keep] }), "Keep in mozaic")
    expect(pending.host.querySelector<HTMLButtonElement>("button.btn")?.disabled).toBe(true)
  })

  it("names the terminal Claude made it in", () => {
    expect(makerSaid("mozaic")).toBe("Claude in mozaic")
  })

  it("names another agent, with a plain agent icon, when the bar says which made it", () => {
    expect(makerSaid("mozaic", "Codex")).toBe("Codex in mozaic")
    const { host } = draw(bar({ maker: "terminal:gone", agentName: "Codex" }))
    expect(host.querySelector(".sk-source svg[data-icon='agent']")).not.toBeNull()
    expect(host.querySelector(".sk-source svg[data-icon='claude']")).toBeNull()
  })
})
