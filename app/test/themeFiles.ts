import { existsSync, readdirSync, readFileSync } from "node:fs"

const root = new URL("../../", import.meta.url)

const manifestsUnder = (folder: string) => {
  const base = new URL(`${folder}/`, root)
  return readdirSync(base)
    .map((name) => new URL(`${name}/mozaic.toml`, base))
    .filter((path) => existsSync(path))
}

export const canvasManifest = () => readFileSync(new URL("extensions/canvas/mozaic.toml", root), "utf8")

export const themeManifests = () =>
  [...manifestsUnder("extensions"), ...manifestsUnder("templates")]
    .map((path) => readFileSync(path, "utf8"))
    .filter((toml) => /^\[\[theme\]\]$/m.test(toml))
