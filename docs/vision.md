# Vision

## What Mozaic is

Mozaic is a highly extendable agentic development environment for macOS. It's an extensible tool host whose product is the extension model, with the emphasis on visualizations and on prototyping and sharing new tools quickly. It connects new tools with existing ones, and any part of it can be changed or rebuilt. Everything beyond holding windows and running shells is an extension, the canvas, the terminal stream, and the agent UI included.

It's for tinkerers and extension authors: people who want to see what a tool does, change it, and build their own. Most of them will work by prompting their agent, including asking it to make and change extensions for them, so every extension is also a tool the agent can use. Claude Code is the only supported agent for now; the docs say "agent" wherever they can.

The problem it solves: with agents, every developer builds their own tools, and those tools rarely connect to each other's. Each lives in its own script, window, or repository and works only for the person who made it. Mozaic's goal is to connect the work developers are already doing, not to replace it. It started as a way out of cmux (below), but cmux and VS Code no longer frame what it is.

> Mozaic gives people the power to connect new tools with existing tools. Extremely user friendly, intensely tunable. Opinions live in extensions, not the core. The main workflow: look at the existing extensions and what they do, understand how to change them, and build your own.

## How Mozaic gets better

Tuning your own copy is how changes reach everyone. Personal tuning and upstream contributions aren't two paths; the first is the way to the second.

- **Tune first.** You change your copy of an extension (Change it with your agent…), usually with Claude.
- **Offer once it proves itself.** After you've kept a change a while, Mozaic quietly offers to send it upstream. Nothing interrupts while you're still tinkering.
- **Preferences become settings.** A change that's only a preference, such as a color, a default, or a layout, goes upstream as a setting with the default unchanged, and your copy shrinks to your setting's value.
- **The maintainer sorts.** What's a fix, what's a setting, and what's only yours is decided at review.

## Core and store extensions

- **Core extensions** ship in Mozaic's repository.
- **Store extensions** live in their authors' own repositories. For now the store is a list of GitHub links in Mozaic's repository, and `mozaic ext add <url>` installs one.

## Principles

1. The terminal is a guest, not the host.
2. Type less. Anything that deserves a button, a form, or a click gets one.
3. The core is thin and opinionated. Opinions that might change live in extensions.
4. Tell things apart at a glance, without reading. Too much information is the same as none.
5. Tunable, not compromised. My way is the default, and others get theirs through settings and extensions, never by watering mine down.
6. Build on what's there. Mozaic is a thin shell that connects functionality, and new functionality goes on top of the extension that already owns that job, where everyone gets it, rather than into a new tool that only works for its author. Settings are how each person tunes it to their liking (D138).

## Where it started

Mozaic began as a macOS app to replace cmux for my daily work, built around my own opinions and extensible enough to replace large chunks of how it operates.

cmux works, but it confines. Custom sidebars are sandboxed with no filesystem, network, timers, or processes, so ccx ended up as a 34-column TUI in the Dock that reaches cmux only by shelling out to its CLI. ccx has to work around:

- silent API traps
- no stable surface handles (it plants markers in `initial_command`)
- tty-based process attribution
- no repo or live-cwd tracking (lsof + git, about 200ms per refresh)
- a sessions list that is a history, not a census
- a single shared progress slot
- fragile agent launching
- docs that don't match the shipped build

The terminal itself is the deeper problem:

- long output is a wall of text
- there is no rich interaction
- state gets lost across many sessions
- staring at monospace all day is tiring

> "I don't want my entire life to be spent looking at a terminal."

### The workflow it started from

These were the inputs Mozaic first had to serve.

- The web apps I work on (a forms UI and a finance UI) run on a local service stack. Main and the worktree stacks sit on numbered port slots, and each slot maps to a cmux workspace.
- One Claude per repo, VS Code alongside, and markdown and browser panes as viewers for agent output (plans, pr-tour, pr-score, spec-tacle).
- ccx is bun/TS with no dependencies. Each repo can ship `.ccx/extension.ts`, which renders ANSI lines, handles keys, and watches. The one real extension is the local-stack console (about 3,600 lines): service readiness and source, logs, branches, doctor, and the worktree slot manager.
- Claude hooks: ccx-hook (context pill, event log) and the cc-cmux handler (status, notifications).
- Claude info was deliberately removed from the cmux sidebar on 2026-09-02.

## Unresolved by design

The mock exists to answer these:

- **How streams of work are anchored and told apart.** Claude sessions are a bad anchor. A living note appeals, but not if it means a lot of text. Journal, cross-links, and time view were rejected as offered. A graph or timeline is interesting but risks overload: "too much information = no information".
- **Finished work that shouldn't be forgotten.** OcTournament is done, but its tab stays open so the work isn't forgotten.
- **Whether "kinds of work" should be first-class.** The kinds are tuning configs, writing apps, ticket work, and one-offs.
- **The default layout provider.** Tiling plus fixed chrome is likely. Canvas and overlays may be optional providers.
