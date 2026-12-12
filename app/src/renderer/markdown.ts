import DOMPurify from "dompurify"
import { Marked } from "marked"
import type { CodeColors } from "../generated/mozaic_canvas.ts"
import type { Block } from "../generated/mozaic_ui.ts"
import { detected, diffLanguage, lastPath } from "./detection.ts"
import { isGitRef, isUrl, looksLikePath } from "./files.ts"
import { codeHtml, diffParts, escaped, isDiff } from "./highlighting.ts"
import { languageNamed } from "./languages.ts"

const fenceOf = (lang: string | undefined) => (lang ?? "").split(/\s/)[0] ?? ""

const hyphenatedName = /^-{0,2}[\w./]+(?:-[\w./]+)+$/

const readsAsName = (text: string) => hyphenatedName.test(text) || isGitRef(text)

const marked = (language: string | null, colors: CodeColors, brackets: boolean) => {
  let near: string | null = null
  return new Marked({
    async: false,
    walkTokens(token) {
      if (token.type === "paragraph" || token.type === "heading") near = lastPath(token.text) ?? near
      if (token.type !== "code" || colors === "plain" || fenceOf(token.lang) !== "") return
      const found = detected(token.text, { path: near, turn: language }, colors === "full")
      if (found) token.lang = found.fence
    },
    renderer: {
      code({ text, lang }) {
        const parts = diffParts(lang)
        const fence = colors === "plain" ? null : parts.fence
        const inner = isDiff(fence) ? (parts.inner ?? diffLanguage(text, colors === "full") ?? language) : null
        return `<pre><code>${codeHtml(text, fence, inner, brackets)}</code></pre>`
      },
      codespan({ text }) {
        if (looksLikePath(text) && !isUrl(text)) return `<code class="path">${escaped(text)}</code>`
        const colored = colors === "full" && language && !readsAsName(text)
        return `<code>${colored ? codeHtml(text, language, null, brackets) : escaped(text)}</code>`
      },
    },
  })
}

export const sanitized = (html: string) => DOMPurify.sanitize(html, { RETURN_DOM_FRAGMENT: true })

export const codeFragment = (text: string, language: string | null, inner: string | null = null, brackets = false) =>
  sanitized(codeHtml(text, language, inner, brackets))

export const markdown = (text: string, language: string | null = null, colors: CodeColors = "full", brackets = false) =>
  sanitized(marked(language, colors, brackets).parse(text) as string)

const PLAIN = new Set(["text", "plain", "plaintext", "txt"])

const fencesIn = (text: string) =>
  [...text.matchAll(/```([\w+#-]+)(?:[ \t]+([\w+#-]+))?/g)].map(([, first = "", second]) =>
    isDiff(first) ? (second ?? "") : first,
  )

const codeLanguage = (language: string | null) => {
  const { fence, inner } = diffParts(language)
  return inner ?? (isDiff(fence) ? null : fence)
}

export const pageLanguage = (blocks: readonly Block[]): string | null => {
  const counts = new Map<string, { readonly name: string; count: number }>()
  const names = blocks.flatMap((block) => {
    if (block._tag === "code") return [codeLanguage(block.language)]
    if (block._tag === "markdown") return fencesIn(block.value)
    return []
  })
  for (const name of names) {
    if (!name || PLAIN.has(name.toLowerCase())) continue
    const key = languageNamed(name)?.name ?? name.toLowerCase()
    const seen = counts.get(key)
    if (seen) seen.count += 1
    else counts.set(key, { name, count: 1 })
  }
  const most = [...counts.values()].reduce<{ readonly name: string; count: number } | null>(
    (best, each) => (best === null || each.count > best.count ? each : best),
    null,
  )
  return most?.name ?? null
}
