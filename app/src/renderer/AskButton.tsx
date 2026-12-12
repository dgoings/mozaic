import { useState } from "react"
import { NameField } from "./NameField.tsx"

type Props = {
  label: string
  placeholder: string
  className?: string
  busy?: boolean
  lines?: boolean
  onSend: (text: string) => Promise<boolean>
}

export const BUSY = "Working…"

export function AskButton({ label, placeholder, className = "btn sm", busy = false, lines = false, onSend }: Props) {
  const [asking, setAsking] = useState(false)
  const [text, setText] = useState("")

  const send = (typed: string) => {
    setAsking(false)
    setText("")
    onSend(typed).then((sent) => {
      if (sent) return
      setText(typed)
      setAsking(true)
    })
  }

  if (!asking) {
    return (
      <button type="button" className={className} disabled={busy} aria-busy={busy} onClick={() => setAsking(true)}>
        {busy ? BUSY : label}
      </button>
    )
  }
  return (
    <NameField
      initial={text}
      placeholder={placeholder}
      className={lines ? "ask-lines" : "setting-field short"}
      lines={lines}
      asking
      onDone={send}
      onCancel={() => setAsking(false)}
    />
  )
}
