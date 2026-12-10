import { useAtomSet, useAtomValue } from "@effect/atom-react"
import { Effect } from "effect"
import { useEffect, useState } from "react"
import type { Rails as RailsArgs, SettingChoices, SettingEditor } from "../generated/mozaic_ui.ts"
import type { DescribedSettings } from "../generated/mozaic_window.ts"
import type { Opens } from "./apps.ts"
import {
  extensionSettingsAtom,
  pathWantedAtom,
  type SettingsPlace,
  settingAlsoTablesAtom,
  settingChoicesTablesAtom,
  settingEditorTablesAtom,
  settingGroupTablesAtom,
  settingsTabTablesAtom,
  themesAtom,
} from "./atoms.ts"
import type { Connection } from "./connection.ts"
import { DialogFrame } from "./DialogFrame.tsx"
import { useHeld } from "./held.ts"
import type { ArrangedRail } from "./Rail.tsx"
import { failure } from "./requests.ts"
import { DrawnSettings, RowControl, type Save, SettingLine } from "./SettingControls.tsx"
import { SettingsTab } from "./SettingsTab.tsx"
import { ShortcutsPage } from "./ShortcutsPage.tsx"
import {
  decodeShape,
  decodeValues,
  extensionName,
  matching,
  rowsOf,
  type SettingRow,
  sectionDocs,
  sectioned,
} from "./settingRows.ts"
import {
  alsoOn,
  choicesOf,
  claimedKeys,
  type Described,
  editedBy,
  editorsOf,
  groupsOf,
  railsArgs,
  railsPayload,
  SHORTCUTS,
  tabOf,
  tabsOf,
} from "./settingsPage.ts"

type ScreenProps = {
  connection: Connection
  place: SettingsPlace
  rail: ArrangedRail
  catalog: Described
  onClose: () => void
}

export function SettingsScreen({ connection, place, rail, catalog, onClose }: ScreenProps) {
  const [described, setDescribed] = useState<readonly DescribedSettings[]>()
  const [file, setFile] = useState<string>()
  const [chosen, setChosen] = useState(place.tab)
  const [query, setQuery] = useState(place.query ?? "")
  const [problem, setProblem] = useState<string>()
  const choiceTables = useAtomValue(settingChoicesTablesAtom)
  const editorTables = useAtomValue(settingEditorTablesAtom)
  const tabTables = useAtomValue(settingsTabTablesAtom)
  const alsoTables = useAtomValue(settingAlsoTablesAtom)
  const groupTables = useAtomValue(settingGroupTablesAtom)
  const rails = railsArgs(
    rail.rails,
    rail.away,
    rail.hidden,
    catalog,
    (app, standard) => rail.opening(app, standard as Opens),
    rail.chosen,
  )

  useEffect(() => {
    Effect.runPromise(connection.listSettings()).then(
      (listed) => {
        setDescribed(listed.settings)
        setFile(listed.file)
      },
      (error: unknown) => setProblem(failure(error)),
    )
  }, [connection])

  const openPath = useAtomSet(pathWantedAtom)
  const openFile = (path: string) => {
    openPath({ path })
    onClose()
  }

  const save: Save = (row, value) => {
    setProblem(undefined)
    Effect.runPromise(connection.saveSetting(row.pkg, row.key, value)).catch((error: unknown) =>
      setProblem(failure(error)),
    )
  }

  const byPkg = new Map((described ?? []).map((one) => [one.pkg, one]))
  const tabs = tabsOf([...byPkg.keys()], tabTables)
  const groups = groupsOf(groupTables)
  const selected = tabOf(tabs, chosen)
  const searching = query.trim() !== ""
  const searchTitle = (pkg: string) => {
    const tab = tabs.find(({ pkgs }) => pkgs.includes(pkg))
    return tab && tab.pkgs.length > 1 ? `${tab.title} · ${extensionName(pkg)}` : (tab?.title ?? extensionName(pkg))
  }
  const found = tabs.flatMap(({ pkgs }) => pkgs.flatMap((pkg) => byPkg.get(pkg) ?? []))
  const own = selected === undefined || searching ? [] : selected.pkgs.flatMap((pkg) => byPkg.get(pkg) ?? [])
  const also = searching || selected === undefined ? [] : selected.pkgs.flatMap((pkg) => alsoOn(alsoTables, pkg))
  const section = (
    one: DescribedSettings,
    title: string,
    only?: ReadonlySet<string>,
    leaveOut?: ReadonlySet<string>,
  ) => (
    <ExtensionSettings
      key={`${one.pkg}${only ? "/also" : ""}`}
      connection={connection}
      described={one}
      title={title}
      only={only}
      leaveOut={leaveOut}
      query={query}
      searching={searching}
      choices={choicesOf(choiceTables, one.pkg)}
      editors={editorsOf(editorTables, one.pkg)}
      rails={rails}
      onSave={save}
    />
  )

  return (
    <DialogFrame
      title="Settings"
      hint="Mozaic's own settings and every installed extension's. Changes save to your settings.toml."
      problem={problem}
      wide
      onClose={onClose}
    >
      <div className="settings-bar">
        <input
          data-start
          className="settings-search"
          aria-label="Search settings"
          placeholder="Search settings"
          value={query}
          onChange={(event) => setQuery(event.currentTarget.value)}
        />
        {file && (
          <button type="button" className="btn sm" title={file} onClick={() => openFile(file)}>
            Open settings.toml
          </button>
        )}
      </div>
      {described === undefined ? (
        <p className="hint settings-loading">Loading…</p>
      ) : (
        <div className="settings-layout">
          <div className="settings-tabs" role="tablist" aria-orientation="vertical" aria-label="Settings">
            {tabs.map(({ title }) => (
              <button
                key={title}
                type="button"
                role="tab"
                className="settings-tab"
                aria-selected={!searching && title === selected?.title}
                onClick={() => {
                  setChosen(title)
                  setQuery("")
                }}
              >
                {title}
              </button>
            ))}
          </div>
          <div className="settings-pane" role="tabpanel" aria-label={searching ? "Results" : (selected?.title ?? "")}>
            {!searching && selected?.pkgs.includes(SHORTCUTS) ? (
              <ShortcutsPage connection={connection} />
            ) : (
              <>
                {searching
                  ? found.map((one) => section(one, searchTitle(one.pkg)))
                  : selected && (
                      <SettingsTab connection={connection} tab={selected} byPkg={byPkg} rails={rails} onSave={save} />
                    )}
                {own.map((one) => section(one, selected?.title ?? "", undefined, claimedKeys(groups, one.pkg)))}
                {also.flatMap(({ pkg, keys }) => {
                  const from = byPkg.get(pkg)
                  return from ? [section(from, `From ${searchTitle(pkg)}`, keys)] : []
                })}
              </>
            )}
          </div>
        </div>
      )}
    </DialogFrame>
  )
}

type ExtensionProps = {
  connection: Connection
  described: DescribedSettings
  title: string
  only?: ReadonlySet<string>
  leaveOut?: ReadonlySet<string>
  query: string
  searching: boolean
  choices: readonly SettingChoices[]
  editors: readonly SettingEditor[]
  rails: RailsArgs
  onSave: Save
}

function ExtensionSettings({
  connection,
  described,
  title,
  only,
  leaveOut,
  query,
  searching,
  choices,
  editors,
  rails,
  onSave,
}: ExtensionProps) {
  const held = useHeld(useAtomValue(extensionSettingsAtom(described.pkg)))
  const themes = useAtomValue(themesAtom)
  if (!held || !("value" in held)) return null
  const shape = decodeShape(described.shape)
  const all = rowsOf(described.pkg, shape, held.value, decodeValues(described.defaults))
  const found = matching(
    all.filter((row) => (!only || only.has(row.key[0] ?? "")) && !leaveOut?.has(row.key[0] ?? "")),
    query,
  )
  const edits = (editor: SettingEditor) => (row: SettingRow) => editedBy(editor).has(row.key[0] ?? "")
  const rows = found.filter((row) => !editors.some((editor) => edits(editor)(row)))
  const drawn = editors.filter((editor) => found.some(edits(editor)))
  if (rows.length === 0 && drawn.length === 0) return null
  return (
    <section className="settings-extension" aria-label={title}>
      <header className="settings-extension-head">
        <h4>{title}</h4>
        {!searching && !only && shape.doc && <p className="setting-doc">{shape.doc}</p>}
      </header>
      {sectioned(rows, sectionDocs(shape)).map((section) => (
        <div key={section.title} className="settings-section">
          {section.title && (
            <div className="settings-section-head">
              <h5>{section.title}</h5>
              {section.doc && <p className="setting-doc">{section.doc}</p>}
            </div>
          )}
          {section.rows.map((row) => (
            <SettingLine
              key={row.key.join(".")}
              row={row}
              control={<RowControl row={row} choices={choices} themes={themes} onSave={onSave} />}
              onSave={onSave}
            />
          ))}
        </div>
      ))}
      {drawn.map((editor) => (
        <DrawnSettings
          key={editor.request}
          connection={connection}
          pkg={described.pkg}
          editor={editor}
          payload={editor.rails ? railsPayload(rails) : "{}"}
          asOf={JSON.stringify(held.value)}
        />
      ))}
    </section>
  )
}
