import { describe, expect, it } from "vitest"
import type { Form, Picks } from "../src/generated/mozaic_ui.ts"
import {
  afterSending,
  currentValue,
  draftKey,
  formPayload,
  mainLast,
  offWhy,
  pickedValues,
  previewPayload,
  startingValues,
  toggled,
} from "../src/renderer/forms.ts"

const form: Form = {
  fields: [
    { name: "text", label: "What happened", input: { _tag: "lines", value: "Say it" }, value: "", segmented: null },
    {
      name: "about",
      label: "About",
      input: { _tag: "choice", value: [{ value: "git", label: "git" }] },
      value: "git",
      segmented: null,
    },
  ],
  buttons: [],
  off: null,
  preview: null,
}

const checks: Picks = {
  options: [
    { value: "Lint", label: "Lint", description: "Biome and clippy" },
    { value: "Tests", label: "Tests", description: null },
    { value: "Types", label: "Types", description: null },
  ],
  many: true,
}

const question: Form = {
  fields: [
    { name: "picked", label: "Which checks?", input: { _tag: "picks", ...checks }, value: "[]", segmented: null },
    { name: "other", label: "Other", input: { _tag: "line", value: "Your own answer" }, value: "", segmented: null },
  ],
  buttons: [
    {
      label: "Answer",
      request: "mozaic:agent/answer-question",
      payload: '{"question":"1-1-0","skip":false}',
      strm: null,
      confirm: null,
    },
  ],
  off: null,
  preview: null,
}

describe("a form", () => {
  it("starts with each field's value and sends them all on top of a button's payload", () => {
    const values = { ...startingValues(form), text: "Show ahead counts" }
    expect(startingValues(form)).toEqual({ text: "", about: "git" })
    expect(JSON.parse(formPayload(form, '{"kind":"issue","text":"old"}', values))).toEqual({
      kind: "issue",
      text: "Show ahead counts",
      about: "git",
    })
  })

  it("empties what you typed once it's sent, keeping what you picked", () => {
    const sent = afterSending(form, { text: "Show ahead counts", about: "terminal" })
    expect(sent).toEqual({ about: "terminal" })
    expect(form.fields.map((field) => currentValue(field, sent))).toEqual(["", "terminal"])
  })

  it("checks and unchecks options in their own order, or picks one alone", () => {
    const lint = toggled(checks, "[]", "Lint")
    const both = toggled(checks, toggled(checks, lint, "Types"), "Tests")
    expect(pickedValues(both)).toEqual(["Lint", "Tests", "Types"])
    expect(pickedValues(toggled(checks, both, "Lint"))).toEqual(["Tests", "Types"])
    expect(pickedValues(toggled({ ...checks, many: false }, both, "Lint"))).toEqual(["Lint"])
    expect(pickedValues("not json")).toEqual([])
  })

  it("sends what's picked as a list of the form's own options, and forgets it once sent", () => {
    const values = { picked: '["Tests","Gone"]', other: "and docs" }
    expect(JSON.parse(formPayload(question, question.buttons[0]?.payload ?? "{}", values))).toEqual({
      question: "1-1-0",
      skip: false,
      picked: ["Tests"],
      other: "and docs",
    })
    expect(afterSending(question, values)).toEqual({})
  })

  it("shows what the form now holds once it's sent, such as an answer picked when you go back to it", () => {
    const sent = afterSending(question, { picked: '["Tests"]', other: "" })
    const answered: Form = {
      ...question,
      fields: question.fields.map((field) => (field.name === "picked" ? { ...field, value: '["Tests"]' } : field)),
    }
    expect(answered.fields.map((field) => currentValue(field, sent))).toEqual(['["Tests"]', ""])
  })

  it("keeps a draft for each form by where it is and what its buttons send", () => {
    const other: Form = {
      ...question,
      buttons: question.buttons.map((button) => ({ ...button, payload: '{"question":"2-1-0","skip":false}' })),
    }
    expect(draftKey("terminal:a", "form:1", question)).not.toEqual(draftKey("terminal:a", "form:1", other))
    expect(draftKey("terminal:a", "form:1", question)).toEqual(draftKey("terminal:a", "form:1", question))
  })

  it("greys a button while a field holds the value that rules it out, saying why", () => {
    const send = { label: "Send as an issue", request: "send", payload: "{}", strm: null, confirm: null }
    const change = { label: "Change it with your agent", request: "change", payload: "{}", strm: null, confirm: null }
    const ruled: Form = {
      ...form,
      buttons: [send, change],
      off: [{ request: "change", field: "about", value: "window", why: "Claude changes extensions" }],
    }
    expect(offWhy(ruled, startingValues(ruled), "change")).toBeNull()
    expect(offWhy(ruled, { about: "window" }, "change")).toBe("Claude changes extensions")
    expect(offWhy(ruled, { about: "window" }, "send")).toBeNull()
    expect(offWhy({ ...ruled, fields: [], off: ruled.off }, {}, "change")).toBeNull()
    expect(mainLast(ruled.buttons)).toEqual([change, send])
  })

  it("asks for the preview with the same fields a button would send, and only when it has one", () => {
    const preview = { label: "What's sent", request: "preview", payload: '{"kept":1}', strm: null, confirm: null }
    const previewed: Form = { ...form, preview }
    expect(previewPayload(form, {})).toBeNull()
    expect(JSON.parse(previewPayload(previewed, { text: "Hi" }) ?? "")).toEqual({ kept: 1, text: "Hi", about: "git" })
  })
})
