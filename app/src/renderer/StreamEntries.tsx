import { useAtomSet, useAtomValue } from "@effect/atom-react"
import { toJson } from "@mozaic/wit-json"
import { Schema } from "effect"
import { type ReactNode, useContext, useEffect, useEffectEvent, useRef, useState } from "react"
import type { Density } from "../generated/mozaic_terminal.ts"
import { Entry, type StreamDivider, type StreamEntry, type StreamItem, type Tone } from "../generated/mozaic_ui.ts"
import {
  aboutAtom,
  PAGE_OF_ENTRIES,
  paletteAtom,
  searchAtom,
  searchHitsAtom,
  streamItemsAtom,
  streamMenusAtom,
  streamSourcesAtom,
} from "./atoms.ts"
import { type Choice, ChoiceMenu } from "./ChoiceMenu.tsx"
import { away, type Chapter, chaptered, clockOf, summaryOf, titleOf } from "./chapters.ts"
import type { Connection } from "./connection.ts"
import { useDensity } from "./density.ts"
import { useDescribes } from "./described.ts"
import { useEntries } from "./entries.ts"
import { useHeld } from "./held.ts"
import { KitBlocks } from "./KitBlocks.tsx"
import { duration, placed, runStyle, stamped, tilde } from "./output.ts"
import { Problem } from "./Problem.tsx"
import { answered } from "./requests.ts"
import { useSelectionMenu } from "./Selections.tsx"
import { StopButton } from "./StopButton.tsx"
import { searched } from "./search.ts"
import { bareSelection, entrySelection } from "./selections.ts"
import { countdownChip, type FromSource, fromSource, merged, type Source, signClass, spokenChip } from "./stream.ts"
import { EntryThreads } from "./Threads.tsx"
import { TerminalTuned } from "./terminalTuning.ts"
import { inEditable } from "./textMenu.ts"
import { entrySubject } from "./threads.ts"

const COPIED_FOR = 1500
const AT_BOTTOM = 4
const NEAR_TOP = "400px"
const home = new URLSearchParams(location.search).get("home") ?? ""
const decodeEntries = Schema.decodeUnknownSync(Schema.Array(Entry))

type Watched = { readonly items: readonly StreamItem[]; readonly unanswered: string | null }

const toneClass = (tone: Tone) => (tone === "idle" || tone === "info" ? "muted" : tone)

function ToneChip({ chip, tone, counting }: { chip: string; tone: Tone; counting?: boolean }) {
  const spoken = spokenChip(chip, tone)
  return (
    <span className={`chip ${toneClass(tone)}`} data-counting={counting || undefined}>
      <span aria-hidden={spoken !== null || undefined}>{chip}</span>
      {spoken !== null && <span className="sr-only">{spoken}</span>}
    </span>
  )
}

type WatchProps = {
  stream: string
  query: string
  count: number
  onItems: (watched: Watched) => void
}

function SourceWatch({ stream, query, count, onItems }: WatchProps) {
  const watched = useHeld(useAtomValue(streamItemsAtom(query, stream, toJson({ count }))))
  const reported = useEffectEvent(onItems)
  useEffect(() => {
    if (watched === undefined) return
    reported(
      "value" in watched ? { items: watched.value, unanswered: null } : { items: [], unanswered: watched.unanswered },
    )
  }, [watched])
  return null
}

type EntriesProps = { stream: string; pkg: string; connection: Connection }

export function StreamEntries({ stream, pkg, connection }: EntriesProps) {
  const [count, setCount] = useState(PAGE_OF_ENTRIES)
  const [watched, setWatched] = useState<ReadonlyMap<string, Watched>>(new Map())
  const { keepOpen, chapters } = useContext(TerminalTuned)
  const query = useAtomValue(searchAtom(stream))
  const setHits = useAtomSet(searchHitsAtom(stream))
  const density = useDensity(stream)
  const sources = useAtomValue(streamSourcesAtom)
  const here = useAtomValue(aboutAtom).get(stream)?.cwd ?? null
  const [chosen, setChosen] = useState<ReadonlyMap<string, boolean>>(new Map())
  const [chosenChapters, setChosenChapters] = useState<ReadonlyMap<string, boolean>>(new Map())
  const top = useRef<HTMLDivElement>(null)

  const watching = sources.map(({ pkg, value }) => ({ pkg, value, key: `${pkg}/${value.query}` }))
  const fromSources: Source<FromSource>[] = watching.map(({ pkg, value, key }) => {
    const items = watched.get(key)?.items ?? []
    return {
      items: fromSource(pkg, value, items),
      full: items.filter((item) => item._tag === "entry").length >= count,
    }
  })
  const full = fromSources.some((source) => source.full)
  const rows = merged(fromSources)
  const problems = [...watched.values()].flatMap((each) => (each.unanswered === null ? [] : [each.unanswered]))

  const onNearTop = useEffectEvent(() => {
    if (full) setCount(count + PAGE_OF_ENTRIES)
  })

  const onScrolled = useEffectEvent((scroller: Element) => {
    if (scroller.scrollTop <= -AT_BOTTOM) return
    if (count > PAGE_OF_ENTRIES) setCount(PAGE_OF_ENTRIES)
  })

  useEffect(() => {
    const sentinel = top.current
    const scroller = sentinel?.closest(".stream")
    if (!sentinel || !scroller) return
    const observer = new IntersectionObserver(([entry]) => entry?.isIntersecting && onNearTop(), {
      root: scroller,
      rootMargin: `${NEAR_TOP} 0px 0px 0px`,
    })
    const onScroll = () => onScrolled(scroller)
    observer.observe(sentinel)
    scroller.addEventListener("scroll", onScroll)
    return () => {
      observer.disconnect()
      scroller.removeEventListener("scroll", onScroll)
    }
  }, [])

  const items = rows.flatMap((row) => (row._tag === "item" ? [row.item] : []))
  const lastRan = (items.findLast((item) => item.shown.pkg === pkg) ?? items.at(-1))?.shown
  useDescribes(stream, () =>
    lastRan === undefined
      ? bareSelection(stream, pkg)
      : entrySelection(stream, lastRan.pkg, lastRan.entry.id, lastRan.entry.title),
  )
  const opened = new Set(
    items
      .filter((item) => item.shown.entry.body.length > 0)
      .slice(keepOpen === 0 ? items.length : -keepOpen)
      .map((item) => item.key),
  )
  const hitOf = ({ entry }: FromSource) => searched(query, [entry.title, entry.folder ?? ""])
  const hits = items.filter((item) => hitOf(item.shown) === true).length

  const total = items.length
  useEffect(() => setHits({ found: hits, of: total }), [hits, total, setHits])

  const viewOf = (key: string, shown: FromSource) => {
    const hit = hitOf(shown)
    const marked = (view: ReactNode) => (
      <div key={key} className={hit === false ? "search-dim" : undefined} data-hit-of={hit ? stream : undefined}>
        {view}
      </div>
    )
    const { opens } = shown.entry
    const open = density === "raw" || opens === "held" || (chosen.get(key) ?? (opens === "atFirst" || opened.has(key)))
    const onToggle = () => setChosen(new Map(chosen).set(key, !open))
    return marked(
      <EntryView
        connection={connection}
        stream={stream}
        pkg={shown.pkg}
        entry={shown.entry}
        open={open}
        density={density}
        here={here}
        onToggle={onToggle}
      />,
    )
  }

  const dividerOf = (key: string, { label, tone, hover }: StreamDivider, at: number) => (
    <p key={key} className={tone === null ? "divider" : `divider tone-${tone}`} title={hover ?? undefined}>
      {label} · {stamped(at, new Date())}
    </p>
  )

  const grouped = density === "detailed" && chapters.show ? chaptered(rows, chapters.breakAfter * 1000, home) : null
  const latest = grouped?.findLast((group) => group._tag === "chapter")?.key
  const views =
    grouped === null
      ? rows.map((row) =>
          row._tag === "divider" ? dividerOf(row.key, row.divider, row.at) : viewOf(row.item.key, row.item.shown),
        )
      : grouped.map((group) => {
          if (group._tag === "divider") return dividerOf(group.key, group.divider, group.at)
          const groupHits = group.items.map((item) => hitOf(item.shown))
          if (groupHits.every((hit) => hit === false)) return null
          const open =
            groupHits.some((hit) => hit === true) ||
            (chosenChapters.get(group.key) ?? (chapters.open === "all" || group.key === latest))
          return (
            <ChapterView
              key={`chapter-${group.key}`}
              chapter={group}
              open={open}
              onToggle={() => setChosenChapters(new Map(chosenChapters).set(group.key, !open))}
            >
              {group.items.map((item) => viewOf(item.key, item.shown))}
            </ChapterView>
          )
        })

  return (
    <section className={`blocks dens-${density}`} aria-label="What happened in this terminal">
      {watching.map(({ key }) => (
        <SourceWatch
          key={key}
          stream={stream}
          query={key}
          count={count}
          onItems={(next) => setWatched((now) => new Map(now).set(key, next))}
        />
      ))}
      <div ref={top} className="sentinel" />
      {problems.map((problem) => (
        <Problem key={problem} text={`Part of this stream is unavailable: ${problem}`} />
      ))}
      {views}
    </section>
  )
}

type ChapterProps = { chapter: Chapter<FromSource>; open: boolean; onToggle: () => void; children: ReactNode }

function ChapterView({ chapter, open, onToggle, children }: ChapterProps) {
  const title = titleOf(chapter)
  return (
    <>
      {chapter.gap !== null && <p className="divider">stepped away · {away(chapter.gap)}</p>}
      <section className={`chapter${open ? " open" : ""}`} aria-label={title}>
        <button
          type="button"
          className="chapter-h"
          aria-expanded={open}
          title={chapter.folder === null ? undefined : tilde(chapter.folder, home)}
          onClick={onToggle}
        >
          <span className="chapter-caret" aria-hidden="true" />
          <b className="chapter-title">{title}</b>
          <span className="chapter-sum">{summaryOf(chapter, clockOf)}</span>
        </button>
        {open && <div className="chapter-b">{children}</div>}
      </section>
    </>
  )
}

type EntryProps = {
  connection: Connection
  stream: string
  pkg: string
  entry: StreamEntry
  open: boolean
  density: Density
  here: string | null
  onToggle: () => void
}

const TICK_MS = 1000
const COUNTDOWN_TICK_MS = 250

const useElapsed = (startedAt: number, running: boolean) => {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    if (!running) return
    const ticking = setInterval(() => setNow(Date.now()), TICK_MS)
    return () => clearInterval(ticking)
  }, [running])
  return Math.max(0, now - startedAt)
}

const useNow = (ticking: boolean) => {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    if (!ticking) return
    setNow(Date.now())
    const timer = setInterval(() => setNow(Date.now()), COUNTDOWN_TICK_MS)
    return () => clearInterval(timer)
  }, [ticking])
  return now
}

const selectedWithin = (holder: Element) => {
  const selected = getSelection()
  return selected !== null && !selected.isCollapsed && holder.contains(selected.anchorNode)
}

function EntryView({ connection, stream, pkg, entry, open, density, here, onToggle }: EntryProps) {
  const palette = useAtomValue(paletteAtom)
  const [problem, setProblem] = useState<string>()
  const [menuAt, setMenuAt] = useState<Point>()
  const { run } = useEntries({ connection, stream, pkg, onProblem: setProblem, onAsk: () => {} })
  const empty = entry.body.length === 0
  const signed = entry.sign !== null
  const folder = entry.folder === null ? null : tilde(entry.folder, home)
  const elapsed = useElapsed(Number(entry.startedAt), entry.durationMs === null)
  const countsTo = entry.countsTo === null ? null : Number(entry.countsTo)
  const now = useNow(countsTo !== null)
  const chip = countsTo === null ? entry.chip : countdownChip(countsTo, now)
  const took = entry.note ?? duration(entry.durationMs === null ? elapsed : Number(entry.durationMs))
  const title = signed ? (
    <span className="prompt">{entry.title}</span>
  ) : (
    <code className="command">
      {entry.styledTitle === null
        ? entry.title
        : placed(entry.styledTitle).map((part) => (
            <span key={part.column} style={runStyle(palette, part)}>
              {part.text}
            </span>
          ))}
    </code>
  )
  const shape = empty ? " empty" : open ? "" : " collapsed"
  const holder = useRef<HTMLElement>(null)
  const threadKey = entrySubject(pkg, stream, entry.id)
  return (
    <>
      <article
        className={`block ${toneClass(entry.tone)}${signed ? " signed" : ""}${shape}`}
        data-about={pkg}
        data-thread={threadKey}
        ref={holder}
        onContextMenu={(event) => {
          if (event.defaultPrevented || inEditable(event.target) || selectedWithin(event.currentTarget)) return
          event.preventDefault()
          setMenuAt({ x: event.clientX, y: event.clientY })
        }}
      >
        <div className="block-header">
          <span className="caret" aria-hidden="true" />
          <span className="heading">
            <span className="command-line">
              {density === "raw" && folder !== null && <span className="raw-prefix">{folder} ❯</span>}
              {signed && <span className={signClass(entry.sign)}>{entry.sign}</span>}
              {empty ? (
                title
              ) : (
                <button
                  type="button"
                  className="block-toggle"
                  aria-expanded={open}
                  onMouseDown={(event) => event.preventDefault()}
                  onClick={onToggle}
                >
                  {title}
                </button>
              )}
              <CopyTitle title={entry.title} />
            </span>
            {density !== "raw" && (
              <span className="meta">
                {folder !== null && (density === "detailed" || entry.folder !== here) && `${folder} · `}
                {took}
                {entry.about.map((said) => (
                  <span key={said} className="context-note">
                    {" "}
                    · {said}
                  </span>
                ))}
              </span>
            )}
          </span>
          {entry.stop && (
            <StopButton
              connection={connection}
              stream={stream}
              request={`${pkg}/${entry.stop.request}`}
              payload={entry.stop.payload}
            />
          )}
          {entry.buttons.map((button) => (
            <button key={button.label} type="button" className="btn sm" onClick={() => run(button)}>
              {button.label}
            </button>
          ))}
          <EntryMenu
            connection={connection}
            stream={stream}
            pkg={pkg}
            entry={entry}
            at={menuAt}
            onOpen={setMenuAt}
            onClose={() => setMenuAt(undefined)}
            onProblem={setProblem}
          />
          <ToneChip chip={chip} tone={entry.tone} counting={countsTo !== null} />
        </div>
        {problem && <Problem text={problem} />}
        {open && !empty && (
          <KitBlocks connection={connection} stream={stream} pkg={pkg} blocks={entry.body} className="entry-body" />
        )}
      </article>
      {open && !empty && <EntryThreads panel={stream} subject={threadKey} holder={holder} />}
    </>
  )
}

type Point = { readonly x: number; readonly y: number }

type MenuProps = {
  connection: Connection
  stream: string
  pkg: string
  entry: StreamEntry
  at: Point | undefined
  onOpen: (at: Point) => void
  onClose: () => void
  onProblem: (problem: string) => void
}

type Added = { readonly pkg: string; readonly entries: readonly Entry[] }

function EntryMenu({ connection, stream, pkg, entry, at, onOpen, onClose, onProblem }: MenuProps) {
  const [added, setAdded] = useState<readonly Added[]>([])
  const menus = useAtomValue(streamMenusAtom).filter(({ value }) => value.source === pkg)
  const { run, runAs } = useEntries({ connection, stream, pkg, onProblem, onAsk: () => {} })
  const actionsFor = useSelectionMenu(connection)

  const fetched = useEffectEvent(() => {
    setAdded([])
    Promise.all(
      menus.map(({ pkg: from, value }) =>
        answered({ connection, stream }, `${from}/${value.request}`, toJson({ id: entry.id })).then(
          (entries): Added => ({ pkg: from, entries: decodeEntries(entries) }),
        ),
      ),
    ).then(setAdded, (error: unknown) => onProblem(error instanceof Error ? error.message : String(error)))
  })

  const opening = at !== undefined
  useEffect(() => {
    if (opening) fetched()
  }, [opening])

  const choices: readonly Choice[] = [
    ...entry.menu.map((choice) => ({ label: choice.label, run: () => run(choice) })),
    ...added.flatMap(({ pkg: from, entries }) =>
      entries.map((choice) => ({ label: choice.label, run: () => runAs(from, choice) })),
    ),
    ...(at === undefined ? [] : actionsFor(entrySelection(stream, pkg, entry.id, entry.title), at)),
  ]

  return (
    <>
      <button
        type="button"
        className="btn sm ghost block-menu"
        aria-label={`Actions for ${entry.title}`}
        aria-haspopup="menu"
        aria-expanded={opening}
        onMouseDown={(event) => event.preventDefault()}
        onClick={(event) => {
          const box = event.currentTarget.getBoundingClientRect()
          onOpen({ x: box.left, y: box.bottom + 4 })
        }}
      >
        ⋮
      </button>
      {at && choices.length > 0 && (
        <ChoiceMenu at={at} label={`Actions for ${entry.title}`} choices={choices} onClose={onClose} />
      )}
    </>
  )
}

function CopyTitle({ title }: { title: string }) {
  const [copied, setCopied] = useState(false)

  useEffect(() => {
    if (!copied) return
    const timer = setTimeout(() => setCopied(false), COPIED_FOR)
    return () => clearTimeout(timer)
  }, [copied])

  return (
    <button
      type="button"
      className="copy"
      aria-label={copied ? "Copied" : "Copy"}
      data-copied={copied || undefined}
      onMouseDown={(event) => event.preventDefault()}
      onClick={() => navigator.clipboard.writeText(title).then(() => setCopied(true))}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        {copied ? (
          <path d="M3 8.5l3 3 7-7" />
        ) : (
          <>
            <rect x="5.5" y="5.5" width="8" height="8" rx="1.5" />
            <path d="M10.5 5.5V4A1.5 1.5 0 0 0 9 2.5H4A1.5 1.5 0 0 0 2.5 4v5A1.5 1.5 0 0 0 4 10.5h1.5" />
          </>
        )}
      </svg>
    </button>
  )
}
