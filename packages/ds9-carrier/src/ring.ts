export const RING_BYTES = 16 * 1024 * 1024
export const RING_FRAMES = 50_000

export type Replay = { gap: boolean; first: number; frames: string[] }

export class Ring {
  readonly maxBytes: number
  readonly maxFrames: number
  next = 0
  dropped = 0
  #frames: string[] = []
  #head = 0
  #bytes = 0

  constructor(maxBytes = RING_BYTES, maxFrames = RING_FRAMES) {
    this.maxBytes = maxBytes
    this.maxFrames = maxFrames
  }

  get size(): number {
    return this.#frames.length - this.#head
  }

  get bytes(): number {
    return this.#bytes
  }

  get first(): number {
    return this.next - this.size
  }

  full(): boolean {
    return this.size >= this.maxFrames || this.#bytes >= this.maxBytes
  }

  add(build: (num: number) => string): string {
    const text = build(this.next)
    this.next += 1
    this.#frames.push(text)
    this.#bytes += Buffer.byteLength(text)
    while (this.size > 1 && (this.size > this.maxFrames || this.#bytes > this.maxBytes)) {
      this.#dropOldest()
      this.dropped += 1
    }
    return text
  }

  ack(upTo: number): void {
    const end = Math.min(upTo, this.next)
    while (this.first < end) this.#dropOldest()
  }

  from(start: number): Replay {
    const gap = start < this.first
    const begin = Math.max(start, this.first)
    const offset = this.#head + (begin - this.first)
    return { gap, first: this.first, frames: this.#frames.slice(offset) }
  }

  clear(): void {
    this.next = 0
    this.#frames = []
    this.#head = 0
    this.#bytes = 0
  }

  #dropOldest(): void {
    const oldest = this.#frames[this.#head]
    if (oldest === undefined) return
    this.#bytes -= Buffer.byteLength(oldest)
    this.#frames[this.#head] = ""
    this.#head += 1
    if (this.#head > 1024 && this.#head * 2 > this.#frames.length) {
      this.#frames = this.#frames.slice(this.#head)
      this.#head = 0
    }
  }
}
