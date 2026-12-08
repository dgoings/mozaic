import { join } from "node:path"
import { SANDBOX_HOME } from "./acp.ts"

export const KEY = /^[0-9a-f]{16}$/
export const NO_HOLDER = 3

export const sessionsIn = (home: string): string => join(home, ".mozaic", "ds9", "sessions")
export const socketName = (key: string): string => `${key}.sock`
export const holderLogIn = (home: string, key: string): string => join(home, ".mozaic", "ds9", "logs", `${key}.log`)
export const linkIn = (home: string, hash: string): string => `${home}/.mozaic/ds9/link/${hash}`
export const sandboxLink = (hash: string): string => linkIn(SANDBOX_HOME, hash)
