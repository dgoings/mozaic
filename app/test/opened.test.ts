// @vitest-environment jsdom
import { RegistryContext } from "@effect/atom-react"
import { fieldKey } from "@mozaic/wit-json"
import { Schema } from "effect"
import { AsyncResult, AtomRegistry } from "effect/reactivity"
import { act, createElement } from "react"
import { createRoot, type Root } from "react-dom/client"
import { afterEach, describe, expect, it, vi } from "vitest"
import { type OpenedPanels, Panel } from "../src/generated/mozaic_ui.ts"
import type { Workspace } from "../src/generated/mozaic_workspace.ts"
import {
  aboutAtom,
  connectionAtom,
  extensionSettingsAtom,
  offeredPanelsAtom,
  openedAtom,
  revealAllAtom,
  revealAtom,
  workspacesAtom,
} from "../src/renderer/atoms.ts"
import { Connection } from "../src/renderer/connection.ts"
import { OpenedView } from "../src/renderer/OpenedView.tsx"
import { openedWords } from "../src/renderer/opened.ts"
import { StepOpened } from "../src/renderer/StepsView.tsx"

const PKG = "mozaic:agent"
const roots: Root[] = []
const channels: MessageChannel[] = []

vi.stubGlobal(
  "ResizeObserver",
  class {
    observe() {}
    disconnect() {}
  },
)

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
  const asked: { readonly typ: string; readonly strm: string; readonly payload: unknown }[] = []
  channel.port2.onmessage = ({ data }) => {
    const { id, strm, typ, payload } = JSON.parse(data)
    if (typeof payload !== "string") return
    asked.push({ typ, strm, payload: JSON.parse(payload) })
    channel.port2.postMessage(JSON.stringify({ _tag: "replied", id, reply: '{"_tag":"ok","value":null}' }))
  }
  return { connection: new Connection(channel.port1), asked }
}

const web = {
  pkg: "mozaic:web",
  kind: "mozaic:web",
  panel: Schema.decodeUnknownSync(Panel)({ title: "Web page", query: "body" }),
}

const workspace = (panels: readonly string[]): Workspace => ({
  workspace: "mozaic",
  name: "mozaic",
  glyph: "◆",
  color: "blue",
  panels: panels.map((panel) => ({ panel, kind: "mozaic:web" })),
  groups: [],
  folders: [],
})

const notice = (panels: readonly string[], floating = false): OpenedPanels => ({
  panels,
  style: "opened-notice",
  floating,
  seen: { request: "clear-opened", payload: JSON.stringify({ panels }) },
  agentName: null,
})

const draw = (opened: OpenedPanels, held: readonly string[], style = "line", step = false) => {
  Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true)
  const { connection, asked } = daemon()
  const registry = AtomRegistry.make({
    initialValues: [
      [connectionAtom, AsyncResult.success(connection)],
      [workspacesAtom, AsyncResult.success({ value: [workspace(held)] })],
      [openedAtom, AsyncResult.success({ value: "mozaic" })],
      [aboutAtom, new Map(held.map((panel) => [panel, { cwd: null, key: null, name: `${panel}.html` }]))],
      [offeredPanelsAtom, new Map([[web.kind, web]])],
      [extensionSettingsAtom(PKG), AsyncResult.success({ value: { [fieldKey("opened-notice")]: style } })],
    ],
  })
  const host = document.createElement("div")
  document.body.append(host)
  const root = createRoot(host)
  roots.push(root)
  act(() =>
    root.render(
      createElement(
        RegistryContext.Provider,
        { value: registry },
        step
          ? createElement(StepOpened, { panels: opened.panels, agent: opened.agentName, connection })
          : createElement(OpenedView, { connection, stream: "terminal:a", pkg: PKG, opened }),
      ),
    ),
  )
  return { host, registry, asked }
}

const click = (element: Element | null | undefined) =>
  act(() => element?.dispatchEvent(new MouseEvent("click", { bubbles: true })))

describe("the notice of a panel Claude opened", () => {
  it("is a line naming the panel, which shows it and clears the notice when clicked", async () => {
    const { host, registry, asked } = draw(notice(["a"]), ["a"])
    expect(host.querySelector(".opened-line")?.textContent).toContain("a.html opened beside this terminal")
    click(host.querySelector(".opened-link"))
    expect(registry.get(revealAtom)).toEqual({ panel: "a", tab: false })
    await vi.waitFor(() =>
      expect(asked).toEqual([{ typ: "mozaic:agent/clear-opened", strm: "terminal:a", payload: { panels: ["a"] } }]),
    )
  })

  it("says which agent opened the panel, Claude when none is named", () => {
    const claude = draw(notice(["a"]), ["a"])
    expect(claude.host.querySelector(".opened-link")?.getAttribute("title")).toBe("Show a.html, which Claude opened")
    const codex = draw({ ...notice(["a"]), agentName: "Codex" }, ["a"])
    expect(codex.host.querySelector(".opened-link")?.getAttribute("title")).toBe("Show a.html, which Codex opened")
    const several = draw({ ...notice(["a", "b"]), agentName: "Codex" }, ["a", "b"])
    expect(several.host.querySelector(".opened-link")?.getAttribute("title")).toBe("Show the 2 panels Codex opened")
  })

  it("says which agent ran the step that opened it, Claude when none is named", () => {
    const claude = draw(notice(["a"]), ["a"], "line", true)
    expect(claude.host.querySelector(".tool-file")?.getAttribute("title")).toBe("Show a.html, which Claude opened")
    const codex = draw({ ...notice(["a"]), agentName: "Codex" }, ["a"], "line", true)
    expect(codex.host.querySelector(".tool-file")?.getAttribute("title")).toBe("Show a.html, which Codex opened")
  })

  it("is drawn only in the style the setting picks: a line, or a chip with × that only clears", async () => {
    const asLine = draw(notice(["a"], true), ["a"], "line")
    expect(asLine.host.querySelector(".opened-float")).toBeNull()
    const asChip = draw(notice(["a"], true), ["a"], "chip")
    expect(asChip.host.querySelector(".opened-float .opened-chip")?.textContent).toContain("a.html")
    click(asChip.host.querySelector(".opened-float button[aria-label='Dismiss']"))
    await vi.waitFor(() => expect(asChip.asked.map(({ typ }) => typ)).toEqual(["mozaic:agent/clear-opened"]))
    expect(asChip.registry.get(revealAtom)).toBeNull()
    const otherLine = draw(notice(["a"]), ["a"], "chip")
    expect(otherLine.host.querySelector(".opened-line")).toBeNull()
  })

  it("leaves out panels that have closed, and draws nothing once none are left", () => {
    const some = draw(notice(["a", "b"]), ["b"])
    expect(some.host.querySelector(".opened-link")?.textContent).toContain("b.html")
    const none = draw(notice(["a"]), [])
    expect(none.host.querySelector(".opened-line")).toBeNull()
  })

  it("counts several and lists them, with Show all and Show in canvas", () => {
    const { host, registry } = draw(notice(["a", "b", "c"]), ["a", "b", "c"])
    expect(host.querySelector(".opened-link")?.textContent).toContain("3 web pages opened")
    click(host.querySelector(".opened-link"))
    const items = [...document.querySelectorAll("[role='menuitem']")].map((item) => item.textContent)
    expect(items).toEqual(["Web page a.html", "Web page b.html", "Web page c.html", "Show all 3", "Show in canvas"])
    click([...document.querySelectorAll("[role='menuitem']")].at(-1))
    expect(registry.get(revealAllAtom)).toEqual({ panels: ["a", "b", "c"], canvas: true })
  })

  it("goes straight to one of several panels from the list", () => {
    const { host, registry } = draw(notice(["a", "b"]), ["a", "b"])
    click(host.querySelector(".opened-link"))
    click(document.querySelectorAll("[role='menuitem']")[1])
    expect(registry.get(revealAtom)).toEqual({ panel: "b", tab: false })
  })
})

describe("what the notice says", () => {
  const panel = (kind: string, noun: string, title = "x") => ({ panel: title, kind, title, noun })

  it("names one panel, counts several of a kind, and says panels for a mix", () => {
    expect(openedWords([panel("w", "Web page", "syntax.html")])).toEqual({
      what: "syntax.html",
      said: "opened beside this terminal",
    })
    expect(openedWords([panel("w", "Web page"), panel("w", "Web page")]).what).toBe("2 web pages")
    expect(openedWords([panel("w", "Web page"), panel("f", "File")]).what).toBe("2 panels")
    const excerpt = { ...panel("f", "File"), excerpt: true }
    expect(openedWords([excerpt, excerpt, excerpt, excerpt])).toEqual({
      what: "4 places in the code",
      said: "opened beside this terminal",
    })
  })

  it("names the line of one place in the code", () => {
    const excerpt = { panel: "e", kind: "f", title: "reactor.rs", noun: "File", excerpt: true, line: 418 }
    expect(openedWords([excerpt])).toEqual({ what: "reactor.rs:418", said: "opened beside this terminal" })
  })
})
