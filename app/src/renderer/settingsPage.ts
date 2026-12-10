import { fieldKey, toJson } from "@mozaic/wit-json"
import { Schema } from "effect"
import {
  type RailButtons,
  Rails as RailsArgs,
  SettingAlso,
  SettingChoices,
  SettingEditor,
  SettingGroup,
  SettingRow as SettingRowSpec,
  SettingsTab,
  type Theme,
} from "../generated/mozaic_ui.ts"
import type { OfferedContribution } from "../generated/mozaic_window.ts"
import type { Openings, Rails, Side } from "./apps.ts"
import { decodedTables } from "./contributions.ts"
import type { DropdownChoice } from "./Dropdown.tsx"
import { extensionName, type SettingRow } from "./settingRows.ts"

export const MOZAIC = "mozaic"

export const SHORTCUTS = "shortcuts"

export const ADVANCED = "Advanced"

export type Tab = { readonly title: string; readonly order: number; readonly pkgs: readonly string[] }

const LAST = Number.MAX_SAFE_INTEGER

const decodeTab = Schema.decodeUnknownSync(SettingsTab)

const decodeAlso = Schema.decodeUnknownSync(SettingAlso)

const decodeGroup = Schema.decodeUnknownSync(SettingGroup)

const decodeRowSpec = Schema.decodeUnknownSync(SettingRowSpec)

type Titled = { readonly pkg: string; readonly title: string; readonly order: number }

const titledOf = (pkgs: readonly string[], tables: readonly OfferedContribution[]): readonly Titled[] => {
  const named = new Map(decodedTables(tables, decodeTab).map(({ pkg, value }) => [pkg, value]))
  return pkgs.map((pkg) => {
    if (pkg === MOZAIC) return { pkg, title: ADVANCED, order: LAST - 2 }
    const said = named.get(pkg)
    return { pkg, title: said?.title ?? extensionName(pkg), order: said?.order ?? LAST - 2 }
  })
}

const byOrder = (one: Titled, other: Titled) =>
  one.order - other.order || one.title.localeCompare(other.title) || one.pkg.localeCompare(other.pkg)

export const tabsOf = (pkgs: readonly string[], tables: readonly OfferedContribution[]): readonly Tab[] => {
  const own = [...titledOf(pkgs, tables)].sort(byOrder)
  const shared = new Map<string, { order: number; pkgs: string[] }>()
  for (const { pkg, title, order } of own) {
    const there = shared.get(title)
    if (there) there.pkgs.push(pkg)
    else shared.set(title, { order, pkgs: [pkg] })
  }
  const tabs = [...shared].map(([title, { order, pkgs: members }]) => ({ title, order, pkgs: members }))
  return [...tabs, { title: "Shortcuts", order: LAST - 1, pkgs: [SHORTCUTS] }].sort(
    (one, other) => one.order - other.order || one.title.localeCompare(other.title),
  )
}

export const tabTitle = (tables: readonly OfferedContribution[], pkg: string) =>
  titledOf([pkg], tables)[0]?.title ?? extensionName(pkg)

export const tabOf = (tabs: readonly Tab[], chosen: string | undefined) =>
  tabs.find(({ title, pkgs }) => title === chosen || (chosen !== undefined && pkgs.includes(chosen))) ?? tabs[0]

export type Also = { readonly pkg: string; readonly keys: ReadonlySet<string> }

export const alsoOn = (tables: readonly OfferedContribution[], on: string): readonly Also[] => {
  const shown = new Map<string, Set<string>>()
  for (const { pkg, value } of decodedTables(tables, decodeAlso)) {
    if (value.on !== on || pkg === on) continue
    shown.set(pkg, (shown.get(pkg) ?? new Set()).add(fieldKey(value.setting)))
  }
  return [...shown].map(([pkg, keys]) => ({ pkg, keys }))
}

export type Described = ReadonlyMap<
  string,
  { readonly title: string; readonly icon: string; readonly kind?: string; readonly opens?: string }
>

export const railsArgs = (
  rails: Rails,
  away: Rails,
  hidden: readonly string[],
  described: Described,
  opening: (app: string, standard: string) => string,
  chosen: Openings | null,
): RailsArgs => {
  const on = (side: Side): RailButtons => ({
    buttons: rails[side].flatMap((key) => {
      const known = described.get(key)
      return known
        ? [
            {
              key,
              title: known.title,
              icon: known.icon,
              opens: known.kind === "app" ? opening(key, known.opens ?? "sidebar") : null,
            },
          ]
        : []
    }),
    away: away[side],
  })
  return { left: on("left"), top: on("top"), right: on("right"), hidden, chosen }
}

const encodeRails = Schema.encodeSync(Schema.Struct({ rails: RailsArgs }))

export const railsPayload = (rails: RailsArgs) => toJson(encodeRails({ rails }))

const decodeChoices = Schema.decodeUnknownSync(SettingChoices)

const decodeEditor = Schema.decodeUnknownSync(SettingEditor)

const own =
  <A>(decode: (table: unknown) => A) =>
  (tables: readonly OfferedContribution[], pkg: string): readonly A[] =>
    decodedTables(tables, decode).flatMap(({ pkg: owner, value }) => (owner === pkg ? [value] : []))

export const choicesOf = own(decodeChoices)

export const editorsOf = own(decodeEditor)

export const editedBy = (editor: SettingEditor): ReadonlySet<string> => new Set(editor.settings.map(fieldKey))

export const choicesFor = (choices: readonly SettingChoices[], key: readonly string[]) =>
  key.length === 1 ? choices.find(({ setting }) => fieldKey(setting) === key[0]) : undefined

const THEMED = new Set(["theme", "lightTheme", "darkTheme"])

export const themeChoicesFor = (themes: readonly Theme[], key: readonly string[]) => {
  const [only, ...more] = key
  if (only === undefined || more.length > 0 || !THEMED.has(only)) return undefined
  const listed = themes.map(
    ({ id, name, appearance }): DropdownChoice => ({
      value: id,
      name,
      description: null,
      group: appearance === "dark" ? "Dark" : "Light",
    }),
  )
  const following: DropdownChoice = { value: "system", name: "Follow macOS", description: null, group: null }
  return only === "theme" ? [following, ...listed] : listed
}

export type Declared<A> = { readonly pkg: string; readonly value: A }

const MOZAIC_GROUPS: readonly Declared<SettingGroup>[] = [
  { title: "Storage", settings: ["retention"], order: 30 },
  { title: "Extension budgets", settings: ["folds"], order: 40 },
  { title: "Shell prompt", settings: ["terminal"], order: 50 },
].map((group) => ({ pkg: MOZAIC, value: decodeGroup(group) }))

export const groupsOf = (tables: readonly OfferedContribution[]): readonly Declared<SettingGroup>[] => [
  ...decodedTables(tables, decodeGroup),
  ...MOZAIC_GROUPS,
]

export const rowSpecsOf = (tables: readonly OfferedContribution[]): readonly Declared<SettingRowSpec>[] =>
  decodedTables(tables, decodeRowSpec)

export type Line = {
  readonly lead: SettingRow
  readonly rest: readonly SettingRow[]
  readonly captions: readonly string[]
  readonly when: string | null
  readonly under: boolean
}

export type ArrangedGroup = {
  readonly title: string
  readonly order: number
  readonly fold: boolean
  readonly lines: readonly Line[]
  readonly editors: readonly SettingEditor[]
}

const words = (text: string) => text.split(" ")

const commonWords = (labels: readonly string[]): number => {
  const [first, ...others] = labels.map(words)
  if (first === undefined || others.length === 0) return 0
  let shared = 0
  while (
    shared < first.length - 1 &&
    others.every((other) => other[shared]?.toLowerCase() === first[shared]?.toLowerCase())
  ) {
    shared += 1
  }
  return shared
}

export const lineOf = (rows: readonly SettingRow[], spec: SettingRowSpec | undefined): Line | undefined => {
  const [lead, ...rest] = rows
  if (lead === undefined) return undefined
  const said: SettingRow = { ...lead, label: spec?.label ?? lead.label, doc: spec?.doc ?? lead.doc }
  const when = spec?.when ?? null
  const dropped = rest.length === 0 ? 0 : commonWords(rows.map((row) => row.label))
  const caption = (row: SettingRow) => words(row.label).slice(dropped).join(" ")
  return {
    lead: said,
    rest,
    captions: rest.length === 0 ? [""] : [when === null ? caption(lead) : "", ...rest.map(caption)],
    when,
    under: spec?.under === true,
  }
}

const linesOf = (
  rows: readonly SettingRow[],
  specs: readonly SettingRowSpec[],
  edited: ReadonlySet<string>,
): readonly Line[] => {
  const present = (key: string) => rows.some((row) => row.key[0] === key)
  const led = specs.filter((spec) => spec.settings[0] !== undefined && present(fieldKey(spec.settings[0])))
  const followers = new Set(led.flatMap((spec) => spec.settings.slice(1).map(fieldKey)))
  return rows.flatMap((row) => {
    const key = row.key[0] ?? ""
    if (followers.has(key) || edited.has(key)) return []
    const spec = led.find((each) => each.settings[0] !== undefined && fieldKey(each.settings[0]) === key)
    const rest = spec?.settings.slice(1).flatMap((name) => rows.filter((other) => other.key[0] === fieldKey(name)))
    const line = lineOf([row, ...(rest ?? [])], spec)
    return line ? [line] : []
  })
}

type Source = {
  readonly title: string
  readonly rows: ReadonlyMap<string, readonly SettingRow[]>
  readonly titles: ReadonlyMap<string, { readonly title: string; readonly order: number }>
  readonly groups: readonly Declared<SettingGroup>[]
  readonly specs: readonly Declared<SettingRowSpec>[]
  readonly editors: readonly Declared<SettingEditor>[]
}

export const arrange = ({ title, rows, titles, groups, specs, editors }: Source): readonly ArrangedGroup[] => {
  const tabOf = (pkg: string) => titles.get(pkg)?.title
  const here = groups
    .filter(({ pkg, value }) => tabOf(value.on ?? pkg) === title)
    .sort(
      (one, other) =>
        one.value.order - other.value.order ||
        (titles.get(one.pkg)?.order ?? 0) - (titles.get(other.pkg)?.order ?? 0) ||
        one.pkg.localeCompare(other.pkg),
    )
  const merged = new Map<string, { order: number; fold: boolean; lines: Line[]; editors: SettingEditor[] }>()
  for (const { pkg, value } of here) {
    const mine = rows.get(pkg) ?? []
    const named = new Set(value.settings.map(fieldKey))
    const owned = editors.filter(
      (editor) => editor.pkg === pkg && editor.value.settings.some((name) => named.has(fieldKey(name))),
    )
    const edited = new Set(owned.flatMap((editor) => [...editedBy(editor.value)]))
    const ordered = value.settings.flatMap((name) => mine.filter((row) => row.key[0] === fieldKey(name)))
    const group = merged.get(value.title) ?? { order: value.order, fold: false, lines: [], editors: [] }
    group.fold = group.fold || value.fold === true
    group.lines.push(
      ...linesOf(
        ordered,
        specs.filter((spec) => spec.pkg === pkg).map((spec) => spec.value),
        edited,
      ),
    )
    for (const editor of owned) if (!group.editors.includes(editor.value)) group.editors.push(editor.value)
    merged.set(value.title, group)
  }
  return [...merged].map(([name, group]) => ({ title: name, ...group })).sort((one, other) => one.order - other.order)
}

export const claimedKeys = (groups: readonly Declared<SettingGroup>[], pkg: string): ReadonlySet<string> =>
  new Set(groups.filter((group) => group.pkg === pkg).flatMap(({ value }) => value.settings.map(fieldKey)))
