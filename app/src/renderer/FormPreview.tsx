import { useEffect, useState } from "react"
import type { Form } from "../generated/mozaic_ui.ts"
import { previewPayload, type Values } from "./forms.ts"
import { type Answering, answered, failure } from "./requests.ts"

const WAIT_MS = 250

type Shown = { readonly text: string; readonly failed: boolean }

export type Preview = {
  readonly label: string
  readonly open: boolean
  readonly shown: Shown | null
  readonly toggle: () => void
}

export function usePreview(answering: Answering | undefined, form: Form, values: Values): Preview | null {
  const [open, setOpen] = useState(false)
  const [shown, setShown] = useState<Shown | null>(null)
  const request = form.preview?.request ?? null
  const payload = previewPayload(form, values)
  const { connection, stream } = answering ?? {}
  useEffect(() => {
    if (!open || request === null || payload === null || connection === undefined || stream === undefined) return
    let current = true
    const timer = setTimeout(() => {
      answered({ connection, stream }, request, payload).then(
        (text) => current && setShown({ text: String(text), failed: false }),
        (error) => current && setShown({ text: failure(error), failed: true }),
      )
    }, WAIT_MS)
    return () => {
      current = false
      clearTimeout(timer)
    }
  }, [open, request, payload, connection, stream])
  if (form.preview === null || answering === undefined) return null
  return { label: form.preview.label, open, shown, toggle: () => setOpen(!open) }
}

export function PreviewToggle({ preview, controls }: { preview: Preview; controls: string }) {
  return (
    <button
      type="button"
      className="kit-form-preview-toggle"
      aria-expanded={preview.open}
      aria-controls={controls}
      onClick={preview.toggle}
    >
      <span aria-hidden="true">{preview.open ? "▾" : "▸"}</span> {preview.label}
    </button>
  )
}

export function PreviewText({ preview, id }: { preview: Preview; id: string }) {
  if (!preview.open) return null
  return (
    <pre id={id} className={preview.shown?.failed ? "kit-form-preview failed" : "kit-form-preview"}>
      {preview.shown?.text ?? "…"}
    </pre>
  )
}
