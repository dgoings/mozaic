import { writeFile } from "node:fs/promises"
import path from "node:path"
import catppuccin from "@shikijs/themes/catppuccin-frappe"
import type { Role, Scoped } from "../src/renderer/syntaxRoles.ts"

const FRAPPE: Readonly<Record<string, string>> = {
  "#f2d5cf": "rosewater",
  "#eebebe": "flamingo",
  "#f4b8e4": "pink",
  "#ca9ee6": "mauve",
  "#e78284": "red",
  "#ea999c": "maroon",
  "#ef9f76": "peach",
  "#e5c890": "yellow",
  "#a6d189": "green",
  "#81c8be": "teal",
  "#99d1db": "sky",
  "#85c1dc": "sapphire",
  "#8caaee": "blue",
  "#babbf1": "lavender",
  "#c6d0f5": "text",
  "#b5bfe2": "subtext1",
  "#a5adce": "subtext0",
  "#949cbb": "overlay2",
  "#838ba7": "overlay1",
  "#737994": "overlay0",
}

type Split = (last: string, selector: string) => Role | "plain"

const has = (pattern: RegExp) => (selector: string) => pattern.test(selector)

const HEADING = has(/(^|\.)heading|markup\.heading/)
const LINK = has(/link/)

const BY_HUE: Readonly<Record<string, Split>> = {
  mauve: () => "keyword",
  maroon: () => "parameter",
  green: (last) =>
    /^markup\.inserted/.test(last)
      ? "inserted"
      : /^(markup\.(inline\.)?raw|punctuation\.definition\.raw|markup\.inline\.raw)/.test(last)
        ? "code"
        : HEADING(last)
          ? "heading"
          : /group\.regexp|back-reference/.test(last)
            ? "escape"
            : "string",
  peach: (last, selector) =>
    /decorator|annotation/.test(selector)
      ? "attribute"
      : /^entity\.name\.module/.test(last)
        ? "namespace"
        : /^meta\.generic/.test(last)
          ? "type"
          : /^markup\.changed/.test(last)
            ? "changed"
            : HEADING(last)
              ? "heading"
              : /^support\.type\.exception/.test(last)
                ? "type"
                : /^support\.function\.builtin/.test(last)
                  ? "builtin"
                  : /^variable\.other\.readwrite/.test(last)
                    ? "parameter"
                    : /^(constant\.numeric|keyword\.other\.unit|constant\.character\.numeric|constant\.other\.unicode)/.test(
                          last,
                        )
                      ? "number"
                      : "constant",
  yellow: (last) =>
    /^(entity\.name\.namespace|entity\.name\.scope-resolution)/.test(last)
      ? "namespace"
      : /^(entity\.other\.attribute-name|meta\.attribute|meta\.annotation|punctuation\.definition\.attribute|support\.attribute)/.test(
            last,
          ) && !/\.css/.test(last)
        ? "attribute"
        : /^(keyword\.control\.directive|punctuation\.definition\.directive)/.test(last)
          ? "meta"
          : HEADING(last)
            ? "heading"
            : /character-class\.regexp/.test(last)
              ? "escape"
              : "type",
  blue: (last, selector) =>
    /^entity\.name\.tag\.yaml/.test(last)
      ? "property"
      : /^entity\.name\.tag/.test(last)
        ? "tag"
        : LINK(last)
          ? "link"
          : /macro/.test(selector)
            ? "macro"
            : /lifetime/.test(last)
              ? "builtin"
              : /^(support\.type\.property-name|punctuation\.support\.type\.property-name|entity\.name\.tag\.yaml|keyword\.other\.definition\.ini|variable\.other\.env|entity\.other\.attribute-name|tomlArrayKey|tomlTableKey)/.test(
                    last,
                  ) || /meta\.property-list variable/.test(selector)
                ? "property"
                : /^(meta\.diff|punctuation\.definition\.(from|to)-file)/.test(last)
                  ? "meta"
                  : /^support\.function\.builtin/.test(last)
                    ? "builtin"
                    : /(look-ahead|no-capture)/.test(last)
                      ? "escape"
                      : /^constant\.other\.haskell|^meta\.declaration\.data/.test(last)
                        ? "type"
                        : "function",
  red: (last, selector) =>
    /constant\.character\.entity|constant\.charactger\.entity/.test(selector)
      ? "escape"
      : /^variable\.language\.(this|self)|special\.self/.test(last)
        ? "self"
        : /^support\.function\.builtin/.test(last)
          ? "builtin"
          : /^constant\.language/.test(last)
            ? "constant"
            : /^constant\.character\.entity|^text\.html constant/.test(last)
              ? "escape"
              : /^markup\.deleted/.test(last)
                ? "deleted"
                : /^markup\.bold/.test(last)
                  ? "strong"
                  : /^markup\.italic/.test(last)
                    ? "emphasis"
                    : HEADING(last)
                      ? "heading"
                      : /attribute-name\.documentation/.test(last)
                        ? "parameter"
                        : /interpolation|variable/.test(last)
                          ? "operator"
                          : "keyword",
  pink: (last) =>
    /macro|metavariable/.test(last)
      ? "macro"
      : /^support\.class\.component/.test(last)
        ? "tag"
        : /^markup\.quote|punctuation\.definition\.quote/.test(last)
          ? "quote"
          : /^entity\.other\.document|anchor|alias/.test(last)
            ? "mark"
            : "escape",
  teal: (last, selector) =>
    /(enummember|meta\.enum|meta\.property\.object|constant\.other\.enum|enum\.graphql|constant\.character\.enum)/.test(
      selector,
    )
      ? "property"
      : /^(punctuation\.definition\.list|markup\.list|meta\.separator)/.test(last)
        ? "mark"
        : /macro/.test(last)
          ? "macro"
          : /preamble/.test(last)
            ? "keyword"
            : /shebang/.test(last)
              ? "comment"
              : "operator",
  sky: (last) =>
    /decorator/.test(last)
      ? "attribute"
      : /^support\.function|magic/.test(last)
        ? "function"
        : /property-name/.test(last)
          ? "property"
          : /fenced_code\.block\.language/.test(last)
            ? "meta"
            : /^punctuation\.(brackets\.angle|definition\.typeparameters)/.test(last)
              ? "punctuation"
              : "operator",
  sapphire: (last) => (HEADING(last) ? "heading" : "operator"),
  lavender: (last) => (LINK(last) ? "link" : HEADING(last) ? "heading" : "property"),
  flamingo: () => "escape",
  rosewater: (last) => (/^invalid/.test(last) ? "plain" : "escape"),
  overlay2: (last) =>
    /^comment|punctuation\.definition\.comment/.test(last)
      ? "comment"
      : /fenced_code|asciidoc/.test(last)
        ? "mark"
        : "punctuation",
  overlay1: () => "comment",
  overlay0: () => "comment",
  text: (last) => (/^comment/.test(last) ? "comment" : "plain"),
  subtext1: () => "plain",
  subtext0: () => "plain",
}

const STYLE_ONLY: readonly (readonly [RegExp, Role])[] = [
  [/^markup\.bold/, "strong"],
  [/^markup\.italic/, "emphasis"],
  [/^markup\.heading/, "heading"],
]

type TokenColor = {
  readonly scope?: string | readonly string[]
  readonly settings: { readonly foreground?: string }
}

const scoped = (tokenColors: readonly TokenColor[]): Scoped[] =>
  tokenColors.flatMap(({ scope, settings }) => {
    const selectors = typeof scope === "string" ? scope.split(",").map((part) => part.trim()) : (scope ?? [])
    const hue = settings.foreground ? (FRAPPE[settings.foreground.toLowerCase().slice(0, 7)] ?? null) : null
    return selectors.flatMap((selector): Scoped[] => {
      const last = selector.split(/\s+/).at(-1) ?? selector
      if (!hue) {
        const styled = STYLE_ONLY.find(([pattern]) => pattern.test(last))
        return styled ? [[selector, styled[1]]] : []
      }
      const split = BY_HUE[hue]
      return split ? [[selector, split(last, selector)]] : []
    })
  })

const WHOLE_LINE: readonly Scoped[] = [
  ["punctuation.definition.inserted.diff", "inserted"],
  ["punctuation.definition.deleted.diff", "deleted"],
  ["punctuation.definition.changed.diff", "changed"],
]

const rows = [...scoped(catppuccin.tokenColors as readonly TokenColor[]), ...WHOLE_LINE]
  .map(([selector, role]) => `  [${JSON.stringify(selector)}, ${JSON.stringify(role)}],`)
  .join("\n")

await writeFile(
  path.join(import.meta.dir, "../src/renderer/syntaxScopes.ts"),
  `import type { Scoped } from "./syntaxRoles.ts"\n\nexport const SCOPES: readonly Scoped[] = [\n${rows}\n]\n`,
)
console.log(rows.split("\n").length, "selectors")
