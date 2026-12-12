// @vitest-environment jsdom
import { RegistryContext } from "@effect/atom-react"
import { AtomRegistry } from "effect/reactivity"
import { act, createElement } from "react"
import { createRoot, type Root } from "react-dom/client"
import { afterEach, describe, expect, it, vi } from "vitest"
import type { Block, Form } from "../src/generated/mozaic_ui.ts"
import { Connection } from "../src/renderer/connection.ts"
import { KitBlocks } from "../src/renderer/KitBlocks.tsx"

type Asked = { readonly typ: string; readonly payload: unknown }

const channels: MessageChannel[] = []
const roots: Root[] = []

afterEach(() => {
  for (const root of roots.splice(0)) act(() => root.unmount())
  for (const channel of channels.splice(0)) {
    channel.port1.close()
    channel.port2.close()
  }
})

const daemon = () => {
  const channel = new MessageChannel()
  channels.push(channel)
  const asked: Asked[] = []
  channel.port2.onmessage = ({ data }) => {
    const { id, typ, payload } = JSON.parse(data)
    asked.push({ typ, payload: JSON.parse(payload) })
    channel.port2.postMessage(JSON.stringify({ _tag: "replied", id, reply: '{"_tag":"ok","value":null}' }))
  }
  return { connection: new Connection(channel.port1), asked }
}

const drawn = (connection: Connection, blocks: readonly Block[]) => {
  Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true)
  const host = document.createElement("div")
  document.body.append(host)
  const root = createRoot(host)
  roots.push(root)
  const kit = createElement(KitBlocks, { connection, stream: "terminal:a", pkg: "mozaic:agent", blocks })
  act(() => root.render(createElement(RegistryContext.Provider, { value: AtomRegistry.make() }, kit)))
  return host
}

const WHERE = ["Diffs", "Claude's messages"]

const question = (text: string, picked: readonly string[], buttons: Form["buttons"]): Form => ({
  fields: [
    {
      name: "picked",
      label: text,
      input: {
        _tag: "picks",
        options: WHERE.map((label) => ({ value: label, label, description: null })),
        many: false,
      },
      value: JSON.stringify(picked),
      segmented: null,
    },
    { name: "other", label: "Other", input: { _tag: "line", value: "Your own answer" }, value: "", segmented: null },
  ],
  buttons,
  off: null,
  preview: null,
})

const button = (label: string, request: string, payload: object) => ({
  label,
  request: `mozaic:agent/${request}`,
  payload: JSON.stringify(payload),
  strm: null,
  confirm: null,
})

const answering = (key: string, text: string, picked: readonly string[]): Block => ({
  _tag: "form",
  ...question(text, picked, [
    button("Answer", "answer-question", { question: key, skip: false }),
    button("Skip", "answer-question", { question: key, skip: true }),
  ]),
})

const labelled = (host: HTMLElement, name: string) =>
  [...host.querySelectorAll("button")].find(
    (each) => each.getAttribute("aria-label") === name || each.firstChild?.textContent?.trim() === name,
  ) as HTMLButtonElement

const checked = (host: HTMLElement) =>
  [...host.querySelectorAll<HTMLInputElement>("input[type=radio]")]
    .filter((input) => input.checked)
    .map((input) => input.closest("label")?.querySelector(".kit-pick-text > span")?.textContent)

const pick = (host: HTMLElement, label: string) => {
  const input = [...host.querySelectorAll<HTMLInputElement>("input[type=radio]")].find(
    (each) => each.closest("label")?.textContent?.startsWith(label) === true,
  )
  act(() => input?.click())
}

const clicked = async (target: HTMLElement) => {
  await act(async () => target.click())
}

describe("Claude's questions in the window", () => {
  it("go back with ‹ to an answered question, its answer picked, and once it's changed show the one still waiting", async () => {
    const { connection, asked } = daemon()
    const host = drawn(connection, [
      { _tag: "pages", titles: ["Where", "When"], start: 1 },
      answering("1-1-0", "Where should answers show?", ["Diffs"]),
      answering("1-1-1", "When should they show?", []),
    ])
    expect(host.querySelector(".kit-pages-head")?.textContent).toContain("2 of 2")
    await clicked(labelled(host, "Previous"))
    expect(host.querySelector(".kit-pages-head")?.textContent).toContain("1 of 2")
    expect(checked(host)).toEqual(["Diffs"])
    pick(host, "Claude's messages")
    await clicked(labelled(host, "Answer"))
    await vi.waitFor(() => expect(asked).toHaveLength(1))
    expect(asked[0]).toEqual({
      typ: "mozaic:agent/answer-question",
      payload: { question: "1-1-0", skip: false, picked: ["Claude's messages"], other: "" },
    })
    await vi.waitFor(() => expect(host.querySelector(".kit-pages-head")?.textContent).toContain("2 of 2"))
  })

  it("change an answer on the answered card from its row, showing the one it replaced struck through", async () => {
    const { connection, asked } = daemon()
    const change = question(
      "Where should answers show?",
      ["Diffs"],
      [button("Change", "change-answer", { question: "1-1-0" })],
    )
    const host = drawn(connection, [
      {
        _tag: "facts",
        title: "Answered · 1 question",
        facts: [
          { label: "Where", value: "Diffs", tone: null, quoted: null, detail: null, was: "Claude's messages", change },
        ],
        rows: true,
      },
    ])
    expect(host.querySelector(".kit-fact-was s")?.textContent).toBe("Claude's messages")
    await clicked(labelled(host, "Change Where…"))
    expect(checked(host)).toEqual(["Diffs"])
    expect(document.activeElement).toBe(host.querySelector("input:checked"))
    pick(host, "Claude's messages")
    await clicked(labelled(host, "Cancel"))
    expect(host.querySelector("form")).toBeNull()
    expect(document.activeElement).toBe(labelled(host, "Change Where…"))
    await clicked(labelled(host, "Change Where…"))
    expect(checked(host)).toEqual(["Diffs"])
    pick(host, "Claude's messages")
    await clicked(labelled(host, "Change"))
    await vi.waitFor(() => expect(asked).toHaveLength(1))
    expect(asked[0]).toEqual({
      typ: "mozaic:agent/change-answer",
      payload: { question: "1-1-0", picked: ["Claude's messages"], other: "" },
    })
    await vi.waitFor(() => expect(host.querySelector("form")).toBeNull())
    expect(host.querySelector(".kit-facts dd")?.textContent).toContain("Diffs")
  })
})
