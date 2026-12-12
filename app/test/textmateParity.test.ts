import { readFileSync } from "node:fs"
import { join } from "node:path"
import { createHighlighterCore } from "shiki/core"
import { createJavaScriptRegexEngine } from "shiki/engine/javascript"
import { createOnigurumaEngine } from "shiki/engine/oniguruma"
import { describe, expect, it } from "vitest"
import { GRAMMARS } from "../src/renderer/syntaxGrammars.ts"
import { ROLE_THEME, roleTheme } from "../src/renderer/syntaxRoles.ts"
import { SCOPES } from "../src/renderer/syntaxScopes.ts"
import { VENDORED } from "../src/renderer/vendoredGrammars.ts"

const root = join(import.meta.dirname, "../..")

const FIXTURES: readonly (readonly [string, string])[] = [
  ["rust", "crates/mozaic-log/src/lib.rs"],
  ["typescript", "app/src/renderer/highlighting.ts"],
  ["tsx", "app/src/renderer/Diff.tsx"],
  ["shellscript", "scripts/worktree"],
  ["markdown", "README.md"],
  ["json", "app/package.json"],
  ["css", "app/src/renderer/styles/syntax.css"],
  ["angular-html", "app/src/renderer/index.html"],
  ["toml", "extensions/canvas/mozaic.toml"],
  ["yaml", "lefthook.yml"],
]

const colored = async (engine: Parameters<typeof createHighlighterCore>[0]["engine"], id: string) => {
  const grammar = await { ...GRAMMARS, ...VENDORED }[id]?.load()
  if (!grammar) throw new Error(`no grammar ${id}`)
  return createHighlighterCore({ themes: [roleTheme(SCOPES) as never], langs: [grammar.default], engine })
}

const flat = (highlighter: Awaited<ReturnType<typeof colored>>, code: string, lang: string) =>
  highlighter
    .codeToTokensBase(code, { lang, theme: ROLE_THEME, tokenizeTimeLimit: 0 })
    .map((line) => line.map((token) => `${token.content}\u0000${token.color}`).join("\u0001"))

describe("the JavaScript regex engine against Oniguruma, VS Code's own", () => {
  for (const [lang, file] of FIXTURES) {
    it(`reads ${file} token for token the same`, async () => {
      const code = readFileSync(join(root, file), "utf8")
      const js = await colored(createJavaScriptRegexEngine(), lang)
      const oniguruma = await colored(await createOnigurumaEngine(import("shiki/wasm")), lang)
      const [a, b] = [flat(oniguruma, code, lang), flat(js, code, lang)]
      expect(b.filter((line, at) => line !== a[at])).toEqual([])
    }, 30_000)
  }
})
