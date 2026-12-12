// @vitest-environment jsdom
import { beforeAll, describe, expect, it } from "vitest"
import { diffLanguage } from "../src/renderer/detection.ts"
import { hunks } from "../src/renderer/diff.ts"
import { editor } from "../src/renderer/editor.ts"
import { codeHtml, diffParts, highlightedHunk } from "../src/renderer/highlighting.ts"
import { languageNamed, parserFor, preload } from "../src/renderer/languages.ts"

beforeAll(() => preload(["rust", "typescript", "toml", "sh", "wit", "diff", "json", "markdown"]))

const classesIn = (html: string) =>
  [...new DOMParser().parseFromString(`<pre>${html}</pre>`, "text/html").querySelectorAll("span")].map(
    (shown) => `${shown.className}:${shown.textContent}`,
  )

describe("the one highlighter", () => {
  it("names every part of Rust the way Claude's messages and the editor do", async () => {
    const code =
      "pub fn open<T: Into<String>>(name: T, mut seen: u32) -> Self {\n    Self::new(name.into(), seen); // done\n}\n"
    const parent = document.createElement("div")
    document.body.append(parent)
    const view = editor(
      parent,
      code,
      "a.rs",
      {
        changed: () => undefined,
        moved: () => undefined,
        save: () => undefined,
        thread: () => undefined,
        blocks: { attach: () => undefined, detach: () => undefined },
      },
      {
        wrapLines: false,
        lineNumbers: false,
        closeBrackets: false,
        fontSize: 13,
      },
    )
    await languageNamed("rust")?.load()
    await new Promise((resolve) => setTimeout(resolve, 50))
    const inEditor = [...parent.querySelectorAll(".cm-line span")]
      .filter((shown) => shown.className.includes("tok-"))
      .map(
        (shown) =>
          `${shown.className
            .split(" ")
            .filter((name) => name.startsWith("tok-"))
            .join(" ")}:${shown.textContent}`,
      )
    view.destroy()
    const inMessage = classesIn(codeHtml(code, "rust")).map((entry) => entry.replace(/^[^:]*?(tok-[^:]*):/, "$1:"))
    expect(inEditor.length).toBeGreaterThan(8)
    expect(inMessage).toEqual(inEditor)
  })

  it("colors functions, parameters, types, macros, self, and generics", () => {
    const html = codeHtml(
      'fn open(name: &str, seen: u32) -> Self {\n    let made = Self::new(name);\n    println!("{}", made);\n    self.go()\n}',
      "rust",
    )
    expect(html).toContain('<span class="tok-function">open</span>')
    expect(html).toContain('<span class="tok-parameter">name</span>')
    expect(html).toContain('<span class="tok-type">str</span>')
    expect(html).toContain('<span class="tok-macro">println!</span>')
    expect(html).toContain('<span class="tok-function">new</span>')
    expect(html).toContain('<span class="tok-self">self</span>')
  })

  it("colors TypeScript's parameters, calls, and generic angle brackets", () => {
    const html = codeHtml("const total = (items: Array<number>) => sum(items)", "typescript")
    expect(html).toContain('<span class="tok-parameter">items</span>')
    expect(html).toContain('<span class="tok-function">sum</span>')
    expect(html).toContain('<span class="tok-punctuation">&#60;</span>')
  })

  it("colors a shell session's prompt lines as Shell and leaves output plain", () => {
    const html = codeHtml('$ echo "hi"\nhi there\n$ ls', "console")
    expect(html).toContain('<span class="tok-prompt">$ </span>')
    expect(html).toContain('<span class="tok-string">&#34;hi&#34;</span>')
    expect(html).toContain('<span class="tok-output">hi there</span>')
  })

  it("covers TOML, WIT, and diff through the same classes", () => {
    expect(codeHtml('[package]\nname = "x"', "toml")).toContain("tok-string")
    expect(codeHtml("record turn { seq: u64 }", "wit")).toContain('<span class="tok-type">u64</span>')
    expect(codeHtml("+added\n-removed", "diff")).toContain("tok-inserted")
    expect(codeHtml("+added\n-removed", "diff")).toContain("tok-deleted")
  })

  it("has a parser for what a message names", () => {
    expect(parserFor("rust")).not.toBeNull()
    expect(parserFor("wit")).not.toBeNull()
    expect(parserFor("nonsense")).toBeNull()
  })
})

describe("a diff", () => {
  const patch = [
    "@@ -1,4 +1,4 @@",
    " /* a comment",
    "-   that went on */",
    "+   and still goes */",
    "-const old = 1",
    "+const next = 2",
  ].join("\n")

  it("is colored on both sides of a hunk, each side read as the file it came from", () => {
    const [hunk] = hunks(patch)
    const colored = hunk ? highlightedHunk(hunk.lines, "typescript") : null
    if (!hunk || !colored) throw new Error("no hunk or colors")
    const at = (kind: string, text: string) => {
      const line = hunk.lines.find((candidate) => candidate.kind === kind && candidate.text.includes(text))
      return line ? colored.get(line) : undefined
    }
    expect(at("remove", "const old")).toContain('<span class="tok-keyword">const</span>')
    expect(at("add", "const next")).toContain('<span class="tok-keyword">const</span>')
    expect(at("remove", "that went on")).toContain("tok-comment")
    expect(at("add", "and still goes")).toContain("tok-comment")
    expect(at("remove", "const old")).toContain('<span class="tok-number">1</span>')
    expect(at("add", "const next")).toContain('<span class="tok-number">2</span>')
  })
})

describe("a diff in a code block", () => {
  const change = "--- a/x.ts\n+++ b/x.ts\n@@ -1 +1 @@\n-const a = 1\n+const b = 2"

  it("colors the code inside in its own language, on lines tinted like the change view", () => {
    const html = codeHtml(change, "diff", "typescript")
    expect(html).toContain('class="code-diff add"')
    expect(html).toContain('class="code-diff remove"')
    expect(html).toContain('<span class="tok-keyword">const</span>')
    expect(html).toContain('class="tok-meta">+++ b/x.ts')
  })

  it("keeps red and green lines when the language inside isn't known", () => {
    expect(codeHtml("+added\n-removed", "diff", null)).toContain("tok-inserted")
  })

  it("takes the language inside from the file it names, and guesses only when asked", () => {
    expect(diffLanguage(change, false)).toBe("TypeScript")
    expect(diffLanguage("-let x = 1;\n+let y = 2;", false)).toBeNull()
  })

  it("reads the language inside a diff from its second word, such as diff typescript", () => {
    expect(diffParts("diff typescript")).toEqual({ fence: "diff", inner: "typescript" })
    expect(diffParts("diff")).toEqual({ fence: "diff", inner: null })
    expect(diffParts("rust")).toEqual({ fence: "rust", inner: null })
    expect(diffParts(null)).toEqual({ fence: null, inner: null })
  })
})
