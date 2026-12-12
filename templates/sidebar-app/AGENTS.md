# Your new extension: Branch notes

This folder is a new Mozaic extension of yours, made from the sidebar-app template. Right now it is the template's example: it hears git's `branch-changed` and lists each branch switch in a sidebar app called Branch notes. Change it into what you want it to do.

## Rule one: build on what's there

Before you build, check whether an installed extension already does this job. They're listed at the end of this file, and Mozaic's Extensions app shows what each one adds and offers. If one does, change that one instead with Change it with your agent…: a different way of doing the same job becomes a setting there, so everyone who uses it gets your way too.

## How it fits together

- `mozaic.toml`: what it adds to Mozaic. `[[section]]` is the app: its title, icon, the query that draws it, and where it opens (`opens = "sidebar"`, `"dialog"`, or `"panel"`). `[settings]` holds the defaults for its settings.
- `wit/branch-notes.wit`: its public surface. `facts` are what happens in its job, `folds` names the facts its state is built from, `reacts` names other extensions' facts its reactor hears, `requests` are what anyone can ask it to do, and `queries` are what anyone can read, like `section`. Give each a doc comment: other extensions build on all of it.
- `src/reactor.rs`: does things and records facts. Here it hears git's `branch-changed` and records a `switch-noted` of its own.
- `src/folds.rs`: state built from its facts, and the answers to its queries. `section` returns `mozaic:ui` blocks: headings, text, rows with a tone, buttons that send a request, and buttons that ask for a line of text first.
- Facts are kept, so once one is recorded its shape is a promise. Add a new fact rather than changing one, or run `mozaic ext bump`: it bumps the package version, keeps the old shape in `wit/history/`, and stubs the upcaster for you to finish.
- `ABOUT.md`: what Extensions shows on its page as What it does: two to four plain sentences saying what it does for you, written for someone deciding whether to use it. Put pictures in `screenshots/` and add a line `![What it shows](screenshots/name.png "Caption")` for each; keep each small and free of personal names and paths.

## Seeing a change

Mozaic rebuilds this folder each time a file changes and loads the new build within a few seconds. Its page in Extensions says how each build went, with a button that opens the line of any compiler problem. Click Test on that page, or run `mozaic test` here, to build it and run its tests.
