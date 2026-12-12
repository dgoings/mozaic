type Props = { path: string; folder: string; onAdd: () => void; onDismiss: () => void }

const fileName = (path: string) => path.split("/").filter(Boolean).at(-1) ?? path

const focusOnce = (button: HTMLButtonElement | null) => button?.focus({ preventScroll: true })

export function RevealOffer({ path, folder, onAdd, onDismiss }: Props) {
  return (
    <section className="explorer-offer" aria-label="Reveal in Files">
      <p title={path}>
        <b>{fileName(path)}</b> isn't in this workspace's Files.
      </p>
      <div className="explorer-offer-buttons">
        <button
          ref={focusOnce}
          type="button"
          className="btn sm primary explorer-offer-button"
          title={folder}
          onClick={onAdd}
        >
          Add {fileName(folder)} to Files
        </button>
        <button type="button" className="btn sm explorer-offer-button" onClick={onDismiss}>
          Not now
        </button>
      </div>
    </section>
  )
}
