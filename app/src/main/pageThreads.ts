export type PageWords = { readonly quotes: readonly string[]; readonly open: readonly string[] }

export const TINT = "mozaic-thread"
export const OPEN_TINT = "mozaic-thread-open"

export const TINT_CSS = `::highlight(${TINT}) { background: rgba(137, 180, 250, 0.28); }
::highlight(${OPEN_TINT}) { background: rgba(137, 180, 250, 0.55); }`

export const findWords = (words: PageWords): boolean[] => {
  const escaped = (word: string) => word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")
  const pieces: { node: Text; start: number }[] = []
  let text = ""
  const walker = document.createTreeWalker(document.body ?? document, NodeFilter.SHOW_TEXT, {
    acceptNode: (node) =>
      node.parentElement?.closest("script, style, textarea, input")
        ? NodeFilter.FILTER_REJECT
        : NodeFilter.FILTER_ACCEPT,
  })
  for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
    pieces.push({ node: node as Text, start: text.length })
    text += node.textContent ?? ""
  }
  const at = (offset: number, ending: boolean) =>
    pieces.find(
      ({ node, start }) =>
        (ending ? offset > start : offset >= start) && offset <= start + (node.textContent?.length ?? 0),
    )
  const tint: Range[] = []
  const tintOpen: Range[] = []
  const found = words.quotes.map((quote, index) => {
    const parts = quote.trim().split(/\s+/).filter(Boolean)
    if (parts.length === 0) return false
    const match = new RegExp(parts.map(escaped).join("\\s+")).exec(text)
    if (match === null) return false
    const first = at(match.index, false)
    const last = at(match.index + match[0].length, true)
    if (first === undefined || last === undefined) return false
    const range = document.createRange()
    range.setStart(first.node, match.index - first.start)
    range.setEnd(last.node, match.index + match[0].length - last.start)
    ;(words.open.includes(String(index)) ? tintOpen : tint).push(range)
    return true
  })
  const marks = (name: string, ranges: Range[]) => {
    if (typeof CSS === "undefined" || !("highlights" in CSS)) return
    if (ranges.length === 0) CSS.highlights.delete(name)
    else CSS.highlights.set(name, new Highlight(...ranges))
  }
  marks("mozaic-thread", tint)
  marks("mozaic-thread-open", tintOpen)
  return found
}

export const PAGE_THREADS = (words: PageWords) => `(${findWords.toString()})(${JSON.stringify(words)})`
