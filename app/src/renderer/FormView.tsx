import { useAtom } from "@effect/atom-react"
import { createContext, type KeyboardEvent, type ReactNode, useContext, useId } from "react"
import { createPortal } from "react-dom"
import type { Action, ChoiceOption, Form, FormField } from "../generated/mozaic_ui.ts"
import { BUSY } from "./AskButton.tsx"
import { formDraftAtom } from "./atoms.ts"
import { segmented } from "./buttons.ts"
import { Dropdown } from "./Dropdown.tsx"
import { PreviewText, PreviewToggle, usePreview } from "./FormPreview.tsx"
import {
  afterSending,
  currentValue,
  formPayload,
  mainLast,
  offWhy,
  pickedValues,
  startingValues,
  toggled,
  type Values,
} from "./forms.ts"
import { PicksView } from "./PicksView.tsx"
import type { Answering } from "./requests.ts"
import { SegmentedChoice } from "./SegmentedChoice.tsx"

export type CardPlacing = { readonly slot: HTMLElement | null; readonly named: string | null }

export const CardForm = createContext<CardPlacing | null>(null)

export type Paged = { readonly onSent: () => void; readonly onCancel: (() => void) | null }

export const PagedForm = createContext<Paged | null>(null)

type Props = {
  draft: string
  form: Form
  pending: string | undefined
  onAct: (action: Action) => Promise<boolean>
  answering?: Answering
}

type FieldProps = {
  id: string
  field: FormField
  value: string
  onChange: (value: string) => void
}

type ChoiceProps = {
  label: string
  options: readonly ChoiceOption[]
  value: string
  className: string
  onChange: (value: string) => void
  children: ReactNode
}

function ChoiceDropdown({ label, options, value, className, onChange, children }: ChoiceProps) {
  return (
    <Dropdown
      label={label}
      current={value}
      choices={options.map((option) => ({
        value: option.value,
        name: option.label,
        description: null,
        group: null,
      }))}
      className={className}
      onChoose={onChange}
    >
      {children}
    </Dropdown>
  )
}

const pickedLabel = (options: readonly ChoiceOption[], value: string) =>
  options.find((option) => option.value === value)?.label ?? value

function Field({ id, field, value, onChange }: FieldProps) {
  const { input, label } = field
  if (input._tag === "picks")
    return (
      <PicksView
        id={id}
        picks={input}
        chosen={pickedValues(value)}
        onPick={(option) => onChange(toggled(input, value, option))}
      />
    )
  if (input._tag === "choice" && segmented(input.value.length, field.segmented))
    return (
      <SegmentedChoice
        label={label}
        options={input.value.map((option) => ({ value: option.value, name: option.label }))}
        current={value}
        onChoose={onChange}
      />
    )
  if (input._tag === "choice")
    return (
      <ChoiceDropdown
        label={label}
        options={input.value}
        value={value}
        className="btn sm choice-pick"
        onChange={onChange}
      >
        {pickedLabel(input.value, value)}
      </ChoiceDropdown>
    )
  if (input._tag === "removable")
    return (
      <div className="kit-form-removable">
        <pre id={id} className="kit-form-quote">
          {value}
        </pre>
        <button
          type="button"
          className="tp-close"
          aria-label={`Leave out ${label}`}
          title={`Leave out ${label}`}
          onClick={() => onChange("")}
        >
          ×
        </button>
      </div>
    )
  if (input._tag === "lines")
    return (
      <textarea
        id={id}
        className="kit-form-text"
        rows={3}
        placeholder={input.value}
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
    )
  return (
    <input
      id={id}
      className="setting-field wide"
      placeholder={input.value}
      value={value}
      onChange={(event) => onChange(event.target.value)}
    />
  )
}

type ButtonProps = {
  form: Form
  values: Values
  button: Action
  pending: string | undefined
  main: boolean
  onSend: (action: Action) => void
}

function FormButton({ form, values, button, pending, main, onSend }: ButtonProps) {
  const why = offWhy(form, values, button.request)
  const busy = pending === button.label
  return (
    <button
      type="button"
      className={main ? "btn sm primary" : "btn sm"}
      disabled={pending !== undefined || why !== null}
      title={why ?? undefined}
      aria-busy={busy}
      onClick={() => onSend(button)}
    >
      {busy ? BUSY : button.label}
      {main && !busy && <kbd>⌘↩</kbd>}
    </button>
  )
}

const sendingMain =
  (form: Form, values: Values, pending: string | undefined, onSend: (action: Action) => void) =>
  (event: KeyboardEvent<HTMLFormElement>) => {
    const usable = form.buttons.find((button) => offWhy(form, values, button.request) === null)
    if (event.key !== "Enter" || !event.metaKey || usable === undefined || pending !== undefined) return
    event.preventDefault()
    onSend(usable)
  }

type CardFieldProps = FieldProps & { card: CardPlacing }

const focusOnce = (area: HTMLTextAreaElement | null) => area?.focus({ preventScroll: true })

function CardField({ id, field, value, onChange, card }: CardFieldProps) {
  const { input, label } = field
  if (input._tag === "choice") {
    const picker = (
      <ChoiceDropdown label={label} options={input.value} value={value} className="card-choice" onChange={onChange}>
        {label} <b className="card-choice-pick">{pickedLabel(input.value, value)}</b>
      </ChoiceDropdown>
    )
    return card.slot === null ? picker : createPortal(picker, card.slot)
  }
  if (input._tag === "removable")
    return value === "" ? null : (
      <div className="card-context">
        <span className="context-chip">
          <span className="chip-name">{card.named ?? label}</span>
          <button
            type="button"
            aria-label={`Leave out ${label}`}
            title={`Leave out ${label}`}
            onClick={() => onChange("")}
          >
            ×
          </button>
        </span>
        <pre id={id} className="ask-card-quote">
          {value}
        </pre>
      </div>
    )
  if (input._tag === "lines")
    return (
      <textarea
        id={id}
        ref={focusOnce}
        className="ask-card-field"
        aria-label={label}
        placeholder={input.value}
        rows={3}
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
    )
  return <Field id={id} field={field} value={value} onChange={onChange} />
}

type CardProps = {
  form: Form
  values: Values
  pending: string | undefined
  card: CardPlacing
  onChange: (name: string, value: string) => void
  onSend: (action: Action) => void
}

function CardFormView({ form, values, pending, card, onChange, onSend }: CardProps) {
  const id = useId()
  const shown = mainLast(form.buttons)
  return (
    <form
      className="card-form"
      onSubmit={(event) => event.preventDefault()}
      onKeyDown={sendingMain(form, values, pending, onSend)}
    >
      {form.fields.map((field) => (
        <CardField
          key={field.name}
          id={`${id}-${field.name}`}
          field={field}
          value={currentValue(field, values)}
          card={card}
          onChange={(value) => onChange(field.name, value)}
        />
      ))}
      <div className="ask-card-foot">
        <span className="hint">Esc</span>
        <span className="grow" />
        {shown.map((button) => (
          <FormButton
            key={button.label}
            form={form}
            values={values}
            button={button}
            pending={pending}
            main={button === form.buttons[0]}
            onSend={onSend}
          />
        ))}
      </div>
    </form>
  )
}

export function FormView({ draft, form, pending, onAct, answering }: Props) {
  const [kept, setKept] = useAtom(formDraftAtom(draft))
  const card = useContext(CardForm)
  const paged = useContext(PagedForm)
  const values = kept ?? startingValues(form)
  const id = useId()
  const previewId = `${id}-preview`
  const preview = usePreview(answering, form, values)
  const send = (action: Action) =>
    onAct({ ...action, payload: formPayload(form, action.payload, values) }).then((sent) => {
      if (!sent) return
      setKept(afterSending(form, values))
      paged?.onSent()
    })
  const changed = (name: string, value: string) => setKept({ ...values, [name]: value })
  const cancel = () => {
    setKept(null)
    paged?.onCancel?.()
  }
  if (card !== null)
    return (
      <CardFormView
        form={form}
        values={values}
        pending={pending}
        card={card}
        onChange={changed}
        onSend={(action) => void send(action)}
      />
    )
  return (
    <form
      className="kit-form"
      onSubmit={(event) => event.preventDefault()}
      onKeyDown={paged === null ? undefined : sendingMain(form, values, pending, (action) => void send(action))}
    >
      {form.fields.map((field) => {
        const fieldId = `${id}-${field.name}`
        const onChange = (value: string) => changed(field.name, value)
        if (field.input._tag === "picks")
          return (
            <fieldset key={field.name} className="kit-form-field kit-form-picks">
              <legend className="choice-label">{field.label}</legend>
              <Field id={fieldId} field={field} value={currentValue(field, values)} onChange={onChange} />
            </fieldset>
          )
        const value = currentValue(field, values)
        if (field.input._tag === "removable" && value === "") return null
        return (
          <div key={field.name} className={field.input._tag === "choice" ? "kit-form-field choice" : "kit-form-field"}>
            {field.input._tag === "choice" ? (
              <span className="choice-label" aria-hidden="true">
                {field.label}
              </span>
            ) : (
              <label className="choice-label" htmlFor={fieldId}>
                {field.label}
              </label>
            )}
            <Field id={fieldId} field={field} value={value} onChange={onChange} />
          </div>
        )
      })}
      <div className="kit-form-buttons">
        {preview && <PreviewToggle preview={preview} controls={previewId} />}
        {paged?.onCancel && (
          <button type="button" className="btn sm" disabled={pending !== undefined} onClick={cancel}>
            Cancel
          </button>
        )}
        {(paged === null ? form.buttons : mainLast(form.buttons)).map((button) => (
          <FormButton
            key={button.label}
            form={form}
            values={values}
            button={button}
            pending={pending}
            main={paged !== null && button === form.buttons[0]}
            onSend={(action) => void send(action)}
          />
        ))}
      </div>
      {preview && <PreviewText preview={preview} id={previewId} />}
    </form>
  )
}
