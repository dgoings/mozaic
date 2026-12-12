import { toJson } from "@mozaic/wit-json"
import { Effect, Schema } from "effect"
import { ContentRef } from "../generated/mozaic_common.ts"
import type { Connection } from "./connection.ts"
import { fileName, imageType } from "./files.ts"
import { answered } from "./requests.ts"

const decodeShown = Schema.decodeUnknownSync(ContentRef)
const shown = new Map<string, Promise<string>>()

export class Cleared extends Error {}

export const contentUrl = (connection: Connection, hash: string, type: string, name: string) => {
  const known = shown.get(hash)
  if (known) return known
  const url = Effect.runPromise(connection.readBytes(hash)).then((data) => {
    if (data === null) throw new Cleared(`${name} is gone from Mozaic's store`)
    return URL.createObjectURL(new Blob([new Uint8Array(data)], { type }))
  })
  shown.set(hash, url)
  url.catch(() => shown.delete(hash))
  return url
}

export const imageUrl = async (connection: Connection, stream: string, request: string, path: string) => {
  const reply = await answered({ connection, stream }, request, toJson({ path }))
  const { hash } = decodeShown(reply)
  return contentUrl(connection, hash, imageType(path) ?? "", fileName(path))
}
