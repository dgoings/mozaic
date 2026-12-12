import { Schema } from "effect"
import type { SeveralMatches } from "../generated/mozaic_canvas.ts"
import type { Sent } from "../generated/mozaic_ui.ts"
import { folderOf } from "./files.ts"
import { type Answering, answered, argued } from "./requests.ts"

const decodePaths = Schema.decodeUnknownSync(Schema.Array(Schema.String))

export const pathsFound = (answering: Answering, pkg: string, opens: Sent, text: string, folder: string) =>
  answered(answering, `${pkg}/${opens.request}`, argued(opens.payload, JSON.stringify({ text, folder }))).then(
    decodePaths,
  )

export type Landing =
  | { readonly kind: "missing" }
  | { readonly kind: "open"; readonly paths: readonly string[] }
  | { readonly kind: "pick"; readonly paths: readonly string[] }

export const landing = (found: readonly string[], several: SeveralMatches): Landing => {
  const [first] = found
  if (first === undefined) return { kind: "missing" }
  if (found.length === 1 || several === "closest") return { kind: "open", paths: [first] }
  return { kind: several === "all" ? "open" : "pick", paths: found }
}

export const missing = (text: string, inside: string) => `Couldn't find \`${text}\` in ${inside}`

export const shownFolder = (path: string, home: string) => {
  const folder = folderOf(path).replace(/\/$/, "")
  return home !== "" && (folder === home || folder.startsWith(`${home}/`)) ? `~${folder.slice(home.length)}` : folder
}
