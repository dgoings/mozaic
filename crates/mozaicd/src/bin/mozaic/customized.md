# Your copy of Mozaic's {name} extension

This folder is your own copy of the {name} extension that ships with Mozaic. Mozaic runs it in place of the shipped one.

## Offer your changes back

A change here is a proposal for everyone who uses {name}, not a version only you keep.

- When you change how {name} behaves, add a setting for it with today's behavior as the default, so both ways live in the one extension. Settings are declared in `wit/{name}.wit` (`interface settings`) with defaults in `mozaic.toml` (`[settings]`).
- Keep each change small and about one thing, so it can be offered back as a pull request.
- The `shipped` branch holds the shipped versions, starting with this repo's first commit. `mozaic ext diff {name}` shows everything you've changed from the one you last merged. When Mozaic ships a newer {name}, its page in Extensions says so, and Merge with your agent asks your agent to merge it in (`git merge shipped`). Undo your changes…, under ⋯ on that page, moves this copy to the Trash so Mozaic's {name} runs again.
- When it's ready, click Offer it back… on {name}'s page in Extensions: Mozaic asks your agent to review your change and then offer it. The agent writes its review to a file and runs `mozaic ext offer {name} --review <file>`, which opens a pull request with that review in its description (every pull request carries one). When your account can't push to Mozaic's repository, it forks it first and opens the pull request from your fork. Your last commit's message becomes the title and every commit since the shipped version is listed in the description, so commit with messages that say what changed and why. Its page then shows how the review stands, and once Mozaic ships your change, this copy goes to the Trash on its own and Mozaic's {name} runs again.

## Seeing a change

Click Test on {name}'s page in Extensions (or run `mozaic test` here) to build it and run its tests. Mozaic rebuilds this folder each time a file changes and loads the new build within a few seconds. Its page shows how the last build went, with each compiler problem and a button that opens its file at the line.

## Where things are

- `mozaic.toml`: what the extension adds to Mozaic: sidebar sections, settings and their defaults, presets, prompt line items, tools for Claude, and What's new entries.
- `wit/{name}.wit`: what happens in its job (facts), what you can ask it (requests), and what you can read (queries), each with a doc comment. Other extensions build on all of it, so change a record's shape only with a version bump and an upcaster: `mozaic ext bump` does both, before or after the change.
- `src/folds.rs`: state built from its facts, and the answers to its queries.
- `src/reactor.rs`: what it does when asked, and the processes it runs.
