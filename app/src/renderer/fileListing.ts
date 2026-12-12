import { toJson } from "@mozaic/wit-json"
import { Effect, Schema } from "effect"
import { useEffect, useState } from "react"
import { ContentRef } from "../generated/mozaic_common.ts"
import type { Connection } from "./connection.ts"
import type { Listed } from "./fileSearch.ts"
import { FIND_FILES } from "./hosts.ts"
import { FILE } from "./kinds.ts"
import { answered } from "./requests.ts"

const decodeListed = Schema.decodeUnknownSync(ContentRef)

const listedIn = async (connection: Connection, folder: string): Promise<Listed> => {
  const reply = await answered({ connection, stream: FILE }, FIND_FILES, toJson({ folder }))
  const text = (await Effect.runPromise(connection.read(decodeListed(reply).hash))) ?? ""
  return { folder, text }
}

export type Listing = {
  readonly listed: readonly Listed[]
  readonly loading: boolean
  readonly problem: string | undefined
}

export const useFileListing = (connection: Connection, folders: readonly string[], wanted: boolean): Listing => {
  const [listing, setListing] = useState<Listing>({ listed: [], loading: false, problem: undefined })
  const key = JSON.stringify(folders)
  useEffect(() => {
    if (!wanted) return
    let current = true
    setListing((now) => ({ ...now, loading: true }))
    Promise.allSettled((JSON.parse(key) as string[]).map((folder) => listedIn(connection, folder))).then((results) => {
      if (!current) return
      const failed = results.find((result) => result.status === "rejected")
      setListing({
        listed: results.flatMap((result) => (result.status === "fulfilled" ? [result.value] : [])),
        loading: false,
        problem: failed ? String(failed.reason instanceof Error ? failed.reason.message : failed.reason) : undefined,
      })
    })
    return () => {
      current = false
    }
  }, [connection, key, wanted])
  return listing
}
