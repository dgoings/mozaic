import hljs from "highlight.js/lib/core"
import bash from "highlight.js/lib/languages/bash"
import c from "highlight.js/lib/languages/c"
import cpp from "highlight.js/lib/languages/cpp"
import csharp from "highlight.js/lib/languages/csharp"
import css from "highlight.js/lib/languages/css"
import diff from "highlight.js/lib/languages/diff"
import dockerfile from "highlight.js/lib/languages/dockerfile"
import go from "highlight.js/lib/languages/go"
import ini from "highlight.js/lib/languages/ini"
import java from "highlight.js/lib/languages/java"
import javascript from "highlight.js/lib/languages/javascript"
import json from "highlight.js/lib/languages/json"
import kotlin from "highlight.js/lib/languages/kotlin"
import makefile from "highlight.js/lib/languages/makefile"
import markdown from "highlight.js/lib/languages/markdown"
import python from "highlight.js/lib/languages/python"
import rust from "highlight.js/lib/languages/rust"
import shell from "highlight.js/lib/languages/shell"
import sql from "highlight.js/lib/languages/sql"
import swift from "highlight.js/lib/languages/swift"
import typescript from "highlight.js/lib/languages/typescript"
import xml from "highlight.js/lib/languages/xml"
import yaml from "highlight.js/lib/languages/yaml"
import { startsWithPrompt } from "./highlighting.ts"
import { describePath, languageNamed } from "./languages.ts"

hljs.registerLanguage("typescript", typescript)
hljs.registerLanguage("javascript", javascript)
hljs.registerLanguage("rust", rust)
hljs.registerLanguage("bash", bash)
hljs.registerLanguage("shell", shell)
hljs.registerLanguage("json", json)
hljs.registerLanguage("yaml", yaml)
hljs.registerLanguage("ini", ini)
hljs.registerLanguage("python", python)
hljs.registerLanguage("go", go)
hljs.registerLanguage("swift", swift)
hljs.registerLanguage("csharp", csharp)
hljs.registerLanguage("java", java)
hljs.registerLanguage("kotlin", kotlin)
hljs.registerLanguage("css", css)
hljs.registerLanguage("xml", xml)
hljs.registerLanguage("sql", sql)
hljs.registerLanguage("diff", diff)
hljs.registerLanguage("dockerfile", dockerfile)
hljs.registerLanguage("makefile", makefile)
hljs.registerLanguage("markdown", markdown)
hljs.registerLanguage("c", c)
hljs.registerLanguage("cpp", cpp)

export type Cue = "content" | "path" | "turn" | "guess"

export type Detected = { readonly fence: string; readonly cue: Cue }

export type DetectionContext = { readonly path?: string | null; readonly turn?: string | null }

export const RELEVANCE_FLOOR = 10

const SHEBANGS: readonly (readonly [RegExp, string])[] = [
  [/\b(ba|z|da|k)?sh\b/, "sh"],
  [/\b(node|deno|bun)\b/, "javascript"],
  [/\bpython[0-9.]*\b/, "python"],
  [/\bruby\b/, "ruby"],
]

const HLJS_FENCES: Readonly<Record<string, string>> = { bash: "sh", shell: "console", ini: "toml" }

const PROSE = new Set(["Markdown"])

const PATH_IN_TEXT = /(?:^|[\s`(])((?:[\w.~-]+\/)*[\w.-]+\.[A-Za-z]\w*)(?::\d+)*(?=$|[\s`),.:;])/g

const fromContent = (text: string): Detected | null => {
  const first = text.trimStart().split("\n")[0] ?? ""
  if (first.startsWith("#!")) {
    const hit = SHEBANGS.find(([pattern]) => pattern.test(first))
    if (hit) return { fence: hit[1], cue: "content" }
  }
  if (startsWithPrompt(text)) return { fence: "console", cue: "content" }
  if (/^(diff --git |--- a\/|@@ -\d)/.test(first)) return { fence: "diff", cue: "content" }
  if (/^[{[]/.test(first)) {
    try {
      JSON.parse(text)
      return { fence: "json", cue: "content" }
    } catch {
      return null
    }
  }
  return null
}

const fromPath = (path: string | null | undefined): Detected | null => {
  const description = path ? describePath(path) : null
  return description && !PROSE.has(description.name) ? { fence: description.name, cue: "path" } : null
}

const fromTurn = (language: string | null | undefined): Detected | null => {
  const description = language ? languageNamed(language) : null
  return description && !PROSE.has(description.name) ? { fence: description.name, cue: "turn" } : null
}

const fromGuess = (text: string): Detected | null => {
  const guess = hljs.highlightAuto(text)
  if (!guess.language || guess.relevance < RELEVANCE_FLOOR) return null
  const fence = HLJS_FENCES[guess.language] ?? guess.language
  return languageNamed(fence) || fence === "console" ? { fence, cue: "guess" } : null
}

export const detected = (text: string, context: DetectionContext, guessing: boolean): Detected | null =>
  fromContent(text) ?? fromPath(context.path) ?? fromTurn(context.turn) ?? (guessing ? fromGuess(text) : null)

export const lastPath = (text: string): string | null =>
  [...text.matchAll(PATH_IN_TEXT)]
    .map((match) => match[1] ?? "")
    .filter((path) => describePath(path))
    .at(-1) ?? null

const diffPath = (text: string) =>
  /^\+\+\+ (?:b\/)?(\S+)/m.exec(text)?.[1] ?? /^--- (?:a\/)?(\S+)/m.exec(text)?.[1] ?? null

const diffBody = (text: string) =>
  text
    .split("\n")
    .filter((line) => /^[+\- ]/.test(line) && !/^(\+\+\+|---) /.test(line))
    .map((line) => line.slice(1))
    .join("\n")

export const diffLanguage = (text: string, guessing: boolean): string | null =>
  (fromPath(diffPath(text)) ?? (guessing ? fromGuess(diffBody(text)) : null))?.fence ?? null
