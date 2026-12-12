import type { Role } from "./syntaxRoles.ts"
import type { Run } from "./textmate.ts"

export type Depthed = Run & { readonly depth: number | null }

export const DEPTH_STEPS = 6

const OPENERS = "([{"
const CLOSERS = ")]}"
const QUIET_ROLES: ReadonlySet<Role | null> = new Set<Role | null>([null, "punctuation", "operator", "meta", "mark"])

export const quietRole = (role: Role | null) => QUIET_ROLES.has(role)

const isBracket = (char: string) => OPENERS.includes(char) || CLOSERS.includes(char)

export const depthClass = (depth: number) => `tok-depth-${depth}`

export const splitBrackets = (text: string, start: number) => {
  const pieces: { text: string; depth: number | null }[] = []
  let at = start
  for (const char of text) {
    if (!isBracket(char)) {
      const last = pieces.at(-1)
      if (last && last.depth === null) last.text += char
      else pieces.push({ text: char, depth: null })
      continue
    }
    if (CLOSERS.includes(char)) at = Math.max(at - 1, 0)
    pieces.push({ text: char, depth: at % DEPTH_STEPS })
    if (OPENERS.includes(char)) at += 1
  }
  return { pieces, end: at }
}

export const depthRuns = (runs: readonly Run[], start: number) => {
  let at = start
  const out: Depthed[] = []
  for (const run of runs) {
    if (!quietRole(run.role) || ![...run.text].some(isBracket)) {
      out.push({ ...run, depth: null })
      continue
    }
    const split = splitBrackets(run.text, at)
    at = split.end
    for (const piece of split.pieces) out.push({ text: piece.text, role: run.role, depth: piece.depth })
  }
  return { runs: out, end: at }
}
