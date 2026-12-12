import { readFileSync } from "node:fs"
import { join } from "node:path"
import { beforeAll, describe, expect, it } from "vitest"
import { coloredLines } from "../src/renderer/highlighting.ts"
import { describePath, GRAMMAR_ONLY, grammarFor, preload } from "../src/renderer/languages.ts"
import { GRAMMARS } from "../src/renderer/syntaxGrammars.ts"
import { ROLES, roleOfColor, roleTheme, sentinel } from "../src/renderer/syntaxRoles.ts"
import { SCOPES } from "../src/renderer/syntaxScopes.ts"

beforeAll(() =>
  preload(["rust", "typescript", "csharp", "html", "json", "sh", "markdown", "diff", "python", "go", "toml", "yaml"]),
)

const roleOf = (selector: string) => SCOPES.find(([scope]) => scope === selector)?.[1]

const marked = (code: string, language: string) =>
  (coloredLines(code, language) ?? [])
    .join("\n")
    .replace(/<span class="tok-([a-z]+)">/g, "[$1|")
    .replace(/<\/span>/g, "]")

describe("the scope-to-role map", () => {
  it("gives the important scopes the roles Mozaic's colors have", () => {
    expect(roleOf("keyword")).toBe("keyword")
    expect(roleOf("storage.type")).toBe("keyword")
    expect(roleOf("string")).toBe("string")
    expect(roleOf("entity.name.function")).toBe("function")
    expect(roleOf("entity.name.type")).toBe("type")
    expect(roleOf("variable.language.this")).toBe("self")
    expect(roleOf("variable.parameter")).toBe("parameter")
    expect(roleOf("constant.numeric")).toBe("number")
    expect(roleOf("comment")).toBe("comment")
    expect(roleOf("keyword.operator")).toBe("operator")
    expect(roleOf("entity.name.tag")).toBe("tag")
    expect(roleOf("markup.inserted.diff")).toBe("inserted")
    expect(roleOf("markup.deleted.diff")).toBe("deleted")
  })

  it("uses only Mozaic's roles", () => {
    const known = new Set<string>([...ROLES, "plain"])
    expect(SCOPES.filter(([, role]) => !known.has(role))).toEqual([])
  })

  it("turns a role into a color no code uses, and the color back into the role", () => {
    for (const role of ROLES) expect(roleOfColor(sentinel(role))).toBe(role)
    expect(roleOfColor("#fefefe")).toBeNull()
    expect(roleTheme(SCOPES).settings.length).toBe(SCOPES.length + 1)
  })
})

describe("which grammars ship", () => {
  it("leaves out WIT, which keeps Mozaic's own colors, and the unlicensed TOML and YAML, which are vendored", () => {
    expect(GRAMMARS.wit).toBeUndefined()
    expect(GRAMMARS.toml).toBeUndefined()
    expect(GRAMMARS.yaml).toBeUndefined()
    expect(grammarFor("wit")).toBeNull()
    expect(grammarFor("toml")).toBe("toml")
    expect(grammarFor("YAML")).toBe("yaml")
    expect(grammarFor("yml")).toBe("yaml")
  })

  it("has a grammar for every language CodeMirror doesn't know and a file name finds", () => {
    for (const { name, id } of GRAMMAR_ONLY) expect(grammarFor(name)).toBe(id)
    expect(describePath("Pages/Home.cshtml")?.name).toBe("Razor")
    expect(describePath("src/App.svelte")?.name).toBe("Svelte")
    expect(describePath("infra/main.bicep")?.name).toBe("Bicep")
    expect(describePath("schema.graphql")?.name).toBe("GraphQL")
    expect(describePath("Makefile")?.name).toBe("Makefile")
    expect(describePath(".env.local")?.name).toBe("Dotenv")
    expect(describePath("lefthook.yml")?.name).toBe("YAML")
  })

  it("sends HTML through Angular's grammar and names the others the way CodeMirror does", () => {
    expect(grammarFor("html")).toBe("angular-html")
    expect(grammarFor("HTML")).toBe("angular-html")
    expect(grammarFor("Shell")).toBe("shellscript")
    expect(grammarFor("C#")).toBe("csharp")
    expect(grammarFor("ts")).toBe("typescript")
    expect(grammarFor("Dockerfile")).toBe("docker")
    expect(grammarFor("nonsense")).toBeNull()
  })
})

describe("colored lines", () => {
  it("colors C#'s attributes, types, calls, and this", () => {
    const html = marked('[HttpPost("run")]\npublic async Task<IActionResult> Run() { return this.Ok(); }', "csharp")
    expect(html).toContain("[type|HttpPost]")
    expect(html).toContain("[keyword|public]")
    expect(html).toContain("[type|IActionResult]")
    expect(html).toContain("[function|Run]")
    expect(html).toContain("[self|this]")
  })

  it("colors an Angular template's control flow, tags, and attributes", () => {
    const html = marked('@if (ready) {\n  <div class="a">{{ name | upper }}</div>\n}', "html")
    expect(html).toContain("[keyword|@if]")
    expect(html).toContain("[tag|div]")
    expect(html).toContain("[attribute|class]")
    expect(html).toContain("[string|")
  })

  it("colors TypeScript's keywords, types, and calls", () => {
    const html = marked("export const total: number = sum(items)", "typescript")
    expect(html).toContain("[keyword|export]")
    expect(html).toContain("[keyword|const]")
    expect(html).toContain("[keyword|number]")
    expect(html).toContain("[function|sum]")
  })

  it("colors Rust's macros, lifetimes, and self", () => {
    const html = marked('fn go<\'a>(&self) { println!("x"); }', "rust")
    expect(html).toContain("[macro|println!]")
    expect(html).toContain("[builtin|a]")
    expect(html).toContain("[self|self]")
  })

  it("colors JSON's keys, strings, numbers, and constants", () => {
    const html = marked('{"name": "x", "count": 2, "on": true}', "json")
    expect(html).toContain("[property|name]")
    expect(html).toContain("[string|&#34;x&#34;]")
    expect(html).toContain("[number|2]")
    expect(html).toContain("[constant|true]")
  })

  it("colors a shell command's strings, flags, and variables", () => {
    const html = marked('echo "hi" --flag $HOME | wc -l', "sh")
    expect(html).toContain("[string|")
    expect(html).toContain("[builtin|echo]")
    expect(html).toContain("[function|wc]")
  })

  it("colors Markdown's headings, code, and links", () => {
    const html = marked("# Title\n\nSome `code` and [a link](https://x.y)", "markdown")
    expect(html).toContain("[heading|")
    expect(html).toContain("[code|")
    expect(html).toContain("[link|")
  })

  it("colors a diff's added and removed lines", () => {
    const html = marked("+added\n-removed", "diff")
    expect(html).toContain("[inserted|+added]")
    expect(html).toContain("[deleted|-removed]")
  })

  it("keeps the text exactly, line for line", () => {
    const text = readFileSync(join(import.meta.dirname, "textmate.test.ts"), "utf8")
    const lines = coloredLines(text, "typescript") ?? []
    expect(lines.length).toBe(text.split("\n").length)
    expect(lines.map((line) => line.replace(/<[^>]*>/g, "")).join("\n")).toBe(
      text
        .replace(/&/g, "&#38;")
        .replace(/</g, "&#60;")
        .replace(/>/g, "&#62;")
        .replace(/"/g, "&#34;")
        .replace(/'/g, "&#39;"),
    )
  })

  it("colors TOML's tables, keys, and values from the vendored taplo grammar", () => {
    const html = marked('[package]\nname = "x"\nversion = 1', "toml")
    expect(html).toContain("[property|name]")
    expect(html).toContain("[string|")
    expect(html).toContain("[number|1]")
  })

  it("colors YAML's keys, strings, and constants from the vendored grammar", () => {
    const html = marked("jobs:\n  - name: fast\n    on: true # why", "yaml")
    expect(html).toContain("[property|jobs]")
    expect(html).toContain("[string|fast]")
    expect(html).toContain("[constant|true]")
    expect(html).toContain("[comment|")
  })

  it("reads YAML block scalars with either order of indentation and chomp indicators", () => {
    for (const indicator of ["|2-", "|-2", ">+1"])
      expect(marked(`a: ${indicator}\n    text\nb: 1`, "yaml")).toContain("[property|b]")
  })

  it("falls back to today's colors where no grammar ships", () => {
    expect(coloredLines("record turn { seq: u64 }", "wit")?.join("")).toContain('<span class="tok-type">u64</span>')
    expect(coloredLines("x", "nonsense")).toBeNull()
  })
})
