import { markdownLanguage, markdown as markdownSupport } from "@codemirror/lang-markdown"
import {
  type Language,
  LanguageDescription,
  LanguageSupport,
  LRLanguage,
  StreamLanguage,
  type StringStream,
} from "@codemirror/language"
import { languages as dataLanguages } from "@codemirror/language-data"
import { styleTags, Tag, tags } from "@lezer/highlight"
import { GRAMMARS as SHIKI } from "./syntaxGrammars.ts"
import { grammarReady, loadGrammar } from "./textmate.ts"
import { VENDORED } from "./vendoredGrammars.ts"

export type Parser = Language["parser"]

export const parameter = Tag.defineModifier("parameter")(tags.definition(tags.variableName))

const angles = 'TypeArgList/"<" TypeArgList/">" TypeParamList/"<" TypeParamList/">"'

const scriptTags = styleTags({
  "ParamList/VariableDefinition ParamList/ObjectPattern/PatternProperty/VariableDefinition ArrowFunction/VariableDefinition":
    parameter,
  "CallExpression/InstantiationExpression/VariableName": tags.function(tags.variableName),
  [angles]: tags.angleBracket,
})

const addedTags = {
  Rust: styleTags({
    "Parameter/BoundIdentifier Parameter/TuplePattern/BoundIdentifier ParamList/BoundIdentifier ParamList/TuplePattern/BoundIdentifier":
      parameter,
    "CallExpression/ScopedIdentifier/Identifier CallExpression/GenericFunction/Identifier CallExpression/GenericFunction/ScopedIdentifier/Identifier":
      tags.function(tags.variableName),
    [angles]: tags.angleBracket,
    '":" ParamList/"|"': tags.punctuation,
  }),
  TypeScript: scriptTags,
  TSX: scriptTags,
  JavaScript: scriptTags,
  JSX: scriptTags,
}

const WIT_KEYWORDS = new Set(
  "package interface world record variant enum flags resource func type use import export include static constructor as with".split(
    " ",
  ),
)
const WIT_TYPES = new Set(
  "u8 u16 u32 u64 s8 s16 s32 s64 f32 f64 bool char string list option result tuple future stream borrow own error-context".split(
    " ",
  ),
)
const WIT_NAMING = new Set(["record", "variant", "enum", "flags", "resource", "interface", "world", "type"])

const witLanguage = StreamLanguage.define<{ naming: boolean }>({
  name: "wit",
  startState: () => ({ naming: false }),
  token(stream, state) {
    if (stream.eatSpace()) return null
    if (stream.match("///")) {
      stream.skipToEnd()
      return "docComment"
    }
    if (stream.match("//")) {
      stream.skipToEnd()
      return "lineComment"
    }
    if (stream.match(/^[a-z][a-z0-9-]*:[a-z][a-z0-9-]*(\/[a-z][a-z0-9-]*)?(@[0-9][0-9.]*)?/)) return "namespace"
    if (stream.match(/^%?[a-z][a-z0-9-]*/i)) {
      const word = stream.current()
      if (WIT_KEYWORDS.has(word)) {
        state.naming = WIT_NAMING.has(word)
        return "keyword"
      }
      if (state.naming) {
        state.naming = false
        return "typeName.definition"
      }
      if (WIT_TYPES.has(word)) return "typeName.standard"
      if (stream.match(/^\s*:\s*func\b/, false)) return "variableName.function.definition"
      if (stream.match(/^\s*:/, false)) return "propertyName.definition"
      return "typeName"
    }
    if (stream.match(/^[0-9]+/)) return "number"
    if (stream.match("->")) return "punctuation"
    if (stream.match(/^[<>(){},;:=.*@/_]/)) return "punctuation"
    stream.next()
    return null
  },
})

type GrammarOnly = {
  readonly name: string
  readonly id: string
  readonly extensions?: readonly string[]
  readonly filename?: RegExp
}

export const GRAMMAR_ONLY: readonly GrammarOnly[] = [
  { name: "Svelte", id: "svelte", extensions: ["svelte"] },
  { name: "Astro", id: "astro", extensions: ["astro"] },
  { name: "Razor", id: "razor", extensions: ["cshtml", "razor"] },
  { name: "Blade", id: "blade", filename: /\.blade\.php$/ },
  { name: "Bicep", id: "bicep", extensions: ["bicep", "bicepparam"] },
  { name: "GraphQL", id: "graphql", extensions: ["graphql", "gql", "graphqls"] },
  { name: "Prisma", id: "prisma", extensions: ["prisma"] },
  { name: "Zig", id: "zig", extensions: ["zig"] },
  { name: "Nix", id: "nix", extensions: ["nix"] },
  { name: "Solidity", id: "solidity", extensions: ["sol"] },
  { name: "Gleam", id: "gleam", extensions: ["gleam"] },
  { name: "Mermaid", id: "mermaid", extensions: ["mmd", "mermaid"] },
  { name: "MDX", id: "mdx", extensions: ["mdx"] },
  { name: "JSONC", id: "jsonc", extensions: ["jsonc"] },
  { name: "JSON Lines", id: "jsonl", extensions: ["jsonl", "ndjson"] },
  { name: "Makefile", id: "make", extensions: ["mk", "mak"], filename: /^(GNU)?[Mm]akefile$/ },
  { name: "Batch", id: "bat", extensions: ["bat", "cmd"] },
  { name: "Fish", id: "fish", extensions: ["fish"] },
  { name: "Dotenv", id: "dotenv", extensions: ["env"], filename: /^\.env(\..+)?$/ },
  { name: "CSV", id: "csv", extensions: ["csv"] },
  { name: "TSV", id: "tsv", extensions: ["tsv"] },
  { name: "BibTeX", id: "bibtex", extensions: ["bib"] },
  { name: "Log", id: "log", extensions: ["log"] },
  { name: "HLSL", id: "hlsl", extensions: ["hlsl"] },
  { name: "WGSL", id: "wgsl", extensions: ["wgsl"] },
  { name: "GDScript", id: "gdscript", extensions: ["gd"] },
  { name: "Haml", id: "haml", extensions: ["haml"] },
  { name: "Odin", id: "odin", extensions: ["odin"] },
  { name: "Vala", id: "vala", extensions: ["vala"] },
  { name: "Mojo", id: "mojo", extensions: ["mojo"] },
  { name: "Nushell", id: "nushell", extensions: ["nu"] },
  { name: "Templ", id: "templ", extensions: ["templ"] },
  { name: "TypeSpec", id: "typespec", extensions: ["tsp"] },
  { name: "Lean", id: "lean", extensions: ["lean"] },
  { name: "Jsonnet", id: "jsonnet", extensions: ["jsonnet", "libsonnet"] },
  { name: "Pkl", id: "pkl", extensions: ["pkl"] },
  { name: "KDL", id: "kdl", extensions: ["kdl"] },
  { name: "Raku", id: "raku", extensions: ["raku", "rakumod"] },
  { name: "PostCSS", id: "postcss", extensions: ["pcss", "postcss"] },
  { name: "RON", id: "ron", extensions: ["ron"] },
  { name: "Emacs Lisp", id: "emacs-lisp", extensions: ["el"] },
  { name: "Fennel", id: "fennel", extensions: ["fnl"] },
  { name: "systemd", id: "systemd", extensions: ["service", "timer", "socket"] },
  { name: "Desktop entry", id: "desktop", extensions: ["desktop"] },
  { name: "Code owners", id: "codeowners", filename: /^CODEOWNERS$/ },
  { name: "Git commit", id: "git-commit", filename: /^COMMIT_EDITMSG$/ },
]

const skipped = (stream: StringStream) => {
  stream.skipToEnd()
  return null
}

const unstructured = new LanguageSupport(StreamLanguage.define({ token: skipped }))

const grammarOnly = ({ name, id, extensions, filename }: GrammarOnly) =>
  LanguageDescription.of({
    name,
    alias: [id],
    extensions: extensions ? [...extensions] : undefined,
    filename,
    support: unstructured,
  })

const unloaded = new Set<string>()

const nestedLanguage = (info: string) => {
  const name = info.trim().split(/\s/)[0] ?? ""
  requestLanguage(name)
  return languageNamed(name)
}

const tunedSupport = (name: string, support: LanguageSupport) => {
  const extra = addedTags[name as keyof typeof addedTags]
  if (!extra || !(support.language instanceof LRLanguage)) return support
  return new LanguageSupport(support.language.configure({ props: [extra] }), support.support)
}

const tuned = (description: LanguageDescription) =>
  LanguageDescription.of({
    name: description.name,
    alias: description.alias,
    extensions: description.extensions,
    filename: description.filename,
    load: async () =>
      description.name === "Markdown"
        ? markdownSupport({ base: markdownLanguage, codeLanguages: nestedLanguage })
        : tunedSupport(description.name, await description.load()),
  })

export const languages: readonly LanguageDescription[] = [
  ...dataLanguages.map(tuned),
  LanguageDescription.of({ name: "WIT", extensions: ["wit"], support: new LanguageSupport(witLanguage) }),
  ...GRAMMAR_ONLY.map(grammarOnly),
]

export const languageNamed = (name: string) => {
  const lower = name.trim().toLowerCase()
  if (lower === "") return null
  return (
    LanguageDescription.matchLanguageName(languages, lower, false) ??
    LanguageDescription.matchFilename(languages, `file.${lower}`)
  )
}

export const describePath = (path: string) => {
  const file =
    path
      .replace(/(:\d+)+$/, "")
      .split("/")
      .at(-1) ?? ""
  return LanguageDescription.matchFilename(languages, file)
}

const GRAMMARS = { ...SHIKI, ...VENDORED }

const GRAMMAR_FOR_NAME: Readonly<Record<string, string>> = {
  html: "angular-html",
  "properties files": "properties",
  "vb.net": "vb",
}

const grammarAliases: ReadonlyMap<string, string> = new Map(
  Object.entries(GRAMMARS).flatMap(([id, { aliases }]) => aliases.map((alias) => [alias, id] as const)),
)

const grammarNamed = (candidate: string) => {
  const id = GRAMMAR_FOR_NAME[candidate] ?? (candidate in GRAMMARS ? candidate : grammarAliases.get(candidate))
  return id === "html" ? "angular-html" : (id ?? null)
}

export const grammarFor = (name: string): string | null => {
  const lower = name.trim().toLowerCase()
  if (lower === "") return null
  const description = languageNamed(lower)
  const candidates = [lower, description?.name.toLowerCase(), ...(description?.alias ?? [])]
  for (const candidate of candidates) {
    const id = candidate ? grammarNamed(candidate) : null
    if (id) return id
  }
  return null
}

export const preload = async (names: readonly string[]) => {
  await Promise.all(
    names.flatMap((name) => {
      const id = grammarFor(name)
      return [languageNamed(name)?.load(), id ? loadGrammar(id) : undefined]
    }),
  )
}

const loadForColors = async (names: readonly string[]) => {
  await Promise.all(
    names.map((name) => {
      const id = grammarFor(name)
      return id ? loadGrammar(id) : languageNamed(name)?.load()
    }),
  )
}

export const parserFor = (name: string): Parser | null => languageNamed(name)?.support?.language.parser ?? null

export const canColor = (name: string) => {
  const id = grammarFor(name)
  return id ? grammarReady(id) : parserFor(name) !== null
}

export const requestLanguage = (name: string) => {
  const id = grammarFor(name)
  if (id ? !grammarReady(id) : languageNamed(name) && !parserFor(name)) unloaded.add(name)
}

export const loadRequested = (then: () => void) => {
  const names = [...unloaded]
  unloaded.clear()
  if (names.length > 0) void loadForColors(names).then(then, () => undefined)
}

export const drawWhenLoaded = (draw: () => void) => {
  let live = true
  const run = () => {
    draw()
    loadRequested(() => {
      if (live) run()
    })
  }
  run()
  return () => {
    live = false
  }
}
