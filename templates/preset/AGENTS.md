# Your new extension: Command log

This folder is a new Mozaic extension of yours, made from the preset template. Right now it is the template's example: it logs the commands you run in your terminals in the Command log app on the rail, leaving out cd, ls, pwd, and clear. Its two presets switch how: Failures logs only commands that fail, and Everything logs them all. Pick one in Settings or with ⌘P. Change it into what you want it to do.

## Rule one: build on what's there

Before you build, check whether an installed extension already does this job. They're listed at the end of this file, and Mozaic's Extensions app shows what each one adds and offers. If one does, change that one instead with Change it with your agent…: a different way of doing the same job becomes a setting there, so everyone who uses it gets your way too.

## How it fits together

- `mozaic.toml`: what it adds to Mozaic. `[settings]` holds the defaults for its settings, and each `[[preset]]` is a named set of values for them, offered in Settings and ⌘P: `id`, `name`, `description`, and `[preset.settings]`, the values it sets. Settings it leaves out stay as they are. Ship a preset for each way of working someone would switch between. `[[section]]` is the app.
- `wit/command-log.wit`: its public surface. `facts` are what happens in its job, `folds` names the facts its state is built from, `reacts` names other extensions' facts its reactor hears (here terminal's `block-finished`), `queries` are what anyone can read, and `settings` declares its settings, each with a doc comment Settings shows. `world uses` names the other extensions it asks, here terminal's queries.
- `src/reactor.rs`: does things and records facts. Here it hears each `block-finished`, reads its settings with `mozaic_reactor::settings_or(Settings::defaults)`, asks the terminal for the command that finished, and records a `command-noted` when the settings say to. A reactor reads its settings each time, so a preset you pick applies to the next command.
- `src/folds.rs`: state built from its facts, and the answers to its queries. Here `section` lists the logged commands newest first, a failed one marked.
- Facts are kept, so once one is recorded its shape is a promise. Add a new fact rather than changing one, or run `mozaic ext bump`: it bumps the package version, keeps the old shape in `wit/history/`, and stubs the upcaster for you to finish.
- `ABOUT.md`: what Extensions shows on its page as What it does: two to four plain sentences saying what it does for you, written for someone deciding whether to use it. Put pictures in `screenshots/` and add a line `![What it shows](screenshots/name.png "Caption")` for each; keep each small and free of personal names and paths.

## Seeing a change

Mozaic rebuilds this folder each time a file changes and loads the new build within a few seconds. Its page in Extensions says how each build went, with a button that opens the line of any compiler problem. Click Test on that page, or run `mozaic test` here, to build it and run its tests.
