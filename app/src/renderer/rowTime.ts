import { clockOf } from "./chapters.ts"

export const labelAt = (label: string, at: bigint | number | string | null | undefined) =>
  at === null || at === undefined ? label : `${label} · ${clockOf(Number(at))}`
