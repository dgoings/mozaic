import type { Form, FormField, Picks } from "../generated/mozaic_ui.ts"

export type Values = Readonly<Record<string, string>>

export const startingValues = (form: Form): Values =>
  Object.fromEntries(form.fields.map(({ name, value }) => [name, value]))

export const draftKey = (stream: string, block: string, form: Form): string =>
  [stream, block, ...form.buttons.map(({ request, payload }) => `${request} ${payload}`)].join("\n")

export const pickedValues = (value: string): readonly string[] => {
  try {
    const parsed: unknown = JSON.parse(value)
    return Array.isArray(parsed) ? parsed.filter((each): each is string => typeof each === "string") : []
  } catch {
    return []
  }
}

export const toggledValues = (picks: Picks, chosen: readonly string[], option: string): readonly string[] => {
  if (!picks.many) return [option]
  const was = new Set(chosen)
  if (was.has(option)) was.delete(option)
  else was.add(option)
  return picks.options.map((each) => each.value).filter((each) => was.has(each))
}

export const toggled = (picks: Picks, value: string, option: string): string =>
  JSON.stringify(toggledValues(picks, pickedValues(value), option))

export const currentValue = ({ name, value }: FormField, values: Values): string => values[name] ?? value

const sent = ({ input }: FormField, value: string): unknown =>
  input._tag === "picks"
    ? pickedValues(value).filter((each) => input.options.some((option) => option.value === each))
    : value

export const formPayload = (form: Form, payload: string, values: Values): string =>
  JSON.stringify({
    ...JSON.parse(payload),
    ...Object.fromEntries(form.fields.map((field) => [field.name, sent(field, currentValue(field, values))])),
  })

export const previewPayload = (form: Form, values: Values): string | null =>
  form.preview === null ? null : formPayload(form, form.preview.payload, values)

export const afterSending = (form: Form, values: Values): Values =>
  Object.fromEntries(
    form.fields
      .filter(({ input }) => input._tag === "choice")
      .map((field) => [field.name, currentValue(field, values)]),
  )

const fieldValue = (form: Form, name: string) => form.fields.find((field) => field.name === name)?.value

export const offWhy = (form: Form, values: Values, request: string): string | null =>
  (form.off ?? []).find(
    (off) => off.request === request && (values[off.field] ?? fieldValue(form, off.field)) === off.value,
  )?.why ?? null

export const mainLast = <T>(buttons: readonly T[]): readonly T[] => [...buttons].reverse()
