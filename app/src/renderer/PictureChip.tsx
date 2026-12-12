import { useEffect, useState } from "react"
import type { Connection } from "./connection.ts"
import { ImageDialog } from "./ImageBlock.tsx"
import { contentUrl } from "./images.ts"

type Props = { connection: Connection; label: string; image: string; onRemove: () => void }

const TYPE = "image/png"

const useThumbnail = (connection: Connection, image: string, label: string) => {
  const [url, setUrl] = useState<string>()
  useEffect(() => {
    let current = true
    contentUrl(connection, image, TYPE, label).then(
      (made) => current && setUrl(made),
      () => current && setUrl(undefined),
    )
    return () => {
      current = false
    }
  }, [connection, image, label])
  return url
}

export function PictureChip({ connection, label, image, onRemove }: Props) {
  const url = useThumbnail(connection, image, label)
  const [open, setOpen] = useState(false)
  return (
    <span className="context-chip picture-chip">
      <button
        type="button"
        className="chip-open"
        aria-label={`${label}. Show full size`}
        disabled={url === undefined}
        onClick={() => setOpen(true)}
      >
        {url !== undefined && <img className="chip-thumb" src={url} alt="" />}
        {label}
      </button>
      <button type="button" aria-label={`Remove ${label}`} onClick={onRemove}>
        ×
      </button>
      {open && url !== undefined && <ImageDialog url={url} alt={label} title={label} onClose={() => setOpen(false)} />}
    </span>
  )
}
