# Spike 2: a sandboxed agent reaching back to Mozaic

Date: 2026-12-07. Branch: `deckard-spike` (throwaway). Code: `extensions/ds9/carrier/`. It builds on [spike 1](1-sandbox-session.md).

## Answer

**Carry MCP over the same pipe as the session. It needs no change to the daemon, the host or `wit/reactor.wit`, and it is built and working.**

An agent in a DS9 sandbox, local or cloud, listed Mozaic's 33 read tools, read the workspace, and, after a person clicked Allow on the Mac, ran a command in the Mac's terminal.

![The approval card on the Mac](approval-on-the-mac.png)

## How it works

The carrier from spike 1 already sits between Mozaic's agent extension and the adapter in the sandbox, and every message passes through it. It does three more things:

1. **It rewrites the MCP servers.** The agent extension gives each session two servers, `mozaic` (reads) and `mozaic-act` (acts), as a command on the Mac with the daemon's socket and the terminal's id. The carrier keeps those and gives the sandbox a small shim command in their place.
2. **It runs the real servers on the Mac.** When Claude starts a shim in the sandbox, the shim joins the session's holder, and its messages travel over the session's link, marked as a second channel. The carrier starts the real `mozaic mcp reads` or `mozaic mcp acts` on the Mac and passes the messages both ways.
3. **It asks before an act.** A call to a tool on a gated server (`mozaic-act` unless set otherwise) is held. The carrier sends Mozaic an ordinary ACP permission request, which shows as the usual approval card, titled "From the sandbox …" with the tool and its arguments. Allow passes the call on. Reject answers the sandbox with an error, and the call never reaches the Mac.

The sandbox gets no socket, port, token or address. All it has is a pipe that the Mac opened.

## The ways compared

| Way | Daemon change | Laptop asleep | Cloud | Notes |
|---|---|---|---|---|
| **1. MCP over the session's pipe** (recommended, built) | None | Tool calls wait, then go on when the link is back | Same as local | The Mac opens the link. Nothing listens anywhere |
| 2. A relay on the tailnet: a helper on the Mac serves `mozaic mcp` on a tailnet port | None, but a new listener on the Mac | Calls fail | Needs the tailnet layer in the sandbox, which DS9 has only on the laptop | Anything on the tailnet can reach the port, so it needs a token. Against D80's "no port, no token" |
| 3. The daemon listens on TCP or HTTP | **Yes** | Calls fail | Needs a route to the Mac | D146 already turned this down for needing a port and a token |
| 4. A Mozaic or T3 server inside the sandbox, linked like the T3 kit | **Yes, large**: the daemon runs only on macOS, and Mozaic has no linked environments | Works alone, but it is a second Mozaic | Works | It would be a new product, not a reach-back |
| 5. An SSH reverse forward of the daemon's socket into the sandbox | None | Calls fail | Needs SSH into the sandbox | Hands the sandbox the whole daemon protocol, not only MCP, so it cannot be limited |

Way 1 wins because the Mac starts every connection, the carrier sees every call and can refuse it, and it behaves the same for a local and a cloud sandbox.

## The questions

### Which ways need a change to the daemon, the host or `wit/reactor.wit`?

Only ways 3 and 4. **The recommended way needs none, so there is no issue to open.** The carrier is a program that the agent extension already starts as its provider, and `mozaic mcp` is used as it is.

One change in the agent extension would help, and it is free to make: let a provider say which MCP servers a session gets and whether each asks first. Today the carrier decides by rewriting the session's first message.

### What may a sandboxed agent do in Mozaic?

The sandbox isolates the agent, and it runs in Bypass permissions, so nothing inside it asks. Whatever crosses the pipe is the only check.

- **Acts (`mozaic-act`) undo the isolation unless a person approves each one.** `terminal_run` runs any command on the Mac. Others prompt other agents, open panels and change settings. The prototype offers acts only when the `tools` setting lists them, and then asks for every call. Keep both.
- **Reads (`mozaic`) are not harmless.** `terminal_command_output`, `terminal_commands`, `agent_last_turns` and `mozaic_settings` give the sandbox what is on your screen and in your sessions, and a sandbox with an open network can send it anywhere. The prototype offers every read without asking. For real use, offer a short list by default (workspace, panels, catalog) and ask for the rest, or offer reads only to a sandbox with a restricted network.
- **The approval is made on the Mac**, by the carrier, outside the sandbox. The agent cannot skip it or answer it.
- **The card should say more.** It names the sandbox and the tool with its arguments as JSON. A sentence in plain words, and "always allow this tool for this sandbox", are design choices for you (see below).

### What happens to the link when the laptop sleeps, or the sandbox moves to the cloud?

- **Sleep:** the tool servers are processes on the Mac, children of the carrier, and they stay up while the link is down. A call made while the Mac sleeps waits in the holder and is passed on when the link is back. A call the Mac had already answered is sent again from the holder's record, not run again. A long sleep may run into Claude's own tool timeout. Not measured.
- **Cloud:** nothing differs. The cloud session in spike 1's test called a Mozaic tool right after two link cuts.
- **A move** (`ds9 move`) stops the sandbox's processes, so the holder is lost, and the session resumes on the other side with new shims. Not tried.

## What was tried

| Check | Result |
|---|---|
| Local sandbox lists and calls `mozaic` read tools from a Mozaic panel | Works: 33 tools, read the workspace and panels |
| Cloud sandbox calls a read tool after two link cuts | Works |
| Local sandbox calls `mozaic-act` `terminal_run`, person allows | The card showed, and the command ran in the Mac's terminal |
| A gated call, rejected (with a stand-in tool server and a scripted client) | The sandbox got an error, and the tool never ran on the Mac |

## Unsettled choices for you

1. **Which reads are offered without asking.** (a) A short safe list, ask for the rest. Recommended. (b) All reads, as now. (c) None unless the sandbox's network is restricted.
2. **What the approval card says.** (a) The sandbox's name and a plain sentence built from the tool's description. Recommended. (b) The tool and its JSON arguments, as now.
3. **Remembering an answer.** (a) Ask every time. Recommended for acts. (b) "Always allow this tool for this sandbox." (c) "Always allow for this session."
4. **Where the choice of tools lives.** (a) A setting on each sandbox or session. Recommended, once sessions pick their own provider. (b) One global setting, as now.

## What is still missing

- The limits on reads above. Today every read is offered.
- MCP resources and notifications were not checked, only tool lists and calls.
- A move between the laptop and the cloud.
- Tests. The carrier and holder have none.
- The `tell-when-commands-finish` notes and other things the agent extension sends a session work as they are, but paths in them are the Mac's.
