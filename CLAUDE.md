# Mozaic: guide for agents

Mozaic is a highly extendable agentic development environment for macOS, for tinkerers and extension authors (see [the vision](docs/vision.md)). Everything beyond holding windows and running shells is an extension. The [README](README.md) is for people trying Mozaic, [docs/reference.md](docs/reference.md) has every command, [docs/extensions/README.md](docs/extensions/README.md) is the extension guide, and [docs/decisions/](docs/decisions/README.md) holds the why. Read those instead of asking for them here.

## Layout

- `crates/mozaicd`: the daemon, and the `mozaic` command line under `src/bin/mozaic/`. `mozaic-pty` runs shells.
- `crates/mozaic-host`: the wasmtime host that loads extensions. `mozaic-reactor` is the guest side of a reactor, `mozaic-fold` and `mozaic-fold-test` are folds and their harness.
- `crates/mozaic-<name>`: each shipped extension's generated package (`agent`, `git`, `terminal`, `workspace`, and so on), built from its WIT. `mozaic-ui` is the generated `mozaic:ui` types.
- `crates/mozaic-witgen`: generates Rust and TypeScript from `wit/*.wit`. `mozaic-wit-json` and `packages/wit-json` carry the JSON form.
- `crates/mozaic-log`, `mozaic-vt`, `mozaic-content`, `mozaic-testing`, `mozaic-test`: the event log, the terminal emulator, content storage, and test helpers.
- `extensions/<name>/`: each shipped extension's source (`mozaic.toml`, `wit/`, `src/`, tests). Find the one that owns a job with `mozaic ext list` before writing code.
- `wit/`: the shared interfaces. `ui.wit` is `mozaic:ui`, what extensions say and the window draws; `reactor.wit` is the extension host's contract.
- `app/`: the Electron window. `src/main` is the main process, `src/renderer` the React UI, `src/generated` the generated types, `src/renderer/styles/` the CSS.
- `templates/`: the starters `mozaic ext new` copies. Each is a real extension whose tests run with the rest.
- `fixtures/`: test extensions, folds, and agents. `shell/zsh`: shell integration. `scripts/`: builds, checks, and tests.
- `docs/`: `decisions/` (D-numbered), `release-1.md` (release notes), `extensions/`, `backlog.md`. `prototypes/` and `spike/` are history; leave them.

## Rules for every change

- **Features live in extensions and the window.** The `mozaic` command line (`crates/mozaicd/src/bin/mozaic/`) and the window (`app/`) change freely. Changing the daemon (`crates/mozaicd/src` outside that folder), the host (`crates/mozaic-host/src`), or `wit/reactor.wit` needs an issue first. If a change seems to need one, stop and tell the person you are working with why, the smallest change, and the alternatives, and suggest they open the issue.
- **Changes are additive.** To make something behave differently, add a setting for the new way and keep today's behavior as the default, so people who want either get one extension with a setting, not two. Don't remove or rename a setting, request, query, fact, or tool that others may use; when a record's shape must change, `mozaic ext bump` it and write upcasters so old facts still read.
- **Visible design choices are the person's you are working with.** If nothing in the repository settles layout, wording, sizes, interactions, or what shows where, build the most conventional option and list each unsettled choice with 2 to 4 options and your recommendation, to them and in the pull request.
- **Contributors write no decision entries.** No D numbers, no lines in `docs/decisions/`, no release notes, and no What's new entry; the maintainer adds those at merge.
- Follow-ups you notice but don't do go in your report or the pull request, not in `docs/backlog.md`.

## Work in a worktree

When Mozaic is running from the checkout you are in, it loads extensions from that checkout's `target/extensions`. Building or testing there reloads every extension and restarts every Claude, so work in a worktree instead and don't run `scripts/build-wasm`, `mozaic test`, `scripts/test-rust`, or cargo builds in the checkout Mozaic runs from. If Mozaic isn't running from your checkout, you can build in it.

```
scripts/worktree new <slug> [branch]
```

It adds `/tmp/mozaic-wt-<slug>` on the branch (named for the slug unless given), links `target/extensions`, `target/fixtures`, and `target/debug/mozaic*`, runs `bun install --frozen-lockfile --ignore-scripts`, and prints the exports to use and the `cd`. If a warm base exists it clones it into the new `CARGO_TARGET_DIR` and `MOZAIC_BUILT` (copy-on-write, stamps included), so the first build redoes only what differs. The exports include `MOZAIC_BUILD_PROFILE=quick`, which makes `scripts/build-wasm` and `scripts/test-changed` build without link-time optimization; `scripts/deploy`, `scripts/package`, and `scripts/test-rust` stay release.

When you are finished, run `scripts/worktree done <slug>`. It removes that slug's two build folders (never leave them behind), or, if the branch has commits of its own and is already merged into `main`, keeps them as the one warm base for the next worktree in place of the old one. A branch that never committed is not merged, even though its tip is in `main`. Remove the checkout itself with `git worktree remove`.

- Host and daemon tests read the worktree's own `target/extensions`, `target/fixtures`, and `target/debug/mozaic*`, so those links are needed. Never share a target folder between worktrees.
- `--ignore-scripts` because the worktree shares git hooks with the main checkout. Every commit goes through lefthook; don't skip it.
- To rebuild just one extension for a running daemon, use `mozaic build extensions/<name> --into target/extensions/<name>`.
- Stop what you start: a window from `scripts/window` closes with its daemon and shells even when its script is killed; one you open another way needs its own `mozaicd` stopped too, found by its socket, never one that isn't yours.

## Long commands

Run every heavy command through `scripts/heavy`: cargo builds, tests, and runs, `scripts/build-wasm`, `scripts/loop`, `scripts/test-changed`, and `mozaic build`, as in `scripts/heavy scripts/build-wasm`. It closes stdin (a build once hung for an hour on open input), stops the command after 40 minutes, caps it at three jobs (`MOZAIC_BUILD_JOBS`, `CARGO_BUILD_JOBS`, `NEXTEST_TEST_THREADS`) on the efficiency cores (`taskpolicy -c background`, so the fans stay quiet), and lets one heavy command per build slot run at a time across every agent on the machine, waiting while every slot is busy. There is one slot unless you set more: `MOZAIC_HEAVY_SLOTS` in the environment, else the number in the one-line file `~/.config/mozaic/build-slots` (read by every session and the deploy watcher), else 1; with 2, a heavy command takes whichever of `/tmp/mozaic-heavy.lock` and `/tmp/mozaic-heavy-2.lock` is free, and each slot keeps its three-job caps. The deploy watcher's build steps, the clippy in the push checks, and the tests in `scripts/test-rust` (so the push's tests too) wait for the same slots, and a heavy command run inside another takes the slot its parent holds. The commit check's clippy (`scripts/check-rust-fast`) skips the queue: it runs at once, on the efficiency cores with three jobs, so a commit never waits behind a build. So does `scripts/window`, except its build step: run it directly, not through `scripts/heavy`, and it takes the slot only to build the window, then opens at background priority beside whatever holds the slot. Run Playwright flows (`bun x playwright test`) the same way, as `taskpolicy -c background bun x playwright test …`. Light commands take no slot: `bun run check`, `bun run typecheck`, vitest, and `bun scripts/docs-lists.ts`. Keep working while you wait, and stop waiting when the command exits or fails.

## Inner loop

- Write the failing test first, then the code.
- While you work, run `scripts/loop <extension>` (or with no name, for what changed against `main`), not `scripts/build-wasm` or the full suite. It checks the wasm targets, builds that extension quick, and with `--test <filter>` (`--ignored` for agent's replay tests) runs only those tests. It prints short errors and stops at the first failing step.
- Run `scripts/build-wasm` and your tier once, before handing back.
- Keep working while a long run runs in the background; don't poll it.
- In a `/tmp/mozaic-wt-*` worktree a hook (`.claude/settings.json`) runs the same check before a build or test and refuses it with the errors if it fails. Fix those, don't work around it.

## Checks by tier

Run only what your change needs, once. The full suite (`scripts/test-rust`, `bun run test`) runs only on push, through the pre-push hook.

| Changed | Run |
|---|---|
| Docs only | `bun scripts/docs-lists.ts`, then the commit hooks |
| Window (`app/`) | `bun run typecheck`, `bun run check` (Biome), `bun run test` |
| An extension | the above if the window changed, plus `cargo test -p <name>-extension` and `scripts/build-wasm` first |
| `wit/` or a shared crate | `UPDATE_GOLDEN=1 cargo test -p mozaicd --test daemon the_app_has_the_generated_types_for_each_protocol`, then the window checks |
| The `mozaic` CLI | `cargo test -p mozaicd --bin mozaic` |

- Tests marked `#[ignore]`, such as agent's replay tests and most daemon and host tests, load built extensions. They run only with `--include-ignored` or through `scripts/test-rust`, after `scripts/build-wasm`. `scripts/test-changed` runs the packages your change touches.
- Run clippy only through `scripts/check-rust-fast` or `scripts/check-rust`; other arguments make the next commit recheck the whole workspace.

## Shared types and the window

- Add `mozaic:ui` fields as `option<...>` and edit the interface in place. WIT has no recursive types; use a one-level list of a second record.
- After a `wit/` change, regenerate the window's types (`cargo run -q -p mozaic-witgen -- wit/ui.wit --rs /tmp/witgen-out --ts app/src/generated`) and the goldens (`UPDATE_GOLDEN=1 cargo test -p mozaic-witgen`). Every hand-built record, `templates/` included, must still compile.
- A changed record shape needs `mozaic ext bump` and upcasters for old facts.
- `scripts/renderer-purity`: window code names an extension's request, query, fact, or place (`mozaic:<pkg>/...`) only in `app/src/renderer/hosts.ts`.
- Keep reactor work bounded per message. Work that grows with history, such as reading whole turns, runs a reactor out of fuel and stops every Claude (issue #10).
- Each block's styles go in their own `app/src/renderer/styles/kit/<block>.css`, written not to depend on file order.
- UI you changed: open it with `scripts/window <steps.ts>`, whose default export gets the Playwright `page`, and look at it before you say it works. Don't write your own launch script.

## Code style

- No code comments. Say it in your report.
- Follow the neighboring files: naming, layout, error handling, tests, imports.
- DRY, small named functions, and business logic, I/O, and presentation kept apart, unless the codebase's own pattern differs; then follow it.
- Docs and guides: plain words, "you" in guides, matching the existing text.

## Pull requests

Your work becomes a pull request on `autumn-air/mozaic` from a fork, and only when the person you are working with says the branch is ready. Then:

1. Rebase on `main` (`git rebase main`, keeping both sides of any conflict and checking that every brace closes), and rerun your tier from the table above so it passes on the rebased branch.
2. Run `/review-pr` (`.claude/skills/review-pr/`). It reviews the branch against `main` for correctness and these rules, fixes what it can, and writes a `## Review` section starting with `Reviewed: <full sha of HEAD>`. Any commit after it makes it out of date, so run it again and replace the section.
3. Push the branch to the person's fork, never to `autumn-air/mozaic`, and open the pull request with `gh pr create --repo autumn-air/mozaic`, using `.github/pull_request_template.md`: what changed and why, how it was checked, and the review.

CI checks the tiers and that the description's Review section names the pull request's latest commit (`scripts/check-review`). Commit messages are plain: a short title, then a paragraph saying what changed and why. Run the commit hooks (lefthook); don't skip them. Don't push or open a pull request before the person says the branch is ready.

## Maintainer

Only when working for Autumn in her checkout (`~/source/mozaic`) and its worktrees. Everyone else's Claude ignores this section, and the rules above apply to them. Where this section and the rules above differ, this section wins: her changes carry decision entries, and nothing is pushed or opened as a pull request.

### Rules that need Autumn

- **Features live in extensions and the window.** Don't change `crates/mozaicd/src`, `crates/mozaic-host/src`, or `wit/reactor.wit` without asking. If a change seems to need one, stop and say why, the smallest change, and the alternatives. (The `mozaic` command line under `src/bin/mozaic/` is not covered.)
- **Visible design choices are hers.** If nothing settles layout, wording, sizes, interactions, or what shows where, build the most conventional option and list each unsettled choice with 2 to 4 options and your recommendation.
- Don't push, open PRs, or comment on or close issues. Never commit `docs/backlog.md`; put follow-ups in your report.

### Where Mozaic runs

Mozaic runs from `~/source/mozaic` and loads extensions from its `target/extensions`. Building or testing there reloads every extension and restarts every Claude, so never run `scripts/build-wasm`, `mozaic test`, `scripts/test-rust`, or cargo builds in that checkout.

Merges into `main` deploy themselves: a watcher running `scripts/deploy --watch` builds what changed in that checkout and puts it in place, holding agent and a changed daemon until `mozaic claudes` says nothing would be cut off. Don't run `scripts/deploy` yourself or build there to "finish" a merge.

When Autumn asks for a push, push from a worktree that has `main`, never from `~/source/mozaic`: the pre-push hook runs the full suite in the checkout the push comes from. Export that worktree's `MOZAIC_BUILT`, `CARGO_TARGET_DIR`, and `MOZAIC_SDK` (and the three-job caps) first, as `git -C /tmp/mozaic-wt-<slug> push origin main`, and let the hook run; never skip it.

### Commits and docs

One commit per change, one D number (the next free one, or the one you were given), through the hooks. The title is `<Title> (D<n>, Release 1, slice 8): <one long prose paragraph saying what changed and why>`, then the trailer `Co-Authored-By:` naming the model that wrote it. Read the last few `git log` entries to match.

A change that records a decision adds one line to each list, in D-number order ("Adding your entries" in docs/reference.md has the shapes):

- `docs/decisions/0026-release-1-open-extensions.md`: the decision under `## Decision`, and its entry under `## Feedback log`.
- `docs/decisions/README.md`: its table row.
- `docs/release-1.md`: its release note under `## Progress`.
- What's new (`app/src/renderer/features.ts`) when the change is something she can try; the extension guide when it changes what extensions can do.

`bun scripts/docs-lists.ts` checks all of it; `--fix` sorts. Edit an existing line only to change your own entry. Before handing back, `git rebase main`, keep both sides of any conflict (check that every brace closes), and rerun your tier so the branch fast-forwards onto `main`.

### Writing she reads

Commits, docs, and What's new: plain words, "she" in decisions and "you" in guides, matching the existing entries.
