import { describe, expect, it } from "vitest"
import { landing, missing, shownFolder } from "../src/renderer/pathLinks.ts"

const found = ["/r/web/a.ts", "/r/web/deep/a.ts"]

describe("clicking a path that matches files", () => {
  it("opens the one match whatever the setting says", () => {
    for (const several of ["menu", "closest", "all"] as const)
      expect(landing(["/r/a.ts"], several)).toEqual({ kind: "open", paths: ["/r/a.ts"] })
  })

  it("asks which of several in a menu by default", () => {
    expect(landing(found, "menu")).toEqual({ kind: "pick", paths: found })
  })

  it("opens the nearest of several, the first the agent found, when that is the setting", () => {
    expect(landing(found, "closest")).toEqual({ kind: "open", paths: ["/r/web/a.ts"] })
  })

  it("opens every one of several when that is the setting", () => {
    expect(landing(found, "all")).toEqual({ kind: "open", paths: found })
  })

  it("says nothing matched", () => {
    expect(landing([], "menu")).toEqual({ kind: "missing" })
    expect(missing("settings-radio-row.component.ts", "JIS")).toBe(
      "Couldn't find `settings-radio-row.component.ts` in JIS",
    )
  })

  it("shows each match's folder from home", () => {
    expect(shownFolder("/Users/me/JIS/web/a.ts", "/Users/me")).toBe("~/JIS/web")
    expect(shownFolder("/tmp/x/a.ts", "/Users/me")).toBe("/tmp/x")
    expect(shownFolder("/Users/me/a.ts", "/Users/me")).toBe("~")
    expect(shownFolder("/tmp/a.ts", "")).toBe("/tmp")
  })
})
