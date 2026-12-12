import { FILE } from "./kinds.ts"
import type { MenuAction } from "./textMenu.ts"

export const REVEAL_IN_FILES = "Reveal in Files"

export const frontFile = (
  panels: readonly { readonly panel: string; readonly kind: string }[],
  focused: string | null,
  keys: ReadonlyMap<string, string>,
): string | null =>
  focused !== null && panels.some(({ panel, kind }) => panel === focused && kind === FILE)
    ? (keys.get(focused) ?? null)
    : null

export const revealChoice = (
  reveal: ((path: string) => void) | null,
  path: string | null,
): (MenuAction & { readonly icon: string }) | null =>
  reveal === null || path === null ? null : { label: REVEAL_IN_FILES, icon: "folder", run: () => reveal(path) }
