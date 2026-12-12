import { useEffect, useState } from "react"
import type { Image } from "../generated/mozaic_ui.ts"
import type { Connection } from "./connection.ts"
import { DialogFrame } from "./DialogFrame.tsx"
import { Cleared, contentUrl, imageUrl } from "./images.ts"
import { type Source, sourceOf, widthStyle } from "./picture.ts"
import { failure } from "./requests.ts"

type Props = { connection: Connection; stream: string; pkg: string; image: Image }

type Loaded = { readonly url: string } | { readonly problem: string; readonly cleared: boolean } | undefined

const CLEARED = "This was cleared from storage."

const loading = (connection: Connection, stream: string, source: Source): Promise<string> => {
  if (source.kind === "content") return contentUrl(connection, source.hash, source.type, source.name)
  if (source.kind === "file") return imageUrl(connection, stream, source.load, source.path)
  return Promise.reject(new Error(source.problem))
}

const useLoaded = (connection: Connection, stream: string, pkg: string, image: Image): Loaded => {
  const [loaded, setLoaded] = useState<Loaded>()
  const { content, format, path, load } = image
  useEffect(() => {
    let current = true
    const source = sourceOf({ content, format, path, load }, pkg)
    loading(connection, stream, source).then(
      (url) => current && setLoaded({ url }),
      (error: unknown) => current && setLoaded({ problem: failure(error), cleared: error instanceof Cleared }),
    )
    return () => {
      current = false
    }
  }, [connection, stream, pkg, content, format, path, load])
  return loaded
}

type DialogProps = { url: string; alt: string; title: string; onClose: () => void }

export function ImageDialog({ url, alt, title, onClose }: DialogProps) {
  const [actual, setActual] = useState(false)
  return (
    <DialogFrame
      title={title}
      hint="Click the picture to switch between fitting the window and full size."
      wide
      onClose={onClose}
    >
      <div className="kit-image-viewer">
        <button
          type="button"
          className={actual ? "kit-image-zoom actual" : "kit-image-zoom"}
          aria-label={actual ? "Fit to the window" : "Show full size"}
          onClick={() => setActual(!actual)}
        >
          <img src={url} alt={alt} />
        </button>
      </div>
    </DialogFrame>
  )
}

export function ImageBlock({ connection, stream, pkg, image }: Props) {
  const loaded = useLoaded(connection, stream, pkg, image)
  const [open, setOpen] = useState(false)
  const label = image.caption === null ? image.alt : `${image.alt}. ${image.caption}`

  return (
    <figure className="kit-image" style={widthStyle(image)}>
      {loaded === undefined && <span className="kit-image-wait">{image.alt}</span>}
      {loaded !== undefined && "problem" in loaded && (
        <span className="missing-image" title={loaded.problem}>
          {loaded.cleared ? CLEARED : `Couldn't show: ${image.alt}`}
        </span>
      )}
      {loaded !== undefined && "url" in loaded && (
        <button
          type="button"
          className="kit-image-open"
          aria-label={`${label}. Show full size`}
          onClick={() => setOpen(true)}
        >
          <img src={loaded.url} alt={image.alt} />
        </button>
      )}
      {image.caption !== null && <figcaption>{image.caption}</figcaption>}
      {open && loaded !== undefined && "url" in loaded && (
        <ImageDialog
          url={loaded.url}
          alt={image.alt}
          title={image.caption ?? image.alt}
          onClose={() => setOpen(false)}
        />
      )}
    </figure>
  )
}
