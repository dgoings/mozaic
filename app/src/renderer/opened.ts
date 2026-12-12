export type OpenedPanel = {
  readonly panel: string
  readonly kind: string
  readonly title: string
  readonly noun: string
  readonly excerpt?: boolean
  readonly line?: number
}

const named = ({ title, line }: OpenedPanel) => (line === undefined ? title : `${title}:${line}`)

const plural = (noun: string, count: number) => (count === 1 ? noun : `${noun}s`)

export const openedWords = (panels: readonly OpenedPanel[]) => {
  const first = panels[0]
  if (panels.length === 1 && first) return { what: named(first), said: "opened beside this terminal" }
  if (panels.every(({ excerpt }) => excerpt === true))
    return { what: `${panels.length} places in the code`, said: "opened beside this terminal" }
  const same = first !== undefined && panels.every(({ kind }) => kind === first.kind)
  const noun = same ? first.noun.toLowerCase() : "panel"
  return { what: `${panels.length} ${plural(noun, panels.length)}`, said: "opened" }
}
