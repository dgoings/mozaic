# Your new extension: Snippet jar

This folder is a new Mozaic extension of yours, made from the palette-command template. Right now it is the template's example: press ⌘P and pick Save a snippet… to keep a line of text, then Copy a snippet… to list what you kept and copy one. Change it into what you want it to do.

## Rule one: build on what's there

Before you build, check whether an installed extension already does this job. They're listed at the end of this file, and Mozaic's Extensions app shows what each one adds and offers. If one does, change that one instead with Change it with your agent…: a different way of doing the same job becomes a setting there, so everyone who uses it gets your way too.

## How it fits together

- `mozaic.toml`: what it adds to Mozaic. Each `[[command]]` is a palette entry under its `group`: it sends a `request`, after asking for a line of text (`ask`) when it says so, or lists `choices`, a request whose reply is menu entries that each do something when picked (send a request, copy text, open a link or a panel). `not-tools` lists the queries and requests Claude has no use for, here `snippets`, which the menu reads: `mozaic lint` asks that each one be a `[[tool]]`, named by another table, or listed there. `[settings]` holds the defaults for its settings.
- `wit/snippet-jar.wit`: its public surface. `facts` are what happens in its job, `folds` names the facts its state is built from, `requests` are what anyone can ask it to do, like the commands' `save-snippet` and `snippet-menu`, and `queries` are what anyone can read. Give each a doc comment: other extensions build on all of it.
- `src/reactor.rs`: does things and records facts. Here `save-snippet` records a `snippet-saved`, and `snippet-menu` reads the saved snippets and answers an entry per snippet that copies it.
- `src/folds.rs`: state built from its facts, and the answers to its queries. Here `snippets` lists them newest first.
- Facts are kept, so once one is recorded its shape is a promise. Add a new fact rather than changing one, or run `mozaic ext bump`: it bumps the package version, keeps the old shape in `wit/history/`, and stubs the upcaster for you to finish.
- `ABOUT.md`: what Extensions shows on its page as What it does: two to four plain sentences saying what it does for you, written for someone deciding whether to use it. Put pictures in `screenshots/` and add a line `![What it shows](screenshots/name.png "Caption")` for each; keep each small and free of personal names and paths.

## Seeing a change

Mozaic rebuilds this folder each time a file changes and loads the new build within a few seconds. Its page in Extensions says how each build went, with a button that opens the line of any compiler problem. Click Test on that page, or run `mozaic test` here, to build it and run its tests.
