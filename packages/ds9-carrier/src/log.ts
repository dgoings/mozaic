import { appendFileSync, mkdirSync, renameSync, statSync } from "node:fs"
import { dirname } from "node:path"

export const LOG_CAP = 1024 * 1024

export class Log {
  readonly path: string
  readonly cap: number
  #size: number

  constructor(path: string, cap = LOG_CAP) {
    this.path = path
    this.cap = cap
    this.#size = sizeOf(path)
    try {
      mkdirSync(dirname(path), { recursive: true })
    } catch {}
  }

  write(text: string): void {
    const line = `${new Date().toISOString()} ${text}\n`
    const bytes = Buffer.byteLength(line)
    try {
      if (this.#size > 0 && this.#size + bytes > this.cap) {
        renameSync(this.path, `${this.path}.1`)
        this.#size = 0
      }
      appendFileSync(this.path, line)
      this.#size += bytes
    } catch {}
  }
}

const sizeOf = (path: string): number => {
  try {
    return statSync(path).size
  } catch {
    return 0
  }
}
