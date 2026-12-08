import { describe, expect, it } from "vitest"
import { MENU_COMMANDS } from "../src/main/shortcuts.ts"
import { clashes, recorded, sameKeys, shownKeys } from "../src/renderer/shortcutKeys.ts"

const press = (code: string, held: { ctrl?: boolean; alt?: boolean; shift?: boolean; meta?: boolean } = {}) => ({
  code,
  ctrlKey: held.ctrl ?? false,
  altKey: held.alt ?? false,
  shiftKey: held.shift ?? false,
  metaKey: held.meta ?? false,
})

describe("shortcuts", () => {
  it("show as the Mac writes them, modifiers in the Mac's order", () => {
    expect(shownKeys("CmdOrCtrl+T")).toBe("⌘T")
    expect(shownKeys("Shift+CmdOrCtrl+]")).toBe("⇧⌘]")
    expect(shownKeys("Shift+Alt+CmdOrCtrl+Left")).toBe("⌥⇧⌘←")
    expect(shownKeys("Ctrl+Shift+Tab")).toBe("⌃⇧⇥")
    expect(shownKeys("")).toBe("None")
    expect(sameKeys("Command+Shift+]", "Shift+CmdOrCtrl+]")).toBe(true)
    expect(sameKeys("", "")).toBe(false)
  })

  it("record a key with a command, control, or option key held, or a function key alone", () => {
    expect(recorded(press("KeyT", { meta: true, alt: true }))).toBe("Alt+CmdOrCtrl+T")
    expect(recorded(press("BracketRight", { meta: true, shift: true }))).toBe("Shift+CmdOrCtrl+]")
    expect(recorded(press("ArrowLeft", { ctrl: true }))).toBe("Ctrl+Left")
    expect(recorded(press("F5"))).toBe("F5")
    expect(recorded(press("KeyF"))).toBeNull()
    expect(recorded(press("KeyT", { shift: true }))).toBeNull()
    expect(recorded(press("MetaLeft", { meta: true }))).toBeNull()
  })

  it("name the other commands a shortcut is already on", () => {
    const commands = MENU_COMMANDS.flatMap(({ commands }) => commands)
    const terminal = commands.find(({ command }) => command === "new-terminal")
    if (!terminal) throw new Error("no New Terminal")
    expect(clashes(commands, {}, terminal)).toEqual([])
    expect(clashes(commands, { "new-terminal": "CmdOrCtrl+N" }, terminal).map(({ label }) => label)).toEqual([
      "New Workspace…",
    ])
  })

  it("list Split Right and Split Down in the Window menu, on keys nothing else uses", () => {
    const commands = MENU_COMMANDS.flatMap(({ commands }) => commands)
    const windowMenu = MENU_COMMANDS.find(({ menu }) => menu === "Window")?.commands ?? []
    const found = (command: string) => commands.find((each) => each.command === command)
    expect(windowMenu.map(({ command }) => command)).toEqual(expect.arrayContaining(["split-right", "split-down"]))
    expect(found("split-right")).toMatchObject({ label: "Split Right", keys: "CmdOrCtrl+D" })
    expect(found("split-down")).toMatchObject({ label: "Split Down", keys: "Shift+CmdOrCtrl+D" })
    expect(found("split-alone")).toMatchObject({ keys: "" })
    for (const command of ["split-right", "split-down"]) {
      const each = found(command)
      if (!each) throw new Error(`no ${command}`)
      expect(clashes(commands, {}, each)).toEqual([])
    }
  })
})
