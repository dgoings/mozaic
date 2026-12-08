// @vitest-environment jsdom
import { RegistryContext } from "@effect/atom-react"
import { fieldKey } from "@mozaic/wit-json"
import { AsyncResult, AtomRegistry } from "effect/reactivity"
import { act, createElement } from "react"
import { createRoot, type Root } from "react-dom/client"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"
import type { Progress, RunState } from "../src/generated/mozaic_ui.ts"
import { connectionAtom, extensionSettingsAtom, panelStateTablesAtom } from "../src/renderer/atoms.ts"
import { Connection } from "../src/renderer/connection.ts"
import { PanelDot } from "../src/renderer/PanelDot.tsx"
import { ProgressView } from "../src/renderer/ProgressView.tsx"
import { elapsed, lineOf, quietFor, ticking, worstOf } from "../src/renderer/progress.ts"

const PKG = "mozaic:agent"
const START = Date.UTC(2026, 11, 2, 12, 0, 0)

const base: Progress = {
  state: "working",
  label: "Working",
  reason: null,
  since: BigInt(START) as never,
  doing: null,
  heard: BigInt(START) as never,
  quietAfter: "no-activity-after",
  step: null,
  plan: null,
  countsTo: null,
  agentName: null,
}

const at = (ms: number): never => BigInt(ms) as never

const roots: Root[] = []
const channels: MessageChannel[] = []

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] })
  vi.setSystemTime(START)
})

afterEach(() => {
  vi.useRealTimers()
  for (const root of roots.splice(0)) act(() => root.unmount())
  for (const channel of channels.splice(0)) {
    channel.port1.close()
    channel.port2.close()
  }
})

const settings = (seconds: number) =>
  AtomRegistry.make({
    initialValues: [
      [extensionSettingsAtom(PKG), AsyncResult.success({ value: { [fieldKey("no-activity-after")]: seconds } })],
    ],
  })

const drawn = (registry: AtomRegistry.AtomRegistry, element: ReturnType<typeof createElement>) => {
  Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true)
  const host = document.createElement("div")
  document.body.append(host)
  const root = createRoot(host)
  roots.push(root)
  act(() => root.render(createElement(RegistryContext.Provider, { value: registry }, element)))
  return host
}

const line = (progress: Progress, seconds = 180) =>
  drawn(
    settings(seconds),
    createElement(ProgressView, { connection: {} as Connection, stream: "terminal:a", pkg: PKG, progress }),
  )

const pass = (seconds: number) => {
  act(() => {
    vi.advanceTimersByTime(seconds * 1000)
  })
}

describe("how long something has run", () => {
  it("counts seconds, then minutes with their seconds, then hours with their minutes", () => {
    expect([0, 38_000, 59_999, 60_000, 252_000, 3_599_000, 3_900_000, -5].map(elapsed)).toEqual([
      "0s",
      "38s",
      "59s",
      "1m 00s",
      "4m 12s",
      "59m 59s",
      "1h 05m",
      "0s",
    ])
  })
})

describe("the line's text", () => {
  const now = START + 252_000

  it("says working with how long the turn has run, what it does, its step, and how long since it last spoke", () => {
    const working: Progress = {
      ...base,
      doing: "Run the tests",
      heard: at(now - 8_000),
      step: "Step 3 of 7: Run the tests",
    }
    const said = lineOf(working, now, 180)
    expect(said.text).toBe("Working · 4m 12s · Run the tests · Step 3 of 7: Run the tests · updated 8s ago")
    expect(lineOf({ ...working, heard: at(now - 500) }, now, 180).heard).toBe("updated just now")
  })

  it("says waiting on you with what it waits for, and doesn't count silence while it waits", () => {
    const waiting: Progress = {
      ...base,
      state: "waiting",
      label: "Waiting on you",
      doing: "Run npm test",
      heard: at(START),
    }
    const said = lineOf(waiting, now, 180)
    expect(said.text).toBe("Waiting on you · 4m 12s · Run npm test")
    expect(said.quiet).toBeNull()
  })

  it("says idle plainly, and stopped with why", () => {
    const idle: Progress = { ...base, state: "idle", label: "Idle", since: null, heard: null }
    expect(lineOf(idle, now, 180).text).toBe("Idle")
    const stopped: Progress = { ...idle, state: "stopped", label: "Stopped", reason: "the agent crashed" }
    expect(lineOf(stopped, now, 180).text).toBe("Stopped: the agent crashed")
  })

  it("says restarted with why and counts the seconds to carrying on, then just carrying on", () => {
    const counting: Progress = {
      ...base,
      state: "idle",
      label: "Restarted",
      reason: "agent was reloaded",
      since: null,
      heard: null,
      countsTo: at(now + 4200),
    }
    expect(lineOf(counting, now, 180).text).toBe("Restarted: agent was reloaded · carrying on in 5s")
    expect(lineOf(counting, now + 4200, 180).doing).toBe("carrying on")
    expect(ticking(counting)).toBe(true)
  })

  it("only ticks while something has run or spoken", () => {
    expect(ticking(base)).toBe(true)
    expect(ticking({ ...base, state: "idle", since: null, heard: null })).toBe(false)
  })
})

describe("no activity", () => {
  it("starts once the silence reaches the setting, in whole minutes after the first", () => {
    const heard = START
    expect(quietFor(base, heard + 179_999, 180)).toBeNull()
    expect(quietFor(base, heard + 180_000, 180)).toBe(180_000)
    expect(lineOf(base, heard + 180_000, 180).quiet).toBe("No activity for 3m")
    expect(lineOf(base, heard + 252_000, 180).quiet).toBe("No activity for 4m")
    expect(lineOf(base, heard + 30_000, 10).quiet).toBe("No activity for 30s")
    expect(lineOf(base, heard + 3_900_000, 180).quiet).toBe("No activity for 1h 05m")
  })

  it("is off when the setting is 0, and never applies to a turn that isn't working", () => {
    expect(quietFor(base, START + 999_000, 0)).toBeNull()
    expect(quietFor({ ...base, state: "waiting" }, START + 999_000, 180)).toBeNull()
    expect(quietFor({ ...base, heard: null }, START + 999_000, 180)).toBeNull()
  })

  it("turns the drawn line amber when the clock passes the threshold, and not before", () => {
    const host = line({ ...base, doing: "Bash: cargo test" })
    const drawnLine = () => host.querySelector(".progress-line")
    expect(drawnLine()?.classList.contains("quiet")).toBe(false)
    expect(host.querySelector(".progress-took")?.textContent).toBe("0s")
    pass(179)
    expect(drawnLine()?.classList.contains("quiet")).toBe(false)
    expect(host.querySelector(".progress-took")?.textContent).toBe("2m 59s")
    expect(host.querySelector(".progress-heard")?.textContent).toBe("updated 2m 59s ago")
    pass(1)
    expect(drawnLine()?.classList.contains("quiet")).toBe(true)
    expect(host.querySelector(".progress-quiet")?.textContent).toBe("No activity for 3m")
    expect(host.querySelector(".progress-heard")).toBeNull()
    pass(60)
    expect(host.querySelector(".progress-quiet")?.textContent).toBe("No activity for 4m")
    expect(drawnLine()?.getAttribute("title")).toContain("No activity for 4m")
  })

  it("never turns amber with the setting at 0", () => {
    const host = line(base, 0)
    pass(3_600)
    expect(host.querySelector(".progress-line.quiet")).toBeNull()
    expect(host.querySelector(".progress-quiet")).toBeNull()
  })
})

describe("the line drawn", () => {
  it("is a status with a mark of its state, its label, how long, what it does, and its step", () => {
    const host = line({ ...base, doing: "Thinking", step: "Step 3 of 7: Run the tests" })
    const status = host.querySelector("[role=status]")
    expect(status?.className).toBe("progress-line working")
    expect(status?.querySelector(".run-mark")?.className).toBe("run-mark working")
    expect(status?.querySelector(".progress-state")?.textContent).toBe("Working")
    expect(status?.querySelector(".progress-doing")?.textContent).toBe("Thinking")
    expect(status?.querySelector(".progress-step")?.textContent).toBe("Step 3 of 7: Run the tests")
  })

  it("draws the carry-on countdown as a restarting line in amber's class with the seconds left", () => {
    const host = line({
      ...base,
      state: "idle",
      label: "Restarted",
      reason: "agent was reloaded",
      since: null,
      heard: null,
      countsTo: at(START + 5000),
    })
    const status = host.querySelector("[role=status]")
    expect(status?.className).toBe("progress-line idle restarting")
    expect(status?.querySelector(".progress-state")?.textContent).toBe("Restarted: agent was reloaded")
    expect(status?.querySelector(".progress-doing")?.textContent).toBe("carrying on in 5s")
  })

  it("makes its step a button for the plan only when there is one to show", () => {
    const plain = line({ ...base, step: "Step 1 of 2: Read" })
    expect(plain.querySelector("button.progress-step")).toBeNull()
    const planned = line({ ...base, step: "Step 1 of 2: Read", plan: "plan" })
    const button = planned.querySelector("button.progress-step")
    expect(button?.getAttribute("aria-haspopup")).toBe("dialog")
    expect(button?.getAttribute("aria-expanded")).toBe("false")
  })

  it("names Claude's plan unless another agent is named", () => {
    const planned = { ...base, step: "Step 1 of 2: Read", plan: "plan" }
    const claude = line(planned).querySelector("button.progress-step")
    expect(claude?.getAttribute("title")).toBe("Show Claude's plan")
    const codex = line({ ...planned, agentName: "Codex" }).querySelector("button.progress-step")
    expect(codex?.getAttribute("title")).toBe("Show Codex's plan")
  })

  it("stops ticking once it's idle", () => {
    const host = line({ ...base, state: "idle", label: "Idle", since: null, heard: null })
    expect(host.querySelector(".progress-took")).toBeNull()
    expect(host.querySelector(".progress-line")?.textContent).toBe("Idle")
  })
})

const STATES: ReadonlyArray<[Progress, RunState, string]> = [
  [{ ...base, state: "working", doing: "Thinking" }, "working", "Working · 0s · Thinking · updated just now"],
  [
    { ...base, state: "waiting", label: "Waiting on you", doing: "Run npm test" },
    "waiting",
    "Waiting on you · 0s · Run npm test",
  ],
  [{ ...base, state: "idle", label: "Idle", since: null, heard: null }, "idle", "Idle"],
  [
    { ...base, state: "stopped", label: "Stopped", reason: "the agent crashed", since: null, heard: null },
    "stopped",
    "Stopped: the agent crashed",
  ],
]

const daemon = (answer: Progress | null, answers: Record<string, Progress | null> = {}) => {
  const channel = new MessageChannel()
  channels.push(channel)
  channel.port2.onmessage = ({ data }) => {
    const message = JSON.parse(data)
    if (message._tag !== "watch") return
    const given = message.query in answers ? answers[message.query] : answer
    const wire = given && JSON.stringify(given, (_key, value) => (typeof value === "bigint" ? String(value) : value))
    channel.port2.postMessage(JSON.stringify({ _tag: "answer", id: message.id, answer: wire ?? "null" }))
  }
  return new Connection(channel.port1)
}

const dotted = async (answer: Progress | null, kind = "mozaic:terminal") => {
  const registry = AtomRegistry.make({
    initialValues: [
      [connectionAtom, AsyncResult.success(daemon(answer))],
      [extensionSettingsAtom(PKG), AsyncResult.success({ value: { [fieldKey("no-activity-after")]: 180 } })],
    ],
  })
  registry.set(panelStateTablesAtom, [
    { pkg: PKG, table: JSON.stringify({ query: "claude-state", kinds: ["mozaic:terminal"] }) },
  ])
  const host = drawn(registry, createElement(PanelDot, { kind, panel: "terminal:a" }))
  return host
}

const TERMINAL = "mozaic:terminal"

const both = async (agent: Progress | null, terminal: Progress | null) => {
  const registry = AtomRegistry.make({
    initialValues: [
      [
        connectionAtom,
        AsyncResult.success(
          daemon(null, { "mozaic:agent/claude-state": agent, "mozaic:terminal/command-state": terminal }),
        ),
      ],
      [extensionSettingsAtom(PKG), AsyncResult.success({ value: { [fieldKey("no-activity-after")]: 180 } })],
    ],
  })
  registry.set(panelStateTablesAtom, [
    { pkg: PKG, table: JSON.stringify({ query: "claude-state", kinds: [TERMINAL] }) },
    { pkg: TERMINAL, table: JSON.stringify({ query: "command-state", kinds: [TERMINAL] }) },
  ])
  return drawn(registry, createElement(PanelDot, { kind: TERMINAL, panel: "terminal:a" }))
}

describe("the state a panel shows when several extensions answer for it", () => {
  const wait = (state: RunState): Progress => ({ ...base, state, label: state, since: null, heard: null })

  it("takes the worst state: waiting on you, then failed, then working, then the rest", () => {
    const standings = (...states: RunState[]) => states.map((state) => ({ progress: wait(state) }))
    expect(worstOf(standings("working", "failed"))?.progress.state).toBe("failed")
    expect(worstOf(standings("failed", "waiting"))?.progress.state).toBe("waiting")
    expect(worstOf(standings("idle", "working"))?.progress.state).toBe("working")
    expect(worstOf(standings("done", "idle", "stopped"))?.progress.state).toBe("stopped")
    expect(worstOf([])).toBeNull()
  })

  it("keeps the first of two in the same state", () => {
    const first = { pkg: "a", progress: wait("working") }
    expect(worstOf([first, { pkg: "b", progress: wait("working") }])).toBe(first)
  })

  it("draws the failed command's mark over Claude's idle one, and Claude's waiting over a failed command", async () => {
    const failed = await both(wait("idle"), wait("failed"))
    await vi.waitFor(() => expect(failed.querySelector(".run-mark")?.className).toBe("run-mark failed"))
    const waiting = await both(wait("waiting"), wait("failed"))
    await vi.waitFor(() => expect(waiting.querySelector(".run-mark")?.className).toBe("run-mark waiting"))
    const only = await both(null, wait("working"))
    await vi.waitFor(() => expect(only.querySelector(".run-mark")?.className).toBe("run-mark working"))
  })
})

describe("the dot on a panel's title bar and tab", () => {
  it.each(STATES)("draws a %# dot of its own shape that reads out what the line says", async (answer, state, text) => {
    const host = await dotted(answer)
    await vi.waitFor(() => expect(host.querySelector(".panel-dot")).not.toBeNull())
    const dot = host.querySelector(".panel-dot")
    expect(dot?.getAttribute("role")).toBe("img")
    expect(dot?.getAttribute("aria-label")).toBe(text)
    expect(dot?.getAttribute("title")).toBe(text)
    expect(dot?.querySelector(".run-mark")?.className).toBe(`run-mark ${state}`)
  })

  it("draws nothing for a panel of another kind, or one the extension has no state for", async () => {
    const other = await dotted(STATES[0]?.[0] ?? base, "mozaic:web")
    await vi.waitFor(() => expect(other.querySelector(".panel-dot")).toBeNull())
    const none = await dotted(null)
    await vi.waitFor(() => expect(none.querySelector(".panel-dot")).toBeNull())
  })
})
