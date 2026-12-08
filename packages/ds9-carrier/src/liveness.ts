export const PING_EVERY = 10_000
export const SILENT_AFTER = 30_000
export const LATE_BY = 20_000
export const TICK = 1_000

export type LivenessOptions = {
  replace: (why: string) => void
  ping?: () => void
  tick?: () => void
  silentAfter?: number
  pingEvery?: number
  lateBy?: number
  every?: number
}

export class Liveness {
  readonly #options: LivenessOptions
  readonly #silentAfter: number
  readonly #pingEvery: number
  readonly #lateBy: number
  readonly #every: number
  #heard = 0
  #last = 0
  #pinged = 0
  #timer: ReturnType<typeof setInterval> | undefined

  constructor(options: LivenessOptions) {
    this.#options = options
    this.#silentAfter = options.silentAfter ?? SILENT_AFTER
    this.#pingEvery = options.pingEvery ?? (options.silentAfter ?? SILENT_AFTER) / 3
    this.#lateBy = options.lateBy ?? LATE_BY
    this.#every = options.every ?? TICK
  }

  start(): void {
    this.stop()
    const now = Date.now()
    this.#heard = now
    this.#last = now
    this.#pinged = now
    this.#timer = setInterval(() => this.#check(), this.#every)
  }

  heard(): void {
    this.#heard = Date.now()
  }

  stop(): void {
    if (this.#timer !== undefined) clearInterval(this.#timer)
    this.#timer = undefined
  }

  #check(): void {
    const now = Date.now()
    const late = now - this.#last - this.#every
    this.#last = now
    const why =
      late > this.#lateBy
        ? `a timer fired ${seconds(late)} s late`
        : now - this.#heard >= this.#silentAfter
          ? `nothing heard for ${seconds(now - this.#heard)} s`
          : null
    if (why) {
      this.#replace(why)
      return
    }
    if (this.#options.ping && now - this.#pinged >= this.#pingEvery) {
      this.#pinged = now
      this.#options.ping()
    }
    this.#options.tick?.()
  }

  #replace(why: string): void {
    this.stop()
    this.#options.replace(why)
  }
}

const seconds = (ms: number): number => Math.round(ms / 100) / 10
