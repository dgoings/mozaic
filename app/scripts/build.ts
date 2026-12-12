import { copyFile, cp, mkdir, rename, rm, writeFile } from "node:fs/promises"
import path from "node:path"
import { transformAsync } from "@babel/core"
import type { BunPlugin } from "bun"
import { stylesheet } from "./stylesheet.ts"

const app = path.join(import.meta.dir, "..")
const src = path.join(app, "src")
const dist = path.join(app, "dist")
const intoFlag = process.argv.indexOf("--into")
const into = intoFlag > 0 ? process.argv[intoFlag + 1] : undefined
const next = into ? path.resolve(into) : path.join(app, "dist.next")

const reactCompiler: BunPlugin = {
  name: "react-compiler",
  setup(build) {
    build.onLoad({ filter: /\.tsx$/ }, async ({ path: file }) => {
      const compiled = await transformAsync(await Bun.file(file).text(), {
        filename: file,
        babelrc: false,
        configFile: false,
        parserOpts: { plugins: ["typescript", "jsx"] },
        plugins: [["babel-plugin-react-compiler", {}]],
      })
      if (!compiled?.code) throw new Error(`the React Compiler returned nothing for ${file}`)
      return { contents: compiled.code, loader: "tsx" }
    })
  },
}

const node = (entry: string, name: string) =>
  Bun.build({
    entrypoints: [path.join(src, entry)],
    outdir: next,
    naming: name,
    target: "node",
    format: "cjs",
    external: ["electron", "bufferutil", "utf-8-validate"],
  })

await rm(next, { recursive: true, force: true })
await mkdir(next, { recursive: true })
await Promise.all([
  node("main/main.ts", "main.cjs"),
  node("preload/preload.ts", "preload.cjs"),
  Bun.build({
    entrypoints: [path.join(src, "renderer/index.tsx")],
    outdir: next,
    naming: "renderer.js",
    target: "browser",
    format: "esm",
    splitting: true,
    plugins: [reactCompiler],
    define: { "process.env.NODE_ENV": JSON.stringify(process.env.NODE_ENV ?? "development") },
  }),
  copyFile(path.join(src, "renderer/index.html"), path.join(next, "index.html")),
  cp(path.join(app, "third-party"), path.join(next, "third-party"), { recursive: true }),
  writeFile(path.join(next, "styles.css"), stylesheet()),
  cp(path.join(src, "renderer/fonts"), path.join(next, "fonts"), { recursive: true }),
])
if (!into) {
  await rm(dist, { recursive: true, force: true })
  await rename(next, dist)
}
