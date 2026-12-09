import { toJson } from "@mozaic/wit-json"
import { Schema } from "effect"
import { Here, type NearbyPanel } from "../generated/mozaic_ui.ts"
import type { Workspace } from "../generated/mozaic_workspace.ts"
import type { About } from "./pool.ts"

export type Around = {
  readonly abouts: ReadonlyMap<string, About>
  readonly front: readonly string[]
  readonly focused?: string | null
  readonly titleOf: (kind: string, about: About | undefined) => string
}

export const frontOf = (
  panels: readonly { readonly panel: string; readonly kind: string }[],
  front: readonly string[],
  kind: string,
  focused: string | null = null,
): string | null => {
  const kept = panels.filter((each) => each.kind === kind)
  const held = kept.find(({ panel }) => panel === focused && front.includes(panel))
  if (held) return held.panel
  return (kept.find(({ panel }) => front.includes(panel)) ?? kept[0])?.panel ?? null
}

const inFrontByFocus = (
  panels: readonly { readonly panel: string; readonly kind: string }[],
  front: readonly string[],
  focused: string | null,
) => {
  const held = panels.find(({ panel }) => panel === focused && front.includes(panel))
  return ({ panel, kind }: { readonly panel: string; readonly kind: string }) =>
    front.includes(panel) && (held === undefined || held.kind !== kind || held.panel === panel)
}

export const nearby = (
  workspace: Workspace | undefined,
  { abouts, front, focused = null, titleOf }: Around,
): readonly NearbyPanel[] => {
  const panels = workspace?.panels ?? []
  const shown = inFrontByFocus(panels, front, focused)
  return panels.map((each) => ({
    panel: each.panel,
    kind: each.kind,
    title: titleOf(each.kind, abouts.get(each.panel)),
    folder: abouts.get(each.panel)?.cwd ?? null,
    front: shown(each),
  }))
}

export const hereOf = (
  workspace: Workspace | undefined,
  around: Around,
  chosen: string | null,
  home: string,
): Here => ({
  workspace: workspace?.workspace ?? null,
  panels: nearby(workspace, around),
  chosen,
  home,
  folders: workspace?.folders ?? null,
})

const encodeArgs = Schema.encodeSync(Schema.Struct({ here: Here }))

export const encodeHere = (here: Here) => toJson(encodeArgs({ here }))
