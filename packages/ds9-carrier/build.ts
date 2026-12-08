import { copyFileSync, mkdirSync } from "node:fs"
import { join, resolve } from "node:path"

const root = resolve(import.meta.dir, "../..")
const out = resolve(process.argv[2] ?? join(root, "extensions/ds9/link"))
mkdirSync(out, { recursive: true })

for (const entry of ["carrier", "holder", "attach"]) {
  const built = Bun.spawnSync(
    [
      "bun",
      "build",
      "--target=node",
      "--format=esm",
      `packages/ds9-carrier/src/${entry}.ts`,
      "--outfile",
      join(out, `${entry}.mjs`),
    ],
    { cwd: root, stdout: "ignore", stderr: "inherit" },
  )
  if (built.exitCode !== 0) process.exit(built.exitCode ?? 1)
}

const runtime = join(out, "runtime")
mkdirSync(runtime, { recursive: true })
for (const file of ["package.json", "package-lock.json"])
  copyFileSync(join(root, "packages/ds9-carrier/runtime", file), join(runtime, file))
