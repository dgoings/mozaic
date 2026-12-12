import type { Repo } from "../generated/mozaic_git.ts"

export type Branched = { readonly branch: string; readonly title: string }

export const branched = (file: Repo | null, terminal: Repo | null): Branched | null => {
  if (file === null || terminal === null || file.root === terminal.root) return null
  const where = file.root === "" ? "another checkout" : file.root
  return { branch: file.branch, title: `On ${file.branch} in ${where}, not the terminal's ${terminal.branch}` }
}
