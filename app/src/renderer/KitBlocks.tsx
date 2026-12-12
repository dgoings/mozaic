import { useAtomValue } from "@effect/atom-react"
import { type ReactNode, useMemo, useState } from "react"
import type { Action, Block, Card, Choice, SectionHeading, Sent } from "../generated/mozaic_ui.ts"
import { ActivityView } from "./ActivityView.tsx"
import { AskButton, BUSY } from "./AskButton.tsx"
import { actionName, confirmed, questionParts } from "./alerts.ts"
import { sectionContentAtom, shownWhileAtom } from "./atoms.ts"
import { BarView } from "./BarView.tsx"
import { BoardView } from "./BoardView.tsx"
import { buttonRun } from "./buttons.ts"
import { CardView, EventView } from "./CardView.tsx"
import { ChecklistView } from "./ChecklistView.tsx"
import { ChoiceView } from "./ChoiceView.tsx"
import { heldAfter, onRail } from "./cards.ts"
import type { Connection } from "./connection.ts"
import { DiffView } from "./Diff.tsx"
import { EditorBlock } from "./EditorBlock.tsx"
import { EmptyView } from "./EmptyView.tsx"
import { FileTreeView } from "./FileTree.tsx"
import { FilterBar } from "./FilterBar.tsx"
import { FormView } from "./FormView.tsx"
import { besideOthers } from "./facts.ts"
import { counted, EVERYTHING, kept, type Narrowing, ofCard, ofEntry } from "./filtering.ts"
import { draftKey } from "./forms.ts"
import { GraphView } from "./GraphView.tsx"
import { useHeld } from "./held.ts"
import { ImageBlock } from "./ImageBlock.tsx"
import { ItemView } from "./ItemSegment.tsx"
import { MeterView, ToggleView } from "./KitControls.tsx"
import { BannerView, FactsView, HeaderView, HeadlineView } from "./KitPage.tsx"
import { CodeView, MarkdownView, ProseView, TableView } from "./KitProse.tsx"
import { ListingView } from "./ListingView.tsx"
import { MadeBarView } from "./MadeBar.tsx"
import { pageLanguage } from "./markdown.ts"
import { OpenedView } from "./OpenedView.tsx"
import { OutputView } from "./OutputView.tsx"
import { PagesView } from "./PagesView.tsx"
import { PanelChip } from "./PanelChip.tsx"
import { PickListView } from "./PicksView.tsx"
import { PopoverBlock } from "./PopoverBlock.tsx"
import { Problem } from "./Problem.tsx"
import { ProgressView } from "./ProgressView.tsx"
import { pageSpans } from "./pages.ts"
import { merged, type Placed } from "./places.ts"
import { isProseField } from "./prose.ts"
import { argued, requested } from "./requests.ts"
import { labelAt } from "./rowTime.ts"
import { SectionView } from "./SectionView.tsx"
import { StepsView } from "./StepsView.tsx"
import { StoredBlocks } from "./StoredBlocks.tsx"
import { foldedAfter } from "./section.ts"
import type { Chose } from "./settled.ts"
import { TabsView, tabId } from "./TabsView.tsx"
import { TreeView } from "./TreeView.tsx"
import { WebView } from "./WebView.tsx"

type Props = {
  connection: Connection
  stream: string
  pkg: string
  blocks: readonly Block[]
  className?: string
  onChoose?: Chose
}

export function KitBlocks({ connection, stream, pkg, blocks, className = "offered", onChoose = () => {} }: Props) {
  const [problem, setProblem] = useState<string>()
  const [pending, setPending] = useState<string>()
  const [narrowing, setNarrowing] = useState<Narrowing>(EVERYTHING)
  const language = useMemo(() => pageLanguage(blocks), [blocks])
  const filterAt = blocks.findIndex((block) => block._tag === "filter")
  const narrowed = (at: number) => filterAt >= 0 && at > filterAt
  const filtered = blocks.flatMap((block, at) => {
    if (!narrowed(at)) return []
    if (block._tag === "listing") return block.entries.map(ofEntry)
    if (block._tag === "board") return block.columns.flatMap(({ cards }) => cards.map(ofCard))
    return []
  })
  const act = async ({ label, request, payload, strm, confirm: question }: Action) => {
    if (question !== null) {
      const { title, detail } = questionParts(question)
      if (!(await confirmed(title, detail, actionName(label)))) return false
    }
    setProblem(undefined)
    setPending(label)
    return requested({ connection, stream: strm ?? stream }, request, payload).then((failed) => {
      setPending(undefined)
      setProblem(failed)
      return failed === undefined
    })
  }
  const submit = ({ request, payload }: Sent) => {
    setProblem(undefined)
    return requested({ connection, stream }, `${pkg}/${request}`, payload).then((failed) => {
      setProblem(failed)
      return failed === undefined
    })
  }
  const send = (sent: Sent) => {
    submit(sent)
  }
  const sentWith = ({ request, payload }: Sent, added: Record<string, unknown>) =>
    submit({ request, payload: argued(payload, JSON.stringify(added)) })
  const chooser = ({ sent }: Choice): Chose => (sent === null ? onChoose : (chosen) => sentWith(sent, { chosen }))
  const storedBefore = (at: number) => blocks.slice(0, at).filter((earlier) => earlier._tag === "stored").length
  const draw = (block: Block, at: number) => {
    const key = `${block._tag}:${at}`
    if (block._tag === "stored")
      return (
        <StoredBlocks
          key={`stored:${storedBefore(at)}`}
          connection={connection}
          stream={stream}
          pkg={pkg}
          stored={block}
        />
      )
    if (block._tag === "heading") return <h3 key={key}>{block.value}</h3>
    if (block._tag === "markdown") return <MarkdownView key={key} text={block.value} language={language} />
    if (block._tag === "code") return <CodeView key={key} code={block} />
    if (block._tag === "tabs") return <TabsView key={key} tabs={block} onChoose={chooser(block)} />
    if (block._tag === "table") return <TableView key={key} table={block} />
    if (block._tag === "output") return <OutputView key={key} output={block} />
    if (block._tag === "prose")
      return (
        <ProseView key={key} connection={connection} stream={stream} pkg={pkg} prose={block} onProblem={setProblem} />
      )
    if (block._tag === "diff") return <DiffView key={key} diff={block} />
    if (block._tag === "steps")
      return <StepsView key={key} connection={connection} stream={stream} pkg={pkg} steps={block} />
    if (block._tag === "toggle") return <ToggleView key={key} toggle={block} onSend={send} />
    if (block._tag === "picks")
      return (
        <PickListView
          key={key}
          id={`${stream}:${key}`}
          list={block}
          onSend={(values) => sentWith(block.sent, { values })}
        />
      )
    if (block._tag === "meter") return <MeterView key={key} meter={block} />
    if (block._tag === "graph") return <GraphView key={key} graph={block} onAct={act} />
    if (block._tag === "web")
      return (
        <div key={key} className="kit-web">
          <WebView connection={connection} stream={stream} pkg={pkg} page={block} block={key} />
        </div>
      )
    if (block._tag === "activity")
      return <ActivityView key={`${key}:${block.pkg}:${block.shows}`} connection={connection} activity={block} />
    if (block._tag === "terminal")
      return (
        <p key={key} className="hint">
          A terminal shows only as a panel of its own.
        </p>
      )
    if (block._tag === "editor")
      return <EditorBlock key={key} connection={connection} stream={stream} pkg={pkg} editor={block} />
    if (block._tag === "text")
      return (
        <p key={key} className="hint">
          {block.value}
        </p>
      )
    if (block._tag === "row") {
      return (
        <div key={key} className="offered-row">
          <span className={`dot ${block.tone ?? "idle"}`} aria-hidden="true" />
          <span className="grow">{labelAt(block.label, block.at)}</span>
          {block.detail && <span className="hint">{block.detail}</span>}
          {block.panel && <PanelChip connection={connection} panel={block.panel} onProblem={setProblem} />}
        </div>
      )
    }
    if (block._tag === "filter")
      return (
        <FilterBar
          key={key}
          filter={block}
          chips={counted(block, filtered, narrowing.text)}
          narrowing={narrowing}
          onNarrow={setNarrowing}
          onSend={act}
        />
      )
    if (block._tag === "listing")
      return (
        <ListingView
          key={key}
          connection={connection}
          stream={stream}
          pkg={pkg}
          listing={block}
          keep={narrowed(at) ? (entry) => kept(narrowing)(ofEntry(entry)) : undefined}
          onAct={act}
          onProblem={setProblem}
        />
      )
    if (block._tag === "board")
      return (
        <BoardView
          key={key}
          connection={connection}
          stream={stream}
          pkg={pkg}
          board={block}
          keep={narrowed(at) ? (card) => kept(narrowing)(ofCard(card)) : undefined}
          onAct={act}
          onProblem={setProblem}
        />
      )
    if (block._tag === "tree")
      return <TreeView key={key} connection={connection} stream={stream} pkg={pkg} tree={block} onAct={act} />
    if (block._tag === "fileTree")
      return <FileTreeView key={key} connection={connection} stream={stream} pkg={pkg} tree={block} />
    if (block._tag === "choice") return <ChoiceView key={key} choice={block} onChoose={chooser(block)} />
    if (block._tag === "form")
      return (
        <FormView
          key={key}
          draft={draftKey(stream, key, block)}
          form={block}
          pending={pending}
          onAct={act}
          answering={{ connection, stream }}
        />
      )
    if (block._tag === "menu")
      return (
        <span key={key} className="kit-menu">
          <ItemView connection={connection} stream={stream} pkg={pkg} item={block} onProblem={setProblem} />
        </span>
      )
    if (block._tag === "made")
      return (
        <MadeBarView
          key={key}
          connection={connection}
          made={block}
          pending={pending}
          onAct={act}
          onProblem={setProblem}
        />
      )
    if (block._tag === "popover")
      return <PopoverBlock key={key} connection={connection} stream={stream} pkg={pkg} popover={block} />
    if (block._tag === "image")
      return <ImageBlock key={key} connection={connection} stream={stream} pkg={pkg} image={block} />
    if (block._tag === "opened")
      return <OpenedView key={key} connection={connection} stream={stream} pkg={pkg} opened={block} />
    if (block._tag === "progress")
      return <ProgressView key={key} connection={connection} stream={stream} pkg={pkg} progress={block} />
    if (block._tag === "split" || block._tag === "pages") return null
    if (block._tag === "headline")
      return (
        <HeadlineView
          key={key}
          connection={connection}
          stream={stream}
          pkg={pkg}
          headline={block}
          pending={pending}
          onAct={act}
          onProblem={setProblem}
        />
      )
    if (block._tag === "card") return carded(block, at, [])
    if (block._tag === "section") return sectioned(block, at, [])
    if (block._tag === "bar") return <BarView key={key} bar={block} />
    if (block._tag === "checklist") return <ChecklistView key={key} checklist={block} />
    if (block._tag === "empty") return <EmptyView key={key} empty={block} pending={pending} onAct={act} />
    if (block._tag === "event") return <EventView key={key} event={block} />
    if (block._tag === "header")
      return (
        <HeaderView
          key={key}
          connection={connection}
          stream={stream}
          pkg={pkg}
          header={block}
          pending={pending}
          onAct={act}
          onProblem={setProblem}
        />
      )
    if (block._tag === "banner") return <BannerView key={key} banner={block} pending={pending} onAct={act} />
    if (block._tag === "facts")
      return besideOthers(block) ? (
        <div key={key} className="kit-facts-grid">
          <FactsView facts={block} stream={stream} block={key} pending={pending} onAct={act} />
        </div>
      ) : (
        <FactsView key={key} facts={block} stream={stream} block={key} pending={pending} onAct={act} />
      )
    if (block._tag === "primary") {
      const busy = pending === block.label
      return (
        <button
          key={key}
          type="button"
          className="btn sm primary"
          disabled={busy}
          aria-busy={busy}
          onClick={() => act(block)}
        >
          {busy ? BUSY : block.label}
        </button>
      )
    }
    if (block._tag === "back") {
      const busy = pending === block.label
      return (
        <button
          key={key}
          type="button"
          className="btn sm ghost"
          data-back
          disabled={busy}
          aria-busy={busy}
          onClick={() => act(block)}
        >
          ‹ {block.label}
        </button>
      )
    }
    if (block._tag === "ask") {
      const { request, payload, field, placeholder } = block.asked
      return (
        <AskButton
          key={key}
          label={block.label}
          placeholder={placeholder}
          busy={pending === block.label}
          lines={isProseField(field)}
          onSend={(text) =>
            act({ label: block.label, request, payload: merged(payload, field, text), strm: block.strm, confirm: null })
          }
        />
      )
    }
    const busy = pending === block.label
    return (
      <button key={key} type="button" className="btn sm" disabled={busy} aria-busy={busy} onClick={() => act(block)}>
        {busy ? BUSY : block.label}
      </button>
    )
  }
  const carded = (card: Card, at: number, held: readonly Block[]) => (
    <CardView key={`card:${at}`} card={card} pending={pending} onAct={act}>
      {drawn(held, at + 1)}
    </CardView>
  )
  const sectioned = (section: SectionHeading, at: number, held: readonly Block[]) => (
    <SectionView
      key={`section:${at}`}
      section={section}
      folded={section.folds !== null}
      pending={pending}
      onAct={act}
      onChoose={section.sort === null ? onChoose : chooser(section.sort)}
    >
      {drawn(held, at + 1)}
    </SectionView>
  )
  const drawn = (part: readonly Block[], from: number): ReactNode[] => {
    const out: ReactNode[] = []
    let cards: ReactNode[] = []
    let railed: ReactNode[] = []
    const laid = (at: number) => {
      if (cards.length > 0)
        out.push(
          <div key={`facts:${at}`} className="kit-facts-grid">
            {cards}
          </div>,
        )
      cards = []
    }
    const railLaid = (at: number) => {
      if (railed.length > 0)
        out.push(
          <div key={`rail:${at}`} className="kit-timeline">
            {railed}
          </div>,
        )
      railed = []
    }
    for (let index = 0; index < part.length; index++) {
      const block = part[index] as Block
      const at = from + index
      if (block._tag === "facts" && besideOthers(block)) {
        railLaid(at)
        cards.push(
          <FactsView
            key={`facts:${at}`}
            facts={block}
            stream={stream}
            block={`facts:${at}`}
            pending={pending}
            onAct={act}
          />,
        )
        continue
      }
      laid(at)
      const held = block._tag === "card" ? heldAfter(block, part, index) : 0
      const holding = part.slice(index + 1, index + 1 + held)
      if (onRail(block)) {
        railed.push(block._tag === "card" ? carded(block, at, holding) : draw(block, at))
        index += held
        continue
      }
      railLaid(at)
      const buttons = buttonRun(part, index)
      if (buttons > 1) {
        out.push(
          <div key={`buttons:${at}`} className="kit-buttons">
            {part.slice(index, index + buttons).map((each, offset) => draw(each, at + offset))}
          </div>,
        )
        index += buttons - 1
        continue
      }
      if (block._tag === "card") {
        out.push(carded(block, at, holding))
        index += held
        continue
      }
      if (block._tag === "section") {
        const folded = foldedAfter(block, part, index)
        out.push(sectioned(block, at, part.slice(index + 1, index + 1 + folded)))
        index += folded
        continue
      }
      if (block._tag === "pages") {
        const spans = pageSpans(block, part, index)
        const last = spans.at(-1)
        if (last !== undefined)
          out.push(
            <PagesView key={`pages:${at}:${block.start}`} pages={block} count={spans.length}>
              {(shown) => {
                const [first, end] = spans[shown] ?? last
                return drawn(part.slice(first, end), from + first)
              }}
            </PagesView>,
          )
        index = (last?.[1] ?? index + 1) - 1
        continue
      }
      out.push(draw(block, at))
    }
    laid(from + part.length)
    railLaid(from + part.length)
    return out
  }
  const column = (from: number, to: number) => {
    const part = blocks.slice(from, to)
    const tabsAt = part.findIndex((block) => block._tag === "tabs")
    const tabs = part[tabsAt]
    if (tabs?._tag !== "tabs") return drawn(part, from)
    return (
      <>
        {drawn(part.slice(0, tabsAt), from)}
        <TabsView tabs={tabs} onChoose={chooser(tabs)} />
        <div role="tabpanel" className="kit-tabpanel" aria-labelledby={tabId(tabs.label, tabs.chosen)}>
          {drawn(part.slice(tabsAt + 1), from + tabsAt + 1)}
        </div>
      </>
    )
  }
  const splitAt = blocks.findIndex((block) => block._tag === "split")
  const divider = blocks[splitAt]
  return (
    <div className={divider ? `${className} split` : className}>
      {divider?._tag === "split" ? (
        <div className="kit-split" data-chosen={divider.chosen}>
          <div className="split-list">{column(0, splitAt)}</div>
          <div className="split-detail">{column(splitAt + 1, blocks.length)}</div>
        </div>
      ) : (
        column(0, blocks.length)
      )}
      {problem && <Problem text={problem} />}
    </div>
  )
}

type PlacedProps = { connection: Connection; placed: Placed; args: string; className: string }

export function PlacedBlocks({ connection, placed, args, className }: PlacedProps) {
  const watched = useHeld(useAtomValue(sectionContentAtom(placed.stream, `${placed.pkg}/${placed.query}`, args)))
  const shown = useAtomValue(shownWhileAtom(placed.pkg))(placed.shownWhile)
  if (!shown || watched === undefined || !("value" in watched) || watched.value.length === 0) return null
  return (
    <KitBlocks
      connection={connection}
      stream={placed.stream}
      pkg={placed.pkg}
      blocks={watched.value}
      className={className}
    />
  )
}
