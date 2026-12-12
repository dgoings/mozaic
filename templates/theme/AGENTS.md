# Your new extension: Dusk

This folder is a new Mozaic extension of yours, made from the theme template. Right now it is the template's example: a warm dark theme called Dusk. Press ⌘P, pick Themes, and choose Dusk to see it. Change its colors into yours.

## Rule one: build on what's there

Before you build, check whether an installed extension already does this job. They're listed at the end of this file, and Mozaic's Extensions app shows what each one adds and offers. If one does, change that one instead with Change it with your agent…: a different way of doing the same job becomes a setting there, so everyone who uses it gets your way too.

## How it fits together

- `mozaic.toml`: the theme, as `[[theme]]`. `id` and `name` are how Mozaic lists it, and `appearance` is `light` or `dark`. `[theme.palette]` gives every color Mozaic draws with, as CSS colors: the window, surfaces, lines, text, the accent, eight named hues, and ok, warn, and bad. `[theme.roles]` is optional: each role colors one part of Mozaic, such as the title bar or a focused panel's border, and one you leave out takes its color from the palette. Canvas's `mozaic.toml` lists every role its themes use. `[theme.terminal]` gives the terminal's 16 ANSI colors, its text and background, the cursor, and the selection. `swatches` names the palette colors workspaces and groups take, in order. One extension can hold several `[[theme]]`s, such as a light and a dark one.
- `wit/dusk.wit`: its package, whose doc comment Extensions shows. A theme is data only: there's no Rust here, so nothing to compile, and `mozaic build` checks the WIT and copies the theme for Mozaic to load. To add requests, facts, or an app later, start from another template and move the theme into its `mozaic.toml`.
- `ABOUT.md`: what Extensions shows on its page as What it does: two to four plain sentences saying what it does for you, written for someone deciding whether to use it. Put pictures in `screenshots/` and add a line `![What it shows](screenshots/name.png "Caption")` for each; keep each small and free of personal names and paths.

## Seeing a change

Mozaic rebuilds this folder each time a file changes and loads the new colors within a few seconds. A theme that doesn't fit what Mozaic expects, such as a palette missing a color, isn't loaded, and the window says why when it reloads.
