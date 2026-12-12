# Building Mozaic extensions

Everything in Mozaic beyond windows and shells is an extension: the terminal's blocks, git, the agent's interface, the canvas, even the Extensions app. Most extensions are made by asking your agent.

This page is the short version. The [reference](reference.md) has every detail your agent or you will need, and the [walkthrough](walkthrough.md) builds one step by step.

## Ask your agent

```
@ make an extension that shows my open pull requests in a sidebar
@ add a ⌘P command that restarts the dev server
@ make git's branch chip show how far ahead of main I am
@ the build failed, fix it
```

Your agent finds the extension that already does the job, or starts a new one from a template. It writes the code, and Mozaic rebuilds and loads the extension on every save. Each extension it makes is a tool it can use next time.

## Build on what's there

- If an extension already does the job, change it with Change it with your agent… rather than starting a new one.
- To make it work differently, add a setting for your way and keep today's behavior as the default. Two people who want different things get one extension with a setting, not two.
- A new extension is for a job no extension does yet.

Extensions in the window, or `mozaic ext list`, shows what each installed extension does.

## In the window

| To | Do this |
|---|---|
| See what an extension does | Open **Extensions** in the right sidebar and pick it; **For extension authors ›** has what others can build on |
| Change a built-in | **Change it with your agent…** on its page |
| Make a new one | **New extension** under the list |
| Use someone else's | **Store** in the Show dropdown at the top of Extensions lists shared ones, each with **Add…**; **Add from a git URL…** under the list takes any link; the [store](store.md) says how to get yours listed |
| Undo your change | **Undo your changes…** under ⋯ on its page |
| Send your change back | **Offer it back…** on its page; after you've kept a change for a week, Mozaic quietly suggests it in the Inbox |

Every flow and its command line equivalent: [reference](reference.md#the-three-flows).

## What an extension is made of

An extension is a folder with up to three layers. Many need only the first.

1. **A manifest and settings:** `mozaic.toml` and a WIT file say what it adds (panels, ⌘P commands, sidebar apps, menu items, themes, tools for your agent) and which settings people can change. A theme is nothing more.
2. **Facts and folds:** what it records about the world, and small WebAssembly functions that turn those facts into what its panels show.
3. **A reactor,** when it has to act: run a program, watch files, notify, or open panels. Mozaic shows people what a reactor can do before they install it.

Each layer in full: [reference](reference.md#what-an-extension-is-made-of).

Give your extension an `ABOUT.md` beside its `mozaic.toml`: two to four plain sentences on what it does for someone deciding whether to use it. Extensions shows its first sentence under the name in its list, and all of it first on its page, above What it adds and any pictures you add in a `screenshots/` folder. [How](reference.md#its-description-and-pictures).

## Templates

`mozaic ext new <name> --template <template>`, or New extension in the window:

| Template | Starts you with |
|---|---|
| `sidebar-app` (default) | An app in a sidebar |
| `data-panel` | A panel of its own |
| `palette-command` | ⌘P commands |
| `block-action` | An item in a command's ⋮ menu |
| `claude-tool` | Tools your agent can call |
| `preset` | Settings, and presets that switch them |
| `theme` | Colors only |

## More

- [Versions and upcasters](reference.md#changing-a-shape-versions-and-upcasters): changing the shape of what an extension records.
- [Testing](reference.md#testing): testing folds and reactors, and the lints.
- [Budgets](reference.md#budgets): the fuel and memory each call may use.
- [Building a component like Control, Memory, or Agenda](deckard-components.md): showing other extensions' data, tools for your agent, getting an agent to do work, and keeping private data and resources safe.
- [Running work in a sandbox](sandboxes.md): asking the ds9 extension to run work in a DS9 sandbox, make, move, bring back and remove one, what a sandboxed agent may do in Mozaic, and what not to assume.
