# Spike 1: a DS9 sandbox agent session in a Mozaic panel

Date: 2026-12-07. Branch: `deckard-spike` (throwaway). Code: `extensions/ds9/`.

## Answer

**It works, for a local sandbox and for a cloud one.** A Claude session that runs inside a DS9 sandbox shows in a Mozaic terminal panel like a local one: the prompt, the tool calls and the answer.

**A turn survives the link dropping**, when a small holder program keeps the adapter running inside the sandbox. Without the holder the turn is lost, though the session can be resumed.

**A real laptop sleep was not tried.** I stood in for it by killing the link, and by freezing every laptop-side process for 4 minutes. You need to run the real test (see "The real sleep test").

| | Local sandbox | Cloud sandbox |
|---|---|---|
| Session shows in a Mozaic panel | Yes | Yes |
| Carrier | `sbx exec -i` | `sbx --cloud exec -i` |
| Link cut twice mid-turn, with the holder | Turn finished, nothing lost | Turn finished, nothing lost |
| Laptop side frozen 4 minutes mid-turn | Not tried | Turn finished in the cloud, caught up 2 s after the thaw |
| Real sleep | Not tried. DS9's docs say the sandbox stops about 30 s after sleep, so expect a resume, not a live turn | Not tried |

![A cloud session after two link cuts](cloud-session-after-two-cuts.png)

## The questions

### Which command carries the adapter's input and output?

- **Local:** `sbx exec -i <box> <adapter>`.
- **Cloud:** `sbx --cloud exec -i <box> <adapter>`.
- `ds9 exec` does not work as it is: it closes the command's input. DS9 could grow an `exec --stdin`, but `sbx` is already on the laptop and does the job.

A full ACP session (initialize, new session, a prompt with a tool call) ran through both, in about 5 to 7 seconds.

### What breaks when the pipe drops, and can the session resume?

With the adapter run directly through `sbx exec -i`:

- **Local:** the adapter and the running tool die within seconds. The sandbox stops about 30 seconds later, because nothing is attached.
- **Cloud:** the adapter dies. The tool's own process is orphaned and runs on, but nobody reads its result.
- **Both:** the turn in flight is lost. The session's history is kept in the sandbox, and `session/load` brought it back: Claude knew the command had been interrupted.

With the holder (what the prototype does):

- A holder program in the sandbox starts the adapter and keeps every line it writes, numbered.
- A carrier program on the laptop is the process Mozaic starts. It attaches to the holder through `sbx exec -i`. When the link drops it attaches again and asks for the lines after the last one it got. Lines Mozaic wrote meanwhile are sent again from the last one the holder got.
- Mozaic never sees the drop. The carrier stays alive, so the session and the turn go on.
- In the cloud the holder is started with `ds9 exec --detach`, through Docker's API, so nothing on the laptop holds it.

If the holder itself is gone (the sandbox stopped), the carrier exits, Mozaic records that the agent's process stopped, and the next prompt would resume the session. That last step was not tried inside Mozaic.

### What has to change in the agent extension?

Nothing had to change for the prototype. A new extension, `ds9`, offers a provider named `ds9` whose program is the carrier, and the agent's existing Provider setting picks it. For real use:

1. **A provider for each session.** Today one setting picks the provider for every session, so the test window ran sandbox sessions only. This is the change that lets a local and a sandbox session run side by side. It is in the agent extension, so it needs no issue.
2. **The session's folder.** The agent sends the terminal's folder on the Mac as the session's folder. That path does not exist in the sandbox. The carrier rewrites it to `/home/agent/workspace`. The agent should ask the provider for the folder instead.
3. **A failed start says nothing.** When the `ds9` provider's session failed to start, the panel showed nothing and the prompt stayed queued. Only the `claude` extension reacts to a failed start.
4. **Ending a session.** The host kills the carrier with SIGKILL, so the carrier cannot tell the holder to stop. The holder ends itself after 30 minutes with no carrier. The agent should close the process's input first, which the carrier already treats as "stop".
5. **Paths in tool calls** are sandbox paths. Mozaic's file links and diffs point at files that are not on the Mac.
6. **Mozaic's MCP servers** are given as paths on the Mac. Spike 2 covers them.

### Does the session need Claude Code signed in inside the sandbox?

No extra sign-in. Docker's proxy adds `sbx`'s stored sign-in to each request, so the sandbox holds no token. The adapter's own Claude Code worked that way too.

Two things the sandbox does need:

- **Node and the adapter.** The claude kit has neither. The carrier installs Node 22 and `claude-agent-acp` 0.115.0 into `~/.mozaic` on first use (6 to 20 seconds). This belongs in a DS9 kit.
- **A new enough Claude Code.** The cloud kit has Claude Code 2.1.306 and the local one 2.1.337. The adapter refuses to pass MCP servers to anything older than 2.1.328, so the cloud session failed to start. The prototype uses the Claude Code bundled with the adapter (2.1.333) on both sides.

## Other things found

- **The sandbox runs in Bypass permissions.** The kit sets it, so Mozaic is never asked to approve a tool. That is right inside a sandbox, and it matters for spike 2.
- **The cost shown is odd.** The panel showed $0.73 after one short turn. Not looked into.
- **A cloud sandbox stops at its time limit** (8 hours unless given, 24 at most). DS9 renews it only when an agent run starts or when the sweep sees a run. The holder is a detached run, so the sweep counts it and keeps renewing.
- **The carrier needs the real home folder** to find `sbx`'s sign-in. In the test window, where `HOME` is a temp folder, it reads the home folder from the user record.

## What is still missing

- The real sleep test, below.
- A provider for each session, and the other agent changes above.
- The carrier and holder as real code with tests. They are about 350 lines of JavaScript with none.
- A kit, so a sandbox arrives with Node, the adapter and the holder.
- A check that the link is alive. After a long sleep the connection may hang without closing. The carrier only reconnects when `sbx` exits.
- Choosing the sandbox for a session, and making one. Today the sandbox's name is a setting.
- Getting the project into the sandbox (`ds9 create --upload` or `--repo`) and the work back out.
- Resuming after the holder is lost, tried inside Mozaic.

## The real sleep test

```
cd /tmp/mozaic-wt-deckard-spike/extensions/ds9/carrier
ds9 create --agent claude --cloud --ttl 2h --name ds9-sleep-test
node acp-client.mjs /tmp "Write a script that prints a line every second for 5 minutes, run it in the foreground with a 10 minute timeout, and tell me its last line." \
  node carrier.mjs ds9-sleep-test cloud
```

Close the lid for a few minutes once the tool call starts, then open it. It passed if the answer arrives with the last line. `/tmp/mozaic-ds9-carrier.log` says how often the link dropped. Then `ds9 rm ds9-sleep-test --cloud --force`.

## How to run the prototype

In the worktree, with its exports set:

```
scripts/heavy scripts/loop ds9
SPIKE_BOX=<sandbox> SPIKE_CLOUD=1 SPIKE_OUT=/tmp/out scripts/heavy scripts/window extensions/ds9/carrier/window-steps.ts
```

Or in a running Mozaic: set Settings, DS9, Sandbox, and pick `ds9` as the agent's provider.
