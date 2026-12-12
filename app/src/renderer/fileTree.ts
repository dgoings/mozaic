import type { TreeNode } from "../generated/mozaic_ui.ts"

export type Folding = { readonly opened: readonly string[]; readonly closed: readonly string[] }

export const NOTHING_FOLDED: Folding = { opened: [], closed: [] }

export const isOpen = (folding: Folding, path: string, root: boolean) =>
  root ? !folding.closed.includes(path) : folding.opened.includes(path)

const without = (paths: readonly string[], path: string) => paths.filter((each) => each !== path)

export const toggled = (folding: Folding, path: string, root: boolean): Folding => {
  const open = isOpen(folding, path, root)
  if (root) return { ...folding, closed: open ? [...folding.closed, path] : without(folding.closed, path) }
  return { ...folding, opened: open ? without(folding.opened, path) : [...folding.opened, path] }
}

export const collapsed = (roots: readonly string[]): Folding => ({ opened: [], closed: [...roots] })

export const inside = (path: string, folder: string) =>
  path === folder || path.startsWith(folder.endsWith("/") ? folder : `${folder}/`)

export const within = (roots: readonly string[], path: string) => roots.some((root) => inside(path, root))

export const folderToAdd = (path: string, repoRoot: string | null) =>
  repoRoot !== null && inside(path, repoRoot) ? repoRoot : path.slice(0, path.lastIndexOf("/")) || "/"

export const revealedIn = (folding: Folding, roots: readonly string[], path: string): Folding => {
  const root = roots
    .filter((each) => path !== each && inside(path, each))
    .sort((one, other) => other.length - one.length)[0]
  if (root === undefined) return folding
  const base = root.endsWith("/") ? root : `${root}/`
  const names = path.slice(base.length).split("/").slice(0, -1)
  const folders = names.map((_, at) => base + names.slice(0, at + 1).join("/"))
  return {
    opened: [...folding.opened, ...folders.filter((folder) => !folding.opened.includes(folder))],
    closed: without(folding.closed, root),
  }
}

export const foldingFor = (folding: Folding, roots: readonly string[]): Folding => ({
  opened: folding.opened.filter((path) => roots.some((root) => inside(path, root))),
  closed: folding.closed.filter((path) => roots.includes(path)),
})

export const shown = (nodes: readonly TreeNode[], hidden: boolean): readonly TreeNode[] =>
  hidden ? nodes : nodes.filter((node) => node.hidden !== true)

export const nodeKey = (node: TreeNode) => node.path ?? node.label

export type Relisting = { readonly all: number; readonly folders: ReadonlyMap<string, number> }

export const NOTHING_RELISTED: Relisting = { all: 0, folders: new Map() }

export const changedIn = (relisting: Relisting, folders: readonly string[]): Relisting => {
  const counted = new Map(relisting.folders)
  for (const folder of folders) counted.set(folder, (counted.get(folder) ?? 0) + 1)
  return { ...relisting, folders: counted }
}

export const everyFolderAgain = (relisting: Relisting): Relisting => ({ ...relisting, all: relisting.all + 1 })

export const timesChanged = (relisting: Relisting, lists: string | null) =>
  relisting.all + (lists === null ? 0 : (relisting.folders.get(lists) ?? 0))

const pathsOf = (nodes: readonly TreeNode[]) => nodes.flatMap(({ path }) => (path === null ? [] : [path]))

export const goneFrom = (before: readonly TreeNode[], after: readonly TreeNode[]): readonly string[] => {
  const still = new Set(pathsOf(after))
  return pathsOf(before).filter((path) => !still.has(path))
}

export const closedGone = (folding: Folding, gone: readonly string[]): Folding => {
  const opened = folding.opened.filter((path) => !gone.some((folder) => inside(path, folder)))
  return opened.length === folding.opened.length ? folding : { ...folding, opened }
}

export const selectionKept = (selected: string | null, gone: readonly string[]) =>
  selected !== null && gone.some((path) => inside(selected, path)) ? null : selected
