// @vitest-environment jsdom
import { beforeAll, describe, expect, it } from "vitest"
import type { CodeColors } from "../src/generated/mozaic_canvas.ts"
import { languageNamed, preload } from "../src/renderer/languages.ts"
import { markdown, pageLanguage } from "../src/renderer/markdown.ts"

const html = (text: string, language: string | null = null, colors: CodeColors = "full") => {
  const holder = document.createElement("div")
  holder.append(markdown(text, language, colors))
  return holder.innerHTML
}

beforeAll(() => preload(["wit", "typescript", "rust", "json", "sh", "markdown"]))

describe("an agent's markdown", () => {
  it("renders as HTML with its code highlighted, WIT included", () => {
    const rendered = html("**Done.** See `a.rs`.\n\n```wit\nrecord turn { seq: u64 }\n```")
    expect(rendered).toContain("<strong>Done.</strong>")
    expect(rendered).toContain('<code class="path">a.rs</code>')
    expect(rendered).toContain('<span class="tok-keyword">record</span>')
    expect(rendered).toContain('<span class="tok-type">u64</span>')
  })

  it("colors inline code in the turn's language and leaves paths and plain words alone", () => {
    const rendered = html(
      "It ran `Math.max(removed.length, added.length)` in `app/src/renderer/diff.ts:62`.",
      "typescript",
    )
    expect(rendered).toContain('<span class="tok-function">max</span>')
    expect(rendered).toContain("removed<span")
    expect(rendered).toContain('<code class="path">app/src/renderer/diff.ts:62</code>')
    expect(html("Call `pairs` on `a < b`.")).toContain("<code>pairs</code>")
    expect(html("See `https://example.com/a.rs`.")).toContain("<code>https://example.com/a.rs</code>")
  })

  it("leaves names joined by hyphens, branches, and flags plain, though the turn has a language", () => {
    const rendered = html(
      "On `66256-standup-preference-settings`, pushed to `origin/66256-standup-preference-settings` and `origin/main` with `--no-verify`.",
      "typescript",
    )
    expect(rendered).toContain("<code>66256-standup-preference-settings</code>")
    expect(rendered).toContain("<code>origin/66256-standup-preference-settings</code>")
    expect(rendered).toContain("<code>origin/main</code>")
    expect(rendered).toContain("<code>--no-verify</code>")
    expect(html("It returns `count - 1`.", "typescript")).toContain("tok-")
  })

  it("when quiet, colors blocks whose language is named or evident, and plain colors nothing", () => {
    const text =
      "It prints `hello from <path>`.\n\n```ts\nconst port = 3000\n```\n\n```\nconst port = 3000\n```\n\nIn `a.ts`:\n\n```\nconst port = 3000\n```"
    const quiet = html(text, "typescript", "quiet")
    expect(quiet).toContain("<code>hello from &lt;path&gt;</code>")
    expect(quiet.match(/<span class="tok-keyword">const<\/span>/g)).toHaveLength(3)
    expect(html("```\nlet port = 3000\n```", null, "quiet")).toContain("<code>let port = 3000</code>")
    expect(html(text, "typescript", "plain")).not.toContain("tok-")
  })

  it("keeps no script, handler, or javascript link an agent writes", () => {
    const rendered = html(
      '<script>alert(1)</script><img src="x.png" onerror="alert(2)">\n\n[click](javascript:alert(3))',
    )
    expect(rendered).not.toContain("<script")
    expect(rendered).not.toContain("onerror")
    expect(rendered).toContain("<a>click</a>")
  })

  it("colors code inside a Markdown block in its own language", () => {
    const rendered = html("````markdown\n# Title\n\n```rust\nfn main() {}\n```\n````")
    expect(rendered).toContain('<span class="tok-heading')
    expect(rendered).toContain('<span class="tok-keyword">fn</span>')
  })
})

describe("a page's language", () => {
  const code = (language: string | null) => ({ _tag: "code", text: "x", language }) as const
  const md = (value: string) => ({ _tag: "markdown", value }) as const

  it("colors a page's inline code in its language on Full", async () => {
    const page = [code("typescript"), md("Reads `StandardPaydownCode.CheckTypeId` first.")]
    await languageNamed("typescript")?.load()
    await new Promise((resolve) => setTimeout(resolve, 50))
    expect(html("Reads `StandardPaydownCode.CheckTypeId` first.", pageLanguage(page))).toContain("tok-")
  })

  it("is the language most of its code is in, so its inline code can be colored", () => {
    const named = (blocks: Parameters<typeof pageLanguage>[0]) => languageNamed(pageLanguage(blocks) ?? "")?.name
    expect(named([code("csharp"), code("diff csharp"), code("typescript"), md("```cs\nx\n```")])).toBe("C#")
    expect(named([md("```ts\nx\n```"), code("typescript"), code("text")])).toBe("TypeScript")
    expect(pageLanguage([md("no code here"), code(null), code("text")])).toBeNull()
  })
})
