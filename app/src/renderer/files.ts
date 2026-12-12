const IMAGE_TYPES: ReadonlyMap<string, string> = new Map([
  ["png", "image/png"],
  ["jpg", "image/jpeg"],
  ["jpeg", "image/jpeg"],
  ["gif", "image/gif"],
  ["webp", "image/webp"],
  ["svg", "image/svg+xml"],
  ["avif", "image/avif"],
  ["bmp", "image/bmp"],
  ["ico", "image/x-icon"],
])

export const imageType = (path: string) => IMAGE_TYPES.get(path.split(".").at(-1)?.toLowerCase() ?? "")

export const fileName = (path: string) => path.split("/").filter(Boolean).at(-1) ?? path

export const fileType = (path: string) => (fileName(path).split(".").slice(1).at(-1) ?? "").toLowerCase()

export type Spot = { readonly path: string; readonly line: number | null }

export const folderOf = (path: string) => path.slice(0, path.lastIndexOf("/") + 1)

const resolved = (path: string, folder: string) =>
  decodeURIComponent(new URL(path, `file://${folder.endsWith("/") ? folder : `${folder}/`}`).pathname)

const isLocal = (href: string) => !(href.startsWith("#") || /^[a-z][a-z0-9+.-]*:/i.test(href.replace(/^file:/i, "")))

export const linkedText = (href: string) =>
  isLocal(href) ? decodeURIComponent(href.replace(/^file:\/\//i, "").replace(/[?#].*$/, "")) : null

export const linkedPath = (href: string, folder: string) => {
  if (!isLocal(href)) return null
  return resolved(href.replace(/^file:\/\//i, ""), folder)
}

const SPOT = /^(.+?)(?::(\d+))?(?::\d+)?$/

const fileExtensions = /\.(txt|md|ts|tsx|js|jsx|mjs|json|rs|toml|ya?ml|py|go|sh|zsh|css|html|lock|wit|sql|log)(:\d+)*$/i

const gitRefs = /^(?:(?:refs|remotes)\/.|(?:origin|upstream)\/[^/]+(?:\/|$))/

export const isGitRef = (text: string) => gitRefs.test(text) && !text.endsWith("/") && !fileExtensions.test(text)

export const looksLikePath = (text: string) =>
  !/\s/.test(text) && (text.includes("/") || fileExtensions.test(text)) && !isGitRef(text)

export const isUrl = (text: string) => /^[a-z][a-z0-9+.-]*:\/\//i.test(text)

export const codeSpot = (text: string, home: string): Spot | null => {
  const [, path = "", line] = SPOT.exec(text) ?? []
  if (path === "" || isUrl(path)) return null
  return {
    path: path.startsWith("~/") && home !== "" ? `${home}${path.slice(1)}` : path,
    line: line === undefined ? null : Number(line),
  }
}

export const inFolder = ({ path, line }: Spot, folder: string): Spot => ({ path: resolved(path, folder), line })

export const codePath = (text: string, folder: string, home: string): Spot | null => {
  const spot = codeSpot(text, home)
  return spot && inFolder(spot, folder)
}
