import type { Readable } from "node:stream"

export type LineHandlers = {
  line: (line: string) => void
  oversize?: (bytes: number) => void
  end?: () => void
}

export function eachLine(stream: Readable, max: number, on: LineHandlers): void {
  let pending: Buffer[] = []
  let length = 0
  let skipped = 0

  const emit = (tail: Buffer): void => {
    if (skipped > 0 || length + tail.length > max) {
      on.oversize?.(skipped + length + tail.length)
      skipped = 0
      pending = []
      length = 0
      return
    }
    const whole = pending.length === 0 ? tail : Buffer.concat([...pending, tail])
    pending = []
    length = 0
    on.line(whole.toString("utf8"))
  }

  const keep = (part: Buffer): void => {
    if (skipped > 0) {
      skipped += part.length
      return
    }
    if (length + part.length > max) {
      skipped = length + part.length
      pending = []
      length = 0
      return
    }
    pending.push(part)
    length += part.length
  }

  stream.on("data", (chunk: Buffer | string) => {
    let data = typeof chunk === "string" ? Buffer.from(chunk) : chunk
    let at = data.indexOf(10)
    while (at !== -1) {
      emit(data.subarray(0, at))
      data = data.subarray(at + 1)
      at = data.indexOf(10)
    }
    if (data.length > 0) keep(data)
  })
  stream.on("end", () => {
    if (length > 0 || skipped > 0) emit(Buffer.alloc(0))
    on.end?.()
  })
}
