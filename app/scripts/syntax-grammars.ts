import { readFile, writeFile } from "node:fs/promises"
import path from "node:path"
import { grammars } from "tm-grammars"

const app = path.join(import.meta.dir, "..")
const modules = path.join(app, "..", "node_modules")
const PERMISSIVE = new Set(["MIT", "Apache-2.0", "BSD-3-Clause", "ISC"])
const KEPT_ON_LEZER = new Set(["wit"])

type Grammar = { readonly name: string; readonly aliases?: readonly string[]; readonly license?: string }

const importsOf = async (name: string) => {
  const text = await readFile(path.join(modules, "@shikijs/langs/dist", `${name}.mjs`), "utf8")
  return [...text.matchAll(/^import \w+ from '\.\/([^']+)\.mjs'/gm)].map((match) => match[1] as string)
}

const notice = await readFile(path.join(modules, "tm-grammars/NOTICE"), "utf8")
const [header = "", ...sections] = notice.split(/\n={20,}\n/)
const filesOf = (section: string) =>
  (/^Files:\s+(.*?)\nLicense:/s.exec(section)?.[1] ?? "")
    .split(/[,\s]+/)
    .filter(Boolean)
    .map((file) => file.replace(/\.json$/, ""))

const licenses = new Map<string, string>()
for (const section of sections) {
  const spdx = /^SPDX:\s+(\S+)/m.exec(section)?.[1]
  if (spdx) for (const file of filesOf(section)) licenses.set(file, spdx)
}
for (const { name, license } of grammars as readonly Grammar[]) if (license) licenses.set(name, license)

const allowed = new Set(
  [...licenses].filter(([name, license]) => PERMISSIVE.has(license) && !KEPT_ON_LEZER.has(name)).map(([name]) => name),
)

const clean = async (name: string, seen = new Set<string>()): Promise<boolean> => {
  if (seen.has(name)) return true
  seen.add(name)
  if (!allowed.has(name)) return false
  const needs = await importsOf(name)
  const results = await Promise.all(needs.map((need) => clean(need, seen)))
  return results.every(Boolean)
}

const shipped: Grammar[] = []
for (const grammar of grammars as readonly Grammar[]) if (await clean(grammar.name)) shipped.push(grammar)

const entry = ({ name, aliases = [] }: Grammar) =>
  `  ${JSON.stringify(name)}: { aliases: ${JSON.stringify(aliases)}, load: () => import("@shikijs/langs/${name}") },`

await writeFile(
  path.join(app, "src/renderer/syntaxGrammars.ts"),
  [
    'import type { LanguageInput } from "shiki/core"',
    "",
    "export type Grammar = {",
    "  readonly aliases: readonly string[]",
    "  readonly load: () => Promise<{ readonly default: LanguageInput }>",
    "}",
    "",
    "export const GRAMMARS: Readonly<Record<string, Grammar>> = {",
    ...shipped.map(entry),
    "}",
    "",
  ].join("\n"),
)

const kept = new Set<string>()
const closure = async (name: string) => {
  if (kept.has(name)) return
  kept.add(name)
  for (const need of await importsOf(name)) await closure(need)
}
for (const { name } of shipped) await closure(name)

const used = sections.filter((section) => filesOf(section).some((file) => kept.has(file)))
const rule = `\n${"=".repeat(105)}\n`
await writeFile(
  path.join(app, "third-party/syntax-grammars-NOTICE.txt"),
  `${header.replace(/\n\nThe following files\/folders[^\n]*$/, "").trimEnd()}\n\nGrammars shipped with Mozaic: ${shipped.length}. Taken from tm-grammars 1.32.22; only grammars under MIT, Apache-2.0, BSD-3-Clause, or ISC.${rule}${used.join(rule)}\n`,
)
console.log(`${shipped.length} grammars, ${used.length} notices`)
