<p align="center">
  <img src="app/packaging/icon.png" width="112" alt="">
</p>

<h1 align="center">Mozaic</h1>

<p align="center">
  <strong>A highly extendable agentic development environment for macOS.</strong>
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue" alt="License: Apache 2.0"></a>
  <img src="https://img.shields.io/badge/platform-macOS%20(Apple%20silicon)-lightgrey" alt="Platform: macOS on Apple silicon">
  <img src="https://img.shields.io/badge/agent-Claude%20Code-d97757" alt="Agent: Claude Code">
</p>

<p align="center">
  <a href="#getting-started">Getting started</a> ·
  <a href="#using-mozaic">Using Mozaic</a> ·
  <a href="docs/extensions/README.md">Building extensions</a> ·
  <a href="CONTRIBUTING.md">Contributing</a>
</p>

![Mozaic: a terminal with commands and an answer from the agent, and a file open beside it](docs/images/mozaic.png)

Mozaic is a workspace built around coding agents. Every part of it is an extension, and **every extension is a tool your agent can use**, so anything you can do in Mozaic, your agent can do for you. Prompt it from any terminal and it opens files, runs commands, arranges your workspace, and builds live panels beside you as it goes. New tools are quick to prototype and easy to share, and each one you add is a new tool for Claude too.

## Contents

- [Why Mozaic](#why-mozaic)
- [Using Mozaic](#using-mozaic)
- [Getting started](#getting-started)
- [Learn more](#learn-more)

## Why Mozaic

With agents, every developer can build their own tools, and most do. But those tools rarely connect: each lives in its own script, window, or repository, and works only for the person who made it. Mozaic connects the work developers already do rather than replacing it. Your terminal, repositories, agent, and the tools around them share one workspace, and every extension can build on what the others already do.

- **Your agent can use all of Mozaic.** Every extension plugs into an MCP server for your agent, along with every command and setting. Anything you can do in Mozaic, your agent can do for you, and every tool you add is a new tool for it.
- **Work is visual.** Commands become blocks with their status and timing, answers render with highlighted code and diffs, and files, pages, and sketches open beside the terminal that asked.
- **State is clear at a glance.** Approvals and questions arrive as cards, the Inbox shows which session needs you, and sessions keep running after you quit.
- **Your agent builds your tools.** Describe a tool and your agent sketches it as a live panel, then turns it into an extension Mozaic loads as it's built.
- **Everything is extendable and shareable.** Every part of Mozaic is an extension, even the canvas. Change any of them with your agent and see it in seconds, or build your own and share it as a git repository.

## Using Mozaic

Start a line with `@` in any terminal, say what you want, and your agent does it with Mozaic's tools. Claude Code is the only agent Mozaic supports right now.

```mermaid
flowchart LR
  ask["Ask your agent"] --> sketch["It sketches a live panel"]
  sketch --> ext["It builds an extension"]
  ext --> share["You share it"]
  ext -. "a new tool for your agent" .-> ask
```

### Ask

Your agent works in the terminal you asked from, and opens what it's talking about beside it.

```
@ why is this test failing?
@ open the function that handles retries
@ show me the dev server
```

![A failing test, then "@ why is this failing?": the agent explains the bug and opens the file at the right line beside the terminal](docs/images/demo-ask.gif)

### Sketch

A sketch is a live panel your agent draws from Mozaic's own building blocks: headings, tables, tabs, graphs, and buttons that act. It's how your agent shows you something, or tries out an idea before anything is built. Options sit side by side as tabs you can click through, and Keep saves the sketches worth keeping.

```
@ compare the three caching options as a sketch
@ sketch a panel that lists this repo's TODOs by file
```

!["@ make me a panel that shows the TODOs in this repo by file": a live sketch opens beside the terminal with a tab for each file](docs/images/demo-sketch.gif)

### Build an extension

When a sketch is worth keeping, or you already know the tool you want, ask for an extension. Your agent starts it from a template, writes the code, and Mozaic builds and loads it while you watch. It can change any built-in extension the same way, in your own copy.

```
@ turn that sketch into an extension
@ make an extension that shows my open pull requests in a sidebar
@ make git's branch chip show how far ahead of main I am
```

Every extension it makes is a new tool your agent can use next time.

### Share and update

**Your own extension.** An extension is a git repository. Push it to GitHub, and anyone can add it with `mozaic ext add <link>` after seeing what it's allowed to do. List it in the [extension store](docs/extensions/store.md) with a one-line pull request so people can find it.

**A change to a built-in.** When you've changed one of Mozaic's own extensions in your copy, choose **Offer it back…** on its page in Extensions. Your agent reviews the change, then Mozaic forks Mozaic's repository for you if you can't push to it and opens a pull request with the review included. Working in your own checkout instead, tell your agent the branch is ready and it does the same. [CONTRIBUTING](CONTRIBUTING.md) has the details.

**Updates.**
- An extension you added: `mozaic ext update <name>` shows what its newest version adds before taking it in.
- A built-in you changed: when Mozaic's version moves on, your copy's page in Extensions says so and offers to have your agent merge the new version into your copy.
- Mozaic itself: `git pull`, then run the build steps below again from step 2.

### Find files and arrange panels

Your agent opens and arranges things for you, and you can do it yourself from the keyboard.

- **Open a file.** Press ⌘O (File → Open File…). It opens ⌘P with `/` typed, so type a few letters of a file's name and press Return. It lists the files in your workspace's folders, leaving out what git ignores.
- **Snap a panel.** ⌃⌘← and ⌃⌘→ fit the panel you're in to the left or right half of what's in view, and ⌃⌘↑ and ⌃⌘↓ to the top or bottom half.
- **Resize a panel.** Drag any edge or corner. The opposite side stays where it was. Dragging the header still moves the panel.

The menu bar lists every shortcut.

## Getting started

Mozaic is in early development. It runs on macOS with Apple silicon, is built from source, and uses Claude Code as its agent.

### Requirements

- [Rust](https://rustup.rs) through rustup. The repository's `rust-toolchain.toml` picks the version and adds the two wasm targets.
- [bun](https://bun.sh) 1.4.0 or newer, plus node and npm. An older bun can't read `bun.lock` and installs other versions; `bun upgrade` gets a newer one.
- `wasm-tools` and git.
- [Claude Code](https://claude.com/claude-code), signed in.

Step 3 below checks all of these and offers to install what's missing.

### Build from source

1. Clone the repository.

   ```
   git clone https://github.com/autumn-air/mozaic.git
   cd mozaic
   ```

2. Install the packages. This also sets up the git hooks.

   ```
   bun install
   ```

3. Check your toolchain. `mozaic doctor` lists what's missing and asks before installing each; `--yes` agrees to all. `cargo run` builds the `mozaic` command line the first time.

   ```
   cargo run -p mozaicd --bin mozaic -- doctor
   ```

4. Build the daemon, the command line, and the shell holder.

   ```
   cargo build -p mozaicd --bins
   ```

5. Build the extensions. The first run downloads their crates, and later runs rebuild only what changed.

   ```
   scripts/build-wasm
   ```

6. Start the window. The first start downloads Electron.

   ```
   cd app && bun run start
   ```

The first launch opens a Welcome panel that walks through running a command, asking your agent, the palette, and Settings, each with a Show me button.

## Learn more

- [Building extensions](docs/extensions/README.md): the extension guide and its [walkthrough](docs/extensions/walkthrough.md).
- [Extension store](docs/extensions/store.md): extensions other people share, and how to list yours.
- [Reference](docs/reference.md): every command and script.
- [Contributing](CONTRIBUTING.md): reporting problems, changing Mozaic, and sending changes back.
- [Vision](docs/vision.md) and [decisions](docs/decisions/README.md): why Mozaic is built the way it is.
- Design history: [milestones](docs/milestones.md), the [M3 plan and repo layout](docs/mvp-m3.md), and the [clickable mock](prototypes/mock/index.html).

## License

Mozaic is licensed under the [Apache License 2.0](LICENSE). The extension templates in `templates/` are under [MIT No Attribution](templates/LICENSE) (MIT-0), so an extension you make from one owes nothing to Mozaic and takes whatever license you give it.
