# Your new extension: Bookmarks

This folder is a new Mozaic extension of yours, made from the block-action template. Right now it is the template's example: open any command's ⋮ menu in a terminal and pick Bookmark this command, and the Bookmarks app on the rail lists it, ready to copy. Change it into what you want it to do.

## Rule one: build on what's there

Before you build, check whether an installed extension already does this job. They're listed at the end of this file, and Mozaic's Extensions app shows what each one adds and offers. If one does, change that one instead with Change it with your agent…: a different way of doing the same job becomes a setting there, so everyone who uses it gets your way too.

## How it fits together

- `mozaic.toml`: what it adds to Mozaic. `[[stream-menu]]` adds to the ⋮ menu of another extension's stream entries: `source` names whose (here terminal's commands), and `request` is one of yours the window asks when the menu opens, with the entry's `id`, on the terminal's stream; it answers the menu entries to add, each of which sends one of your requests, asks for text, copies, or opens a link. `not-tools` lists the queries and requests Claude has no use for, here `bookmark`, which only the menu sends: `mozaic lint` asks that each one be a `[[tool]]`, named by another table, or listed there. `[[section]]` is the app.
- `wit/bookmarks.wit`: its public surface. `facts` are what happens in its job, `folds` names the facts its state is built from, `requests` are what anyone can ask it to do, like `bookmark-menu` and `bookmark`, and `queries` are what anyone can read. `world uses` names the other extensions it asks, here terminal's queries. Give each a doc comment: other extensions build on all of it.
- `src/reactor.rs`: does things and records facts. Here `bookmark-menu` answers one entry, and `bookmark` asks the terminal's `find-block` for the command and records a `bookmarked`.
- `src/folds.rs`: state built from its facts, and the answers to its queries. Here `section` lists the bookmarks newest first, each with a menu that copies it.
- Facts are kept, so once one is recorded its shape is a promise. Add a new fact rather than changing one, or run `mozaic ext bump`: it bumps the package version, keeps the old shape in `wit/history/`, and stubs the upcaster for you to finish.
- `ABOUT.md`: what Extensions shows on its page as What it does: two to four plain sentences saying what it does for you, written for someone deciding whether to use it. Put pictures in `screenshots/` and add a line `![What it shows](screenshots/name.png "Caption")` for each; keep each small and free of personal names and paths.

## Seeing a change

Mozaic rebuilds this folder each time a file changes and loads the new build within a few seconds. Its page in Extensions says how each build went, with a button that opens the line of any compiler problem. Click Test on that page, or run `mozaic test` here, to build it and run its tests.
