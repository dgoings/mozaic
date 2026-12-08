import { execFileSync } from "node:child_process"
import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { describe, expect, it } from "vitest"

const RENDERER = path.resolve(import.meta.dirname, "../src/renderer")
const FONTS = path.join(RENDERER, "fonts")
const STYLES = path.join(RENDERER, "styles")
const BUILD = path.resolve(import.meta.dirname, "../scripts/build.ts")

const fontsCss = fs.readFileSync(path.join(STYLES, "fonts.css"), "utf8")
const named = [...fontsCss.matchAll(/url\("([^"]+)"\)/g)].map((match) => match[1] as string)

const cssFiles = (dir: string): string[] =>
  fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const full = path.join(dir, entry.name)
    if (entry.isDirectory()) return cssFiles(full)
    return entry.name.endsWith(".css") ? [full] : []
  })

describe("the bundled fonts", () => {
  it("names a font file in every face, each of which exists as a woff2 under fonts/", () => {
    expect(named.length).toBe(fontsCss.match(/@font-face/g)?.length)
    expect(named).toHaveLength(8)
    for (const url of named) {
      expect(url.startsWith("fonts/")).toBe(true)
      expect(url.endsWith(".woff2")).toBe(true)
      expect(fs.existsSync(path.join(RENDERER, url))).toBe(true)
    }
  })

  it("loads every face with font-display swap", () => {
    expect(fontsCss.match(/font-display:\s*swap;/g)).toHaveLength(8)
  })

  it("has an OFL.txt in every family folder and no font file outside the faces named", () => {
    const families = fs.readdirSync(FONTS, { withFileTypes: true }).filter((entry) => entry.isDirectory())
    expect(families.map((entry) => entry.name).sort()).toEqual([
      "chakra-petch",
      "doto",
      "ibm-plex-mono",
      "ibm-plex-sans",
    ])
    for (const family of families) {
      const license = fs.readFileSync(path.join(FONTS, family.name, "OFL.txt"), "utf8")
      expect(license).toContain("SIL OPEN FONT LICENSE Version 1.1")
    }
    const shipped = families.flatMap((family) =>
      fs
        .readdirSync(path.join(FONTS, family.name))
        .filter((file) => file.endsWith(".woff2"))
        .map((file) => `fonts/${family.name}/${file}`),
    )
    expect(shipped.sort()).toEqual([...named].sort())
  })

  it("is named by no stylesheet but fonts.css, so no shipped theme loads a face", () => {
    const families = ["Chakra Petch", "IBM Plex Sans", "IBM Plex Mono", "Doto"]
    for (const file of cssFiles(STYLES)) {
      if (path.basename(file) === "fonts.css") continue
      const source = fs.readFileSync(file, "utf8")
      for (const family of families) expect(source, `${file} names ${family}`).not.toContain(family)
    }
  })

  it("is copied next to styles.css by the build", () => {
    const into = fs.mkdtempSync(path.join(os.tmpdir(), "mozaic-fonts-"))
    try {
      execFileSync("bun", [BUILD, "--into", into], { stdio: "pipe", timeout: 120_000 })
      for (const url of named) expect(fs.existsSync(path.join(into, url))).toBe(true)
      expect(fs.existsSync(path.join(into, "fonts/doto/OFL.txt"))).toBe(true)
      expect(fs.readFileSync(path.join(into, "styles.css"), "utf8")).toContain("@font-face")
    } finally {
      fs.rmSync(into, { recursive: true, force: true })
    }
  }, 150_000)
})
