export type Folds = { readonly closed: boolean }

export type Folding = { readonly group: string | null; readonly fold?: Folds }

export const foldingOf = (entry: {
  readonly fold?: { readonly title: string; readonly closed: boolean } | null
}): Folding => (entry.fold ? { group: entry.fold.title, fold: { closed: entry.fold.closed } } : { group: null })

export const foldsOf = (choices: readonly { readonly fold?: Folds }[]) => choices.find(({ fold }) => fold)?.fold

export const grouped = <C extends { readonly group: string | null }>(choices: readonly C[]) => {
  const groups: { group: string | null; choices: C[] }[] = []
  for (const choice of choices) {
    const last = groups.at(-1)
    if (last && last.group === choice.group) last.choices.push(choice)
    else groups.push({ group: choice.group, choices: [choice] })
  }
  return groups
}
