// @vitest-environment jsdom
import { readdirSync, readFileSync } from "node:fs"
import { join } from "node:path"
import { act, createElement } from "react"
import { createRoot } from "react-dom/client"
import { describe, expect, it } from "vitest"
import { NamedIcon } from "../src/renderer/icons.tsx"

const EXTENSIONS = join(import.meta.dirname, "../../extensions")
const COLORS = ["red", "orange", "yellow", "green", "teal", "cyan", "blue", "purple", "pink"]

const manifestKey = (name: string, key: string) => {
  const text = readFileSync(join(EXTENSIONS, name, "mozaic.toml"), "utf8")
  const top = text.split(/^\[/m)[0] ?? ""
  return new RegExp(`^${key} = "([^"]+)"`, "m").exec(top)?.[1]
}

const drawsIcon = (name: string) => {
  Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true)
  const host = document.createElement("span")
  act(() => createRoot(host).render(createElement(NamedIcon, { name, title: name })))
  return host.querySelector(`svg[data-icon="${name}"]`) !== null
}

describe("each built-in extension's icon and color", () => {
  for (const name of readdirSync(EXTENSIONS)) {
    it(`${name} names an icon the window draws and a palette color`, () => {
      const icon = manifestKey(name, "icon")
      expect(icon).toBeDefined()
      expect(drawsIcon(icon ?? "")).toBe(true)
      expect(COLORS).toContain(manifestKey(name, "color"))
    })
  }
})

describe("the icons an extension's menu entries name", () => {
  it("the window draws the arrow Send to… is listed with", () => {
    expect(drawsIcon("send")).toBe(true)
  })
})
