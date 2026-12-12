import { FILE } from "./kinds.ts"

export type Candidate = { readonly path: string; readonly shown: string }

export type Found = {
  readonly path: string
  readonly name: string
  readonly folder: string
  readonly nameMarks: readonly number[]
  readonly folderMarks: readonly number[]
}

type Match = { readonly cost: number; readonly marks: readonly number[] }

type Ranked = {
  readonly candidate: Candidate
  readonly name: Match | null
  readonly path: Match
  readonly recent: number
}

export const FILE_LIMIT = 50

const subsequenceEnd = (query: string, text: string): number => {
  let at = 0
  for (let index = 0; index < text.length && at < query.length; index++) if (text[index] === query[at]) at++
  if (at < query.length) return -1
  return text.length
}

export const fuzzy = (query: string, text: string): Match | null => {
  const wanted = query.toLowerCase()
  const lowered = text.toLowerCase()
  if (wanted === "") return { cost: 0, marks: [] }
  let ahead = 0
  let end = -1
  for (let index = 0; index < lowered.length; index++) {
    if (lowered[index] !== wanted[ahead]) continue
    ahead++
    if (ahead === wanted.length) {
      end = index
      break
    }
  }
  if (end < 0) return null
  const marks: number[] = []
  let back = wanted.length - 1
  for (let index = end; index >= 0 && back >= 0; index--) {
    if (lowered[index] !== wanted[back]) continue
    marks.unshift(index)
    back--
  }
  const first = marks[0] ?? 0
  return { cost: end - first + 1 - wanted.length + first / 1000, marks }
}

const split = (shown: string) => {
  const slash = shown.lastIndexOf("/")
  return { name: shown.slice(slash + 1), folder: slash < 0 ? "" : shown.slice(0, slash), at: slash + 1 }
}

const compared = (one: Ranked, other: Ranked) =>
  one.recent - other.recent ||
  (one.name?.cost ?? Number.POSITIVE_INFINITY) - (other.name?.cost ?? Number.POSITIVE_INFINITY) ||
  one.path.cost - other.path.cost ||
  one.candidate.shown.length - other.candidate.shown.length ||
  (one.candidate.shown < other.candidate.shown ? -1 : 1)

const found = ({ candidate, name }: Ranked, path: Match): Found => {
  const { name: leaf, folder, at } = split(candidate.shown)
  if (name) return { path: candidate.path, name: leaf, folder, nameMarks: name.marks, folderMarks: [] }
  return {
    path: candidate.path,
    name: leaf,
    folder,
    nameMarks: path.marks.filter((mark) => mark >= at).map((mark) => mark - at),
    folderMarks: path.marks.filter((mark) => mark < folder.length),
  }
}

export const rankFiles = (
  candidates: readonly Candidate[],
  query: string,
  recent: readonly string[],
  limit: number = FILE_LIMIT,
): readonly Found[] => {
  const order = new Map(recent.map((path, at) => [path, at]))
  const matches: Ranked[] = []
  for (const candidate of candidates) {
    const path = fuzzy(query, candidate.shown)
    if (!path) continue
    const { name } = split(candidate.shown)
    matches.push({
      candidate,
      name: query === "" ? null : fuzzy(query, name),
      path,
      recent: order.get(candidate.path) ?? Number.POSITIVE_INFINITY,
    })
  }
  return matches
    .sort(compared)
    .slice(0, limit)
    .map((each) => found(each, each.path))
}

export type Listed = { readonly folder: string; readonly text: string }

const within = (folder: string, path: string) => `${folder.replace(/\/$/, "")}/${path}`

const leaf = (folder: string) => folder.replace(/\/$/, "").split("/").pop() ?? folder

export const candidatesIn = (listed: readonly Listed[]): readonly Candidate[] =>
  listed.flatMap(({ folder, text }) =>
    text === ""
      ? []
      : text.split("\n").map((path) => ({
          path: within(folder, path),
          shown: listed.length > 1 ? `${leaf(folder)}/${path}` : path,
        })),
  )

export const recentFiles = (
  panels: readonly { readonly panel: string; readonly kind: string }[],
  keys: ReadonlyMap<string, string>,
  focused: string | null,
): readonly string[] => {
  const opened = panels
    .filter(({ kind }) => kind === FILE)
    .map(({ panel }) => panel)
    .reverse()
  const ordered = [...opened.filter((panel) => panel === focused), ...opened.filter((panel) => panel !== focused)]
  return ordered.flatMap((panel) => keys.get(panel) ?? [])
}
