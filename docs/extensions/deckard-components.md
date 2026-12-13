# Building a component like Control, Memory, or Agenda

The Deckard extensions each do one job for you and your agents, and each lives in its own repository: [Control](https://github.com/dgoings/mozaic-control), [Workbook board](https://github.com/dgoings/mozaic-workbook-board), [Todo](https://github.com/dgoings/mozaic-todo), [Memory](https://github.com/dgoings/mozaic-memory), [Agenda](https://github.com/dgoings/mozaic-agenda), [Schedules](https://github.com/dgoings/mozaic-schedules), and [Workflows](https://github.com/dgoings/mozaic-workflows). They follow the same few patterns, and so can the next one you add. This page walks through the patterns with those extensions as the examples. Read the code beside it; every name here is one you can open. You add any of them with `mozaic ext add` and its link, and [deckard.mozaic.dgoings.com](https://deckard.mozaic.dgoings.com) lists them all.

The [guide](README.md) and [reference](reference.md) say what an extension is made of. This page is about the choices a component like these makes.

## One job per extension

Each component is its own extension, with a `mozaic.toml`, a `wit/<name>.wit`, an `ABOUT.md`, a `src/` and a `tests/` folder: in `extensions/<name>/` for one that ships with Mozaic, and at the top of its repository for one you add, as these are. One job each means a crash, a fuel limit, or a changed record in one doesn't take the others down, and you can switch one off alone. Before you add one, check `mozaic ext list`: if an extension already does the job, change it with Customize… or add a setting instead.

A component that is only a look is smaller still. [deckard-theme](https://github.com/dgoings/mozaic-deckard-theme) is a `mozaic.toml` with a `[[theme]]` table and a short WIT file, no code. See the `theme` template to ship a look the same way.

## Show another extension's data

Control shows what needs you and every agent session in one app, though it owns neither: attention keeps the signals and agent keeps the sessions. It follows three rules you can copy.

**Read with queries, don't copy the facts.** Control's `reacts` interface (shortened here) names the facts it listens to, and its `world optional` imports the other extensions, so it still loads when one isn't installed:

```wit
interface reacts {
  use mozaic:agent/facts@0.14.0.{session-live, session-down, turn-finished, permission-asked};
  use mozaic:attention/facts@0.1.0.{signal-raised, signal-cleared};
  use mozaic:catalog/facts@0.7.0.{extensions-loaded};
}
```

**Gather, then record only what changed.** Each of those facts only starts a one-second timer; when it wakes, `src/gather.rs` asks attention's `Signals` and agent's `Sessions` queries, builds one `control-seen` record, and records it only when it differs from the last one:

```rust
if last.as_ref() != Some(seen)
    && let Err(reason) = mozaic_reactor::emit(PACKAGE, seen, None)
```

Ten facts in a second start one timer, and an idle machine records nothing. The record holds a signal's title, which attention already keeps, and never what an agent was asked or said. The `control-seen` doc comment in `wit/control.wit` says so, and yours should say what is kept and what isn't.

**Show a button only when its request is installed.** Control's `actions-known` fact says which of agent's `stop-session`, `resume-wanted`, `end-session` and ds9's `move-sandbox` the installed extensions offer, read from catalog's `extensions-loaded`. The app draws Stop, Resume, End, and Move to the cloud only for those.

### Draw once, record a pointer

When a page is big, don't put its blocks in a fact. Draw them to the content store and record the hash. [Memory](https://github.com/dgoings/mozaic-memory/blob/main/src/reactor.rs), [Agenda](https://github.com/dgoings/mozaic-agenda/blob/main/src/drawing.rs), and [Workbook board](https://github.com/dgoings/mozaic-workbook-board/blob/main/src/reactor.rs) do it, as Sketch does:

```rust
let bytes = serde_json::to_vec(&blocks).map_err(|error| error.to_string())?;
let kept = mozaic_reactor::content::put(draw::KIND, &bytes)?;
if now.drawn.as_deref() == Some(kept.hash.as_str()) {
    return Ok(());
}
mozaic_reactor::emit(PACKAGE, &MemoriesDrawn { blocks: kept }, None)
```

The same blocks hash the same, so a redraw that changed nothing records nothing. The fact (`memories-drawn`, `agenda-drawn`, `board-drawn`) holds a `content-ref` from `mozaic:common/types`, and a query (`panel`) answers the blocks for the section. Name the kind in a `[[swept-content]]` table, as Memory does with `memory-list`, so Mozaic may clear old pages. Keep text that should stay private out of the blocks: Memory's list holds titles and tags, never a memory's text.

A fact other extensions may react to should say only what changed. Workbook board's `task-moved` carries a task's id and its status before and after, and no title or description.

## Tools your agent can call

A `[[tool]]` table makes a request or query a tool Claude can call. Where the tool is asked depends on `stream`:

- Left out, the tool is asked on the calling agent's terminal. [Memory](https://github.com/dgoings/mozaic-memory/blob/main/mozaic.toml) and Agenda's `day` and `set-day` work this way, so they know which terminal and repository called. Memory's `recall` uses that to answer only general memories and those of the caller's own repository.
- With `stream = "deckard:todo"`, it is asked on your extension's stream. [Todo](https://github.com/dgoings/mozaic-todo/blob/main/mozaic.toml) and [Schedules](https://github.com/dgoings/mozaic-schedules/blob/main/mozaic.toml) do this, since their state isn't per terminal.

`reads = true` marks a request that only looks, so Claude calls it without asking, like a query:

```toml
[[tool]]
function = "recall"
reads = true

[[tool]]
function = "remember"
```

`recall` and `memories` read; `remember`, `revise`, and `forget` change files, so they don't say `reads` and Claude asks first. Mark only what really only looks. List the queries and requests no agent needs (the ones that draw your window) in `not-tools`; `mozaic lint` asks that every query and request be a tool, in another table, or in that list.

A tool's doc comment is what Claude reads about it, so write it for Claude: what it takes, its limits, what it answers. Memory's `recall` says it answers at most 10 memories and 8 KB of text, and `remember` says its text is Markdown of at most 64 KB. Put limits like these in the code too, not only in the comment.

## What stays out of facts, settings, and logs

**A request's payload is kept in Mozaic's event log.** Text you pass to a request is logged in full on its stream and stays there, even when your extension never records it as a fact. An agent calling Memory's `remember` or `revise`, or Agenda's `set-day`, leaves that text in the log, and forgetting a memory later doesn't remove it. Memory's WIT and `ABOUT.md` say so, and a component that takes private text should too. Replies are kept too, which is why Memory's `recall` documents that what it answers is also in the log. If something must not be logged, don't make it the argument of a request.

**Keep secrets out of settings.** Settings are readable by every extension and agent. Agenda reads calendar files you name in `ics-files` as full paths, and refuses a web address there, because a calendar's address is a secret. Its doc comment on the setting says why. Agenda also never holds a calendar token: your agent reads your calendar with its own tools and sets the day through the `set-day` tool.

**Record references, not content.** Control's fact has titles and never what an agent said; Memory's drawn blocks have titles and tags; Workbook board's `board-drawn` holds task ids and statuses with titles left out. When a fact has to carry a lot, put it in the content store, as above, never inline.

**A sandboxed agent asks you.** Claude can run in a DS9 sandbox with the [ds9](https://github.com/dgoings/mozaic-ds9) extension, away from your Mac. Mozaic lends it only some tools over the sandbox's link, and its carrier decides each call:

- Tools that change settings or presets are never offered.
- The tools in ds9's `reads-without-asking` setting, `catalog_installed` and `catalog_about` by default, run without asking. Memory, Todo, and Agenda tools can never be added to that list, whatever the setting says.
- Every other read-only tool asks you first, and you may choose to remember your answer for that tool.
- Tools that act are offered only when you turn on `offer-acts` (off by default), and each asks you.
- A call that names another terminal or panel than the sandbox's own always asks.

So when you give a tool `reads = true`, a sandboxed agent still asks before it uses it. Write your tools knowing that.

## Getting an agent to do work

A component sometimes needs an agent to think. The shape, from [`workflows/src/prompting.rs`](https://github.com/dgoings/mozaic-workflows/blob/main/src/prompting.rs) and [`todo/src/asking.rs`](https://github.com/dgoings/mozaic-todo/blob/main/src/asking.rs):

1. Find a terminal for the folder, or open a workspace that has one, using workspace's `list-panels` and `open-template`. Wait for it with a bounded number of tries (40 tries 250 ms apart in both).
2. If a provider is named, ask agent's `choose-provider` on that terminal.
3. Ask `agent-wanted` with the folder, so a session starts.
4. Ask `prompt` with your text and the folder. It answers `queued` when a turn is already running.
5. Read the answer. Workflows' prompt step waits for agent's `turn-finished`, with a timeout from the `prompt-timeout-minutes` setting, then reads what the agent said and keeps the last reply cut to 4,096 characters. Todo's Rank doesn't wait: its prompt tells the agent to call Todo's own `rank` and `digest` tools, and the tool calls are the answer.

Todo's Rank is the small one to copy: the prompt is a constant, it names the tools to call and says to change nothing else, and the result arrives as a request you control and can check. Workflows' step is the one to copy when you need the text back.

Unattended work has a ceiling. A workflow started by a schedule or a fact may run at most 6 agent steps an hour, and one at a time per terminal; when another workflow is already waiting on that terminal's agent, the step says so and stops.

## Start your extension's work from a fact

Workflows runs steps when a schedule fires or a fact is heard. It reacts only to a fixed list, in `src/triggers.rs` (`CURATED`) and in `interface reacts` of `wit/workflows.wit`: schedules' `schedule-fired`, agent's `turn-finished`, terminal's `block-finished`, git's `branch-changed`, attention's `signal-raised`, todo's `todo-added` and `todo-done`, and workbook-board's `task-moved`. Each entry names the fields a workflow's conditions may read.

To make your fact a trigger, add a `Curated` entry with the package, the fact, and its fields, and name the fact in `reacts`. Pick fields that are ids, counts, and statuses; list a field under `text` only when it must hold someone's words, since text from facts is untrusted. Keep your fact small and free of content, as above.

What a triggered workflow may do is limited, because nobody is watching:

- A workflow started by a schedule or a fact, or by another workflow, may send only the requests on workflows' allow list: `deckard:todo/add`, `mozaic:attention/raise`, `mozaic:file/append`, `deckard:memory/remember`, and `deckard:workflows/run-now`. The save is refused with the step named otherwise. Only Run now, by you, may send anything else.
- An unattended `file/append` must name a full path, with `{{now}}` the only placeholder in it and no part starting with a dot, so it can't reach `~/.zshrc` or `.git`. An unattended `memory/remember` can't hold `{{fact.<path>}}`, so words someone else wrote aren't stored for agents to read later.
- One workflow runs at a time and up to 3 more wait; the rest are skipped. A workflow started more than 6 times in a minute is paused until you resume it, and triggered starts are limited to 20 a minute across all workflows, refused once loudly.

If your component exposes a request that acts on your behalf, don't add it to the allow list lightly; it is the list that keeps a stray fact from running something.

## Bounded work, and a stop for everything

A reactor gets a fuel budget for each message it handles, and one that runs out crashes and restarts. Keep each message's work bounded: never read whole histories in a handler, cap lists and text, and cut what you store. The `limits.rs` in Todo, Agenda, and Workflows each name their caps (for example Workflows keeps at most 50 workflows, 5 steps each, and 20 runs).

Every timer, watch, and process needs a stop:

- **One timer, with a generation.** Schedules' `src/timer.rs` keeps a `Gate` with a generation number. Arming sets a wake time and bumps the generation; a timer that wakes with an old generation does nothing; `disarm` bumps it too. It keeps one timer for the earliest wake it needs, never one per schedule, and an arm that wakes later than the planned one starts nothing. Control's `gather.rs` does the same, with `hear` ignoring a fact while a timer is already waiting.
- **Disarm when idle.** Agenda arms only while there is a next event or a later day to wake for (`day::wanted`), and `disarm`s otherwise.
- **Stop what you start.** End a `Watch` or `FolderWatch` with `stop`. A `Process` runs in a process group of its own, so your reactor reloading, crashing, or stopping ends it too. Don't leave one running that nothing will end.
- **Missed work is bounded.** Schedules records a run missed while Mozaic was closed once, marked late, only if it was due in the last 12 hours.

Test the gate, not the clock: the unit tests in `timer.rs` and `gather.rs` check that many hearings start one timer and only the latest may wake.

## Tests

Keep what a component decides in plain functions and test those. Two kinds of tests come with each extension:

- **Folds**, with `mozaic_fold::folded!`. Control's `src/folds.rs`:

  ```rust
  fn folded() -> Folded<Control> {
      mozaic_fold::folded!(Control, crate::mozaic_control)
  }
  ```

  Fold JSON facts into it and read the queries back. `mozaic lint` asks fold tests to use `folded!`.
- **Rig tests**, in `tests/<name>.rs`, which load the built extension and log facts to it. They are marked so the normal test run skips them until the extension is built:

  ```rust
  #[test]
  #[ignore = "loads the built control extension, which the real tier builds"]
  fn a_raised_signal_shows_under_needs_you_with_its_answers_and_an_unchanged_list_records_nothing() {
  ```

  Use `rig.log(...)` to feed a fact and `rig.wait_for` to wait for what you record. Control's second assertion, that logging the same signal again records nothing, is the test for "record only on change". Test the limits too: what a request refuses, what a list is cut to.

Run them with `scripts/loop <extension> --test <filter> --ignored` while you work, and click Test on the extension's page or run `mozaic test <folder>` for all of them.

## Describe it

Give the extension an `ABOUT.md` beside its `mozaic.toml`: two to four plain sentences on what it does for you, and any pictures in a `screenshots/` folder ([how](reference.md#its-description-and-pictures)). Control's says what shows under Needs you and Threads. Say in it what is kept in the event log, as Memory's and Agenda's do; someone deciding whether to install it will want to know.

## A short checklist

- Does an extension already own the job? Use it, or add a setting.
- Does each fact hold only what you could show a stranger, and is it recorded only on change?
- Is every request argument something you are happy to find in the log?
- Is a secret anywhere in a setting? Move it out.
- Does every tool have `reads = true` only if it really only looks, and a doc comment Claude can use?
- Does each timer, watch, and process have a stop, and each message bounded work?
- If your fact is a trigger, are its fields ids and statuses?
- Are there folds tests, Rig tests with the `#[ignore = "loads the built <name> extension, which the real tier builds"]` line, and an `ABOUT.md`?
