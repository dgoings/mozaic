import { createHighlighterCore, type GrammarState, type HighlighterCore, type ThemedToken } from "shiki/core"
import { createJavaScriptRegexEngine } from "shiki/engine/javascript"
import { GRAMMARS as SHIKI } from "./syntaxGrammars.ts"
import { ROLE_THEME, type Role, roleOfColor, roleTheme } from "./syntaxRoles.ts"
import { SCOPES } from "./syntaxScopes.ts"
import { VENDORED } from "./vendoredGrammars.ts"

export type Run = { readonly text: string; readonly role: Role | null }

const MAX_LINE = 20_000
const DEFAULT_RUN_TIME_LIMIT = 500
const DEFAULT_LINE_TIME_LIMIT = 50

const limits = { run: DEFAULT_RUN_TIME_LIMIT, line: DEFAULT_LINE_TIME_LIMIT }

export const limitTokenizingTo = (run: number, line: number) => {
  limits.run = run
  limits.line = line
}

const loaded = new Set<string>()
const loading = new Map<string, Promise<void>>()
let highlighter: HighlighterCore | null = null
let starting: Promise<HighlighterCore> | null = null

const started = () => {
  starting ??= createHighlighterCore({
    themes: [roleTheme(SCOPES) as never],
    langs: [],
    engine: createJavaScriptRegexEngine(),
  }).then((made) => {
    highlighter = made
    return made
  })
  return starting
}

const GRAMMARS = { ...SHIKI, ...VENDORED }

export const grammarIds = Object.keys(GRAMMARS)

export const grammarReady = (id: string) => loaded.has(id)

export const loadGrammar = (id: string): Promise<void> => {
  const grammar = GRAMMARS[id]
  if (!grammar || loaded.has(id)) return Promise.resolve()
  const pending =
    loading.get(id) ??
    Promise.all([started(), grammar.load()]).then(async ([made, { default: input }]) => {
      await made.loadLanguage(input)
      loaded.add(id)
      loading.delete(id)
    })
  loading.set(id, pending)
  return pending
}

const merged = (runs: readonly Run[]): Run[] => {
  const out: Run[] = []
  for (const run of runs) {
    const last = out.at(-1)
    if (last && last.role === run.role) out[out.length - 1] = { text: last.text + run.text, role: run.role }
    else out.push(run)
  }
  return out
}

const runsFrom = (tokens: readonly ThemedToken[]) =>
  merged(tokens.map((token) => ({ text: token.content, role: roleOfColor(token.color) })))

export const runsOf = (code: string, id: string): Run[][] | null => {
  if (!highlighter || !loaded.has(id)) return null
  return highlighter
    .codeToTokensBase(code, {
      lang: id,
      theme: ROLE_THEME,
      tokenizeMaxLineLength: MAX_LINE,
      tokenizeTimeLimit: limits.run,
    })
    .map(runsFrom)
}

export type LineState = GrammarState

type Stacked = { getInternalStack(): { equals(other: unknown): boolean } }

export const sameState = (a: LineState | null, b: LineState | null) =>
  a === b ||
  (a !== null &&
    b !== null &&
    (a as unknown as Stacked).getInternalStack().equals((b as unknown as Stacked).getInternalStack()))

export type TokenizedLine = { readonly runs: readonly Run[]; readonly end: LineState }

export const tokenizedLine = (id: string, text: string, start: LineState | null): TokenizedLine | null => {
  if (!highlighter || !loaded.has(id)) return null
  const tokens = highlighter.codeToTokensBase(text, {
    lang: id,
    theme: ROLE_THEME,
    grammarState: start ?? undefined,
    tokenizeMaxLineLength: MAX_LINE,
    tokenizeTimeLimit: limits.line,
  })
  const end = highlighter.getLastGrammarState(tokens)
  return end ? { runs: runsFrom(tokens[0] ?? []), end } : null
}

export const COMMON = ["typescript", "rust", "shellscript", "markdown", "json"] as const

export const warmUp = () => {
  const idle = window.requestIdleCallback ?? ((run: () => void) => window.setTimeout(run, 200))
  const next = (rest: readonly string[]) => {
    const [id, ...others] = rest
    if (!id) return
    idle(
      () =>
        void loadGrammar(id).then(
          () => next(others),
          () => undefined,
        ),
    )
  }
  next(COMMON)
}
