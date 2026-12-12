import type { Locator } from "@playwright/test"

export const SCROLLS_SIDEWAYS = [
  ".kit-board",
  ".kit-banner-output",
  ".kit-code",
  ".kit-form-quote",
  ".kit-form-preview",
  ".kit-table-frame",
  ".diff-body",
  ".tab-list",
  "pre",
].join(", ")

export const NOT_BY_WIDTH = ["input", "textarea", ".graph", ".sidebar-frame"].join(", ")

export type Overflow = { readonly at: string; readonly why: string }

export const overflowing = (root: Locator): Promise<Overflow[]> =>
  root.evaluate(
    (box, [allowed, measured]) => {
      const found: { at: string; why: string }[] = []
      const edge = box.getBoundingClientRect()
      const name = (el: Element) =>
        `${el.tagName.toLowerCase()}${el.className && typeof el.className === "string" ? `.${el.className.trim().split(/\s+/).join(".")}` : ""} "${(el.textContent ?? "").trim().slice(0, 40)}"`
      const scrolls = (el: Element) => el.matches(allowed)
      const cuts = (el: Element) => getComputedStyle(el).textOverflow === "ellipsis"
      const visit = (el: Element) => {
        const style = getComputedStyle(el)
        if (style.display === "none" || style.visibility === "hidden") return
        if (el.classList.contains("sr-only")) return
        if (el !== box && scrolls(el)) return
        if (el !== box && cuts(el)) {
          const truncated = el.scrollWidth > el.clientWidth + 1
          if (truncated && !(el as HTMLElement).title && !el.closest("[title]"))
            found.push({ at: name(el), why: "cut without a title" })
          return
        }
        const rect = el.getBoundingClientRect()
        if (rect.width > 0 && (rect.right > edge.right + 1 || rect.left < edge.left - 1))
          found.push({
            at: name(el),
            why: `past the panel: ${Math.round(rect.left - edge.left)}..${Math.round(rect.right - edge.left)} of ${Math.round(edge.width)}`,
          })
        else if (
          el.scrollWidth > el.clientWidth + 1 &&
          el.clientWidth > 0 &&
          style.display !== "inline" &&
          !el.matches(measured)
        )
          found.push({ at: name(el), why: `content ${el.scrollWidth} in a box of ${el.clientWidth}` })
        for (const child of el.children) visit(child)
      }
      visit(box)
      return found
    },
    [SCROLLS_SIDEWAYS, NOT_BY_WIDTH] as const,
  )
