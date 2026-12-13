# Running work in a sandbox

The [ds9](https://github.com/dgoings/mozaic-ds9) extension, which you add with `mozaic ext add https://github.com/dgoings/mozaic-ds9`, runs a terminal's Claude in one of your DS9 sandboxes, on your Mac or in the cloud, while the terminal's shell stays on your Mac. Other extensions can ask it to run work in a sandbox, make one, move one between your Mac and the cloud, bring its work back, and remove it. This page says what it offers, what it records, what a sandboxed agent may do in Mozaic, and what your extension must not assume.

The names here are the ones in [`wit/ds9.wit`](https://github.com/dgoings/mozaic-ds9/blob/main/wit/ds9.wit). If this page and that file differ, the file is right.

Read this first: so far the extension has been exercised only against a stand-in for the `ds9` command (`tests/fixtures/ds9/` in its repository), not against DS9 itself. The requests, facts, and policy below are what the code does, and its tests pass against that stand-in. How DS9 really behaves, in particular how a move to the cloud treats a running conversation and whether Claude is signed in in a cloud sandbox, is unproven until a real run is recorded. Treat it that way in what you build.

## What it offers

All of these are requests on ds9's stream, `deckard:ds9`, except the queries, which read.

### Run work in a sandbox

`run-in-sandbox` takes a `sandbox-work` and answers with the stream of the terminal it opened:

```wit
record sandbox-work {
  prompt: string,
  sandbox: option<string>,
  spec: option<sandbox-spec>,
  workspace: option<string>,
}
```

With `sandbox` named, it opens a terminal whose Claude runs in that sandbox and sends the prompt. With `spec` and no `sandbox`, it makes a sandbox first and sends the prompt once the sandbox is ready. Give one or the other. The answer is only the terminal's stream: read what Claude did with [agent](../../extensions/agent)'s `last-turns` query or its turn facts, as [Getting an agent to do work](deckard-components.md#getting-an-agent-to-do-work) describes. `workspace` names the workspace to open the terminal in; left out, it is the one in front.

A sandbox runs at most 3 terminals with Claude working at once. A fourth is refused with a line saying to wait for one to finish.

### Make one

`make-sandbox` takes a `sandbox-spec` and answers with the sandbox's name once it is ready for Claude:

```wit
record sandbox-spec {
  folder: string,
  name: option<string>,
  side: option<side>,
  network: option<network>,
}
```

`folder` is a full path. Left out, `name` is `ds9-`, the folder's name, and five letters or digits; a name is `ds9-` then lowercase letters, digits and `-`, at most 39 characters. `side` is `laptop` or `cloud`, and left out it is the `create-on` setting. `network` is `open` or `restricted`, and left out it is what the folder's `.ds9/sandbox.json` says, else open.

A folder that is a clean checkout of a pushed GitHub branch is cloned from GitHub. Any other folder is uploaded, every file in it, ignored ones too, and its `.env` files go with it. Mozaic won't do either silently for you in two cases: an upload, or any sandbox in the cloud, opens the New sandbox form and waits up to 30 minutes for the person to confirm it. A clone onto this Mac starts without asking.

Making a sandbox takes minutes, so the answer comes later. If your extension outlives a reload while it waits, it hears the end as a `sandbox-made` or `make-failed` fact. Mozaic makes at most 3 sandboxes at once and has at most 3 forms waiting for the person; past either it refuses with a line saying to wait.

`new-sandbox` and `start-new-sandbox` open the form for a terminal's folder. They are for the window, not for another extension to fill in on the person's behalf.

### Move one

`move-sandbox` takes `name`, `to` (`laptop` or `cloud`) and `now`:

```wit
move-sandbox: func(name: string, to: side, now: bool) -> result<_, string>;
```

With `now` false and Claude working in the sandbox, the move waits and starts when Claude finishes (a `move-planned` fact). With `now` true it starts at once and cuts the turn. The request answers once the move has started or is planned, not when it ends: hear the end as `move-finished` or `move-failed`. A move is backed up first. Mozaic starts at most 2 moves at once. `cancel-move` cancels one that still waits.

`use-copy` is for a move that didn't finish: it starts the copy on one `side` and uses it from then on. The other copy is kept.

### Bring work back and remove

`bring-back` takes a sandbox's name and answers with where its work went. A sandbox cloned from GitHub goes onto a new branch `ds9/<name>` in the folder it was made from (`ds9/<name>-2` and on when that branch has other work). An uploaded sandbox gives a new patch file under Mozaic's data folder. Nothing already in your working tree changes. At most 2 sandboxes are brought back at once.

`remove-sandbox` takes the name and removes the sandbox, ending the Claude sessions in it first. A sandbox cloned from GitHub goes through `ds9 rm`, which pushes its work first and refuses if it can't. An uploaded sandbox is never removed by Mozaic: it refuses, unless the work was brought back after Claude's last turn, and then says where the work is and the command you or the person runs themselves.

### Start, stop, list

`start-sandbox` and `stop-sandbox` start and stop a sandbox where it is, keeping its files. `refresh` lists your sandboxes again.

### Queries

- `sandboxes` answers every sandbox as `ds9 ls` last listed it: `name`, `side`, `state`, `network`, `agent`, `stops-at` and `stops-soon` for a cloud one.
- `provider-sandbox` takes a provider id such as `ds9/ds9-api-k3x9q`, the one agent uses for a sandbox's Claude, and answers that sandbox, or nothing for a provider that isn't one. It tells you where an agent session runs.
- `moves` answers each sandbox's latest move, and `work-of` what Mozaic knows of a sandbox's work. They exist for ds9's own reactor, but you may read them.

## Facts worth listening to

Name the ones you want in your extension's `interface reacts`, and import ds9 optionally, so your extension still loads without it. ds9 itself does the same for agent's facts:

```wit
interface reacts {
  use mozaic:agent/facts@0.14.0.{
    provider-wanted, session-started, session-ended, session-failed, turn-started, turn-finished, turn-interrupted
  };
  use mozaic:canvas/facts@0.7.0.{sections-arranged};
}
```

Yours might read `use deckard:ds9/facts@0.1.0.{sandbox-made, move-finished, move-failed};`.

| Fact | Means |
|---|---|
| `sandboxes-listed` | `ds9 ls` listed sandboxes that differ from last time |
| `listing-failed` | `ds9 ls` couldn't list them, with a `reason` |
| `sandbox-used`, `sandbox-left` | a terminal's Claude session started or ended in a sandbox |
| `terminal-working` | Claude in a sandbox started or stopped working in a terminal |
| `sandbox-failed` | Claude couldn't start in a sandbox, with a `reason` |
| `make-started`, `sandbox-made`, `make-failed` | making a sandbox began, ended well, or failed |
| `work-brought-back`, `bring-back-failed` | its work reached this Mac (`kind` is `branch`, `patch`, or `nothing`), or couldn't |
| `sandbox-removed`, `remove-refused` | DS9 removed it, or Mozaic or DS9 wouldn't |
| `move-asked`, `move-planned`, `move-canceled` | a move waits for the person, waits for Claude, or won't happen |
| `move-started`, `move-finished`, `move-failed` | a move began, ended (with `interrupted` runs and DS9's `warnings`), or didn't |
| `sign-in-checked` | after a move, Claude in the sandbox was asked for a one-word reply; `ok` says it answered |
| `copy-chosen` | after a move that didn't finish, the person picked a copy |

`move-failed` says how the sandbox was left in `state`: `refused` (DS9 moved nothing), `both-kept` (it failed after copying), `unsure` (it may have happened), or `no-backup` (the backup on the way back failed and nothing moved). In every case no copy was removed.

There is no fact for a cloud sandbox reaching its time limit. It shows as a changed `state` in `sandboxes-listed` and on the `sandboxes` query, and the carrier then answers the sandbox's prompts at once with a line saying it stopped at its time limit and to start it in Sandboxes. A sandbox's job facts, `job-started` and `job-ended`, belong to ds9; ignore them.

Facts carry names, states, and DS9's own words, never what Claude was asked or said.

## What a sandboxed agent may do in Mozaic

A sandbox lends its Claude a few of Mozaic's tools over a link to your Mac. The sandbox's Claude runs without permission prompts of its own, so every call is judged on your Mac by the ds9 carrier, in [`carrier/src/policy.ts`](https://github.com/dgoings/mozaic-ds9/blob/main/carrier/src/policy.ts), before it reaches anything. In plain terms:

- Never offered, and a call is refused: tools that change settings or presets (`mozaic_change_setting`, `mozaic_apply_preset`).
- Free to read: the tools in ds9's `reads-without-asking` setting, which by default are `catalog_installed` and `catalog_about`. Memory, Todo, and Agenda tools can never be on that list, whatever it says.
- Asks first: every other tool that only reads. The person sees a card and may allow it for that session. A tool counts as reading when your `mozaic.toml` marks it `reads = true`.
- Needs a setting: tools that change things are not offered at all until the person turns on `offer-acts` (off by default). Then every call asks, with Allow once or Reject, and is never remembered.
- Always asks, with no remembering: any call that names a terminal, stream, or panel other than the session's own, through an argument such as `terminal`, `stream`, `panel`, or `beside`.
- Records never cross: Mozaic's resources are not offered, and a read of one is an error.

So marking your tool `reads = true` doesn't make it free to a sandboxed agent. Write your tool knowing the person may be asked about every call. A card names the sandbox and its side, and says when the sandbox's network is open, which means what it reads can leave your Mac.

## What you must not assume

- **A move cuts a running turn.** With `now` true, the turn Claude was in is cut. The session carries on in the same conversation afterwards, and the cut-off prompt is answered with a line saying the sandbox moved while the turn ran and to ask Claude to carry on. `move-finished` says how many runs it cut in `interrupted`. If you need a turn to finish, ask `move-sandbox` with `now` false and wait for `move-finished`.
- **A move to the cloud waits for the person.** A cloud sandbox costs money while it runs, so `move-sandbox` to the cloud opens a confirmation on the sandbox's row and in Needs you, and waits up to 30 minutes. If nobody confirms, the request ends with an error and a `move-canceled` fact. At most 3 such confirmations wait at once. A move to the laptop doesn't ask.
- **Mozaic never stops a cloud sandbox.** Only DS9's time limit does, set by the `cloud-ttl` setting (`8h` unless changed) when a sandbox is made or moved there. Mozaic warns the person 30 minutes before it, and offers Move to the laptop. `stop-sandbox` stops one only when something asks it to.
- **An upload sandbox is never removed by Mozaic.** DS9 removes one only with `--force`, which Mozaic never passes, to a move or to a remove.
- **`remove-sandbox` never forces.** It refuses and says why when the work is not known to be safe: for a GitHub clone, when `ds9 rm` can't push its backup; for an upload, always, as above. A refusal arrives as an error and a `remove-refused` fact. Leave the sandbox as it is and tell the person.
- **Nothing is removed by a failed move.** A failed or unclear move keeps both copies. Don't remove one to tidy up.
- **Requests take time.** Making, moving, bringing back, and removing run `ds9` as detached jobs that may take minutes, so a reply can come long after the request and a Mozaic restart in between is normal. Hear the end as a fact rather than holding a call open.
- **Caps.** At most 3 sandboxes are being made, 2 moving, and 2 having work brought back at once; at most 3 terminals work in one sandbox, 3 New sandbox forms and 3 move confirmations wait. Past a cap the request fails at once with a line saying to wait.
- **The machine needs `node` on its PATH and the `ds9` command to work.** The `ds9-command` setting names the command; without `node`, a sandbox won't start and the reason says so.

## Where to read more

The extension's [`ABOUT.md`](https://github.com/dgoings/mozaic-ds9/blob/main/ABOUT.md) says what it does for the person using it. For the patterns around it, see [Building a component like Control, Memory, or Agenda](deckard-components.md), especially [what stays out of facts, settings, and logs](deckard-components.md#what-stays-out-of-facts-settings-and-logs) and [bounded work](deckard-components.md#bounded-work-and-a-stop-for-everything).
