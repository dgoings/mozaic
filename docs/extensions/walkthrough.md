# Walkthrough: a branch log with a setting and a Clear button

This makes a new extension and grows it through each layer from [the guide](README.md): a setting, a request, a fact, a fold, and a button. It takes about fifteen minutes. Every snippet here was built and tested.

## 1. Make it

Check Extensions first: if an installed extension already keeps a log of branch switches, change that one instead (rule one). Nothing does, so:

1. Open **Extensions** (the puzzle on the rail) and click **New extension** under the list.
2. Type `branch-log` as its name, keep **Sidebar app** as what it starts from, and click **Create**.

Mozaic copies the sidebar-app template into `~/.config/mozaic/extensions/branch-log/`, builds it, and opens an "Extension: branch-log" workspace with a terminal in its folder, its guide, and Extensions showing branch-log. A **Branch log** button appears on the rail.

Try it as it is: in any terminal in a git repo, run `git switch -c trying` and open Branch log. It shows `main → trying` with the repo's name. That's the template's example working: git records `branch-changed`, the reactor hears it and records `switch-noted`, and the fold lists it.

## 2. Add a setting: branches to leave out

Switching back to `main` all day fills the log. Add a setting to leave some branches out.

Declare it in `wit/branch-log.wit`, with a doc comment for Settings to show:

```wit
interface settings {
  /// Branch log.
  record settings {
    /// Switches to these branches aren't noted, such as main.
    ignored: list<string>,
  }
}
```

Give it a default in `mozaic.toml`:

```toml
[settings]
ignored = []
```

Read it in the reactor, in `src/reactor.rs`, before recording the switch:

```rust
use crate::me_branch_log::{Reactor, Settings, SwitchNoted};

        let settings: Settings = mozaic_reactor::settings()?;
        if settings.ignored.contains(&current) {
            return Ok(());
        }
```

Save. Mozaic rebuilds it, and ⌘, now has a **Branch log** tab with **Ignored**.

## 3. Add a request, a fact, and a Clear button

Clearing the log is something a person does, so it's a request. What it does is recorded as a fact, so the log stays cleared after a restart.

In `wit/branch-log.wit`, add the fact, the request, and the fact to the folds:

```wit
interface facts {
  record switch-noted { root: string, previous: string, current: string }

  /// You cleared the log.
  record log-cleared {
    /// When, in milliseconds since 1970.
    at: u64,
  }
}

interface requests {
  /// Clears the log of branch switches.
  clear: func() -> result<_, string>;
}

interface folds {
  use facts.{switch-noted, log-cleared};
}
```

A record needs at least one field, which is why `log-cleared` keeps when it happened.

Answer the request in `src/reactor.rs`. `record` writes the fact and answers in one step:

```rust
use mozaic_wit_json::{Answer, Event, U64};

use crate::me_branch_log::{Clear, ClearReply, LogCleared, Reactor, Settings, SwitchNoted};

    fn clear(&mut self, event: Event<Clear>) -> Result<Answer<ClearReply>, String> {
        let cleared = LogCleared { at: U64(event.ts) };
        mozaic_reactor::record(STREAM, &event.id, Ok(cleared), ())
    }
```

Fold it, and offer the button, in `src/folds.rs`:

```rust
use mozaic_ui::{Action, Block, Row, Tone};

use crate::me_branch_log::{Fold, LogCleared, PACKAGE, SectionReply, SwitchNoted, Upcasters};

    fn log_cleared(&mut self, _event: Event<LogCleared>) -> Result<(), String> {
        self.switches.clear();
        Ok(())
    }

        // at the end of section(), before returning the blocks:
        if !self.switches.is_empty() {
            blocks.push(Block::Action(Action {
                label: "Clear".to_owned(),
                request: format!("{PACKAGE}/clear"),
                payload: "{}".to_owned(),
                strm: None,
            }));
        }
```

## 4. Test it

Fold tests read like what happens. Add one to `src/folds.rs`:

```rust
    #[test]
    fn clearing_the_log_empties_it() {
        let mut folded = mozaic_fold::folded!(Notes, crate::me_branch_log);
        folded.fold(
            "switch-noted",
            json!({"root": "/source/app", "previous": "main", "current": "notes"}),
        );
        folded.fold("log-cleared", json!({"at": "1794870000000"}));
        assert_eq!(section(&folded).as_array().unwrap().len(), 2);
    }
```

A `u64` is written as a string in JSON, so it survives JavaScript. Click **Test** on branch-log's page in Extensions (or run `mozaic test` in the extension's folder): its Your copy shows cargo's summary.

## 5. See it, then keep or share it

Save. Within a few seconds the Branch log app has a Clear button. Switch a branch, click Clear, and the log empties; restart Mozaic and it stays empty, because the fact is in the log.

Commit in the extension's folder as you go. It's your extension, so it stays in `~/.config/mozaic/extensions/branch-log/`. Had you changed one of Mozaic's extensions instead, **Offer it back…** on its page in Extensions would turn your commits into a pull request.
