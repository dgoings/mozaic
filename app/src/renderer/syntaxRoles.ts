export const ROLES = [
  "keyword",
  "self",
  "type",
  "namespace",
  "function",
  "macro",
  "property",
  "attribute",
  "parameter",
  "builtin",
  "string",
  "escape",
  "number",
  "constant",
  "comment",
  "operator",
  "punctuation",
  "meta",
  "mark",
  "tag",
  "heading",
  "link",
  "emphasis",
  "strong",
  "code",
  "quote",
  "inserted",
  "deleted",
  "changed",
] as const

export type Role = (typeof ROLES)[number]

export type Scoped = readonly [selector: string, role: Role | "plain"]

const PLAIN = "#fefefe"

export const sentinel = (role: Role) => `#0000${(ROLES.indexOf(role) + 1).toString(16).padStart(2, "0")}`

const BY_SENTINEL: ReadonlyMap<string, Role> = new Map(ROLES.map((role) => [sentinel(role), role]))

export const roleOfColor = (color: string | undefined): Role | null =>
  color ? (BY_SENTINEL.get(color.toLowerCase()) ?? null) : null

export const ROLE_THEME = "mozaic-roles"

export const roleTheme = (scopes: readonly Scoped[]) => ({
  name: ROLE_THEME,
  type: "dark" as const,
  colors: { "editor.foreground": PLAIN, "editor.background": "#000000" },
  settings: [
    { settings: { foreground: PLAIN, background: "#000000" } },
    ...scopes.map(([scope, role]) => ({
      scope,
      settings: { foreground: role === "plain" ? PLAIN : sentinel(role) },
    })),
  ],
})
