import type { Message } from "./acp.ts"
import type { Asked } from "./policy.ts"
import type { Side } from "./sandbox.ts"

export const CARD_PREFIX = "ds9-"
export const SAID_NO = "The person at the Mac said no."
export const NO_ANSWER = "The person at the Mac didn't answer, so Mozaic didn't run it."
export const TOO_LONG = "That is too long to show the person at the Mac in full, so Mozaic won't ask them to run it."
export const OPEN_LINE = "Its network is open, so what it reads can leave this Mac."
const SHOWN = 2000
const ACT_SHOWN = 64 * 1024
const MAX_ITEMS = 50
const DEPTH = 4
const TARGET = 40
const DESCRIPTION = 120

export type Place = { box: string; side: Side | null; network: string | null }
export type Asking = Asked & { description: string }
export type Chosen = "once" | "session" | "no" | "unanswered"
export type Card = { update: string; request: string }

type Fields = Record<string, unknown>
type Phrase = { says: string; where: boolean }

const PHRASES: Record<string, Phrase> = {
  terminal_command_output: { says: "read the output of a command", where: true },
  terminal_commands: { says: "read the commands you ran", where: true },
  terminal_cwd: { says: "read which folder is open", where: true },
  terminal_busy: { says: "see whether a command is running", where: true },
  terminal_ports: { says: "read which ports are open", where: true },
  terminal_run: { says: "run a command", where: true },
  terminal_stop_process: { says: "stop a process", where: true },
  agent_last_turns: { says: "read your conversation with Claude", where: true },
  agent_prompts: { says: "read the prompts you sent Claude", where: true },
  agent_current_session: { says: "read which Claude session runs", where: true },
  agent_prompt: { says: "send Claude a prompt", where: true },
  ask_and_run_ask: { says: "ask Claude something", where: true },
  ask_and_run_run: { says: "run a command", where: true },
  workspace_list_panels: { says: "read the names of your panels", where: false },
  workspace_workspaces: { says: "read the names of your workspaces", where: false },
  mozaic_settings: { says: "read your settings", where: false },
  mozaic_commands: { says: "read the commands ⌘P offers", where: false },
  mozaic_run_command: { says: "run one of ⌘P's commands", where: false },
}

const fields = (value: unknown): Fields | null =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Fields) : null

export const isCardId = (id: unknown): boolean => typeof id === "string" && id.startsWith(CARD_PREFIX)

export function namesCard(m: Message): boolean {
  const params = fields(m.params)
  return (
    isCardId(m.id) || isCardId(fields(params?.update)?.toolCallId) || isCardId(fields(params?.toolCall)?.toolCallId)
  )
}

export function plain(text: string, most: number): string {
  const flat = text
    .replace(/[\p{Cc}\p{Cf}\u2028\u2029]+/gu, " ")
    .replace(/\s+/g, " ")
    .trim()
  return flat.length > most ? `${flat.slice(0, most)}…` : flat
}

const sideName = (side: Side | null): string => (side === "cloud" ? " (cloud)" : side === "local" ? " (laptop)" : "")

export function sentence(place: Place, asking: Asking): string {
  const who = `${place.box}${sideName(place.side)}`
  const where = asking.target === null ? " in this terminal" : ` in your terminal “${plain(asking.target, TARGET)}”`
  const phrase = PHRASES[asking.name]
  if (phrase) return `${who} wants to ${phrase.says}${phrase.where || asking.target !== null ? where : ""}`
  const what = plain(asking.description.split("\n")[0] ?? "", DESCRIPTION)
  const described = what ? ` (“${what}”)` : ""
  return `${who} wants to use Mozaic's ${plain(asking.name, 80)}${described}${asking.target === null ? "" : where}`
}

export function shown(value: unknown, depth = 0): unknown {
  if (typeof value === "string")
    return value.length <= SHOWN ? value : `${value.slice(0, SHOWN)}… (cut: ${value.length} characters in all)`
  if (value === null || typeof value !== "object") return value
  if (depth >= DEPTH) return "… (cut)"
  if (Array.isArray(value)) {
    const items = value.slice(0, MAX_ITEMS).map((item) => shown(item, depth + 1))
    if (value.length > MAX_ITEMS) items.push(`… (cut: ${value.length} items in all)`)
    return items
  }
  const entries = Object.entries(value as Fields)
  const out: Fields = Object.fromEntries(
    entries.slice(0, MAX_ITEMS).map(([key, item]) => [key, shown(item, depth + 1)]),
  )
  if (entries.length > MAX_ITEMS) out["…"] = `cut: ${entries.length} fields in all`
  return out
}

function argumentsFor(asking: Asking): unknown {
  if (!asking.act) return shown(asking.args)
  return (JSON.stringify(asking.args) ?? "").length <= ACT_SHOWN ? asking.args : null
}

const options = (remember: boolean): Fields[] => [
  { optionId: "allow-once", name: "Allow once", kind: "allow_once" },
  ...(remember ? [{ optionId: "allow-session", name: "Allow for this session", kind: "allow_always" }] : []),
  { optionId: "reject", name: "Reject", kind: "reject_once" },
]

export function card(id: string, sessionId: string, place: Place, asking: Asking): Card | null {
  const given = argumentsFor(asking)
  if (given === null) return null
  const lines = [sentence(place, asking)]
  if (place.network !== "restricted") lines.push(OPEN_LINE)
  const toolCall = {
    toolCallId: id,
    title: lines.join("\n"),
    kind: asking.act ? "execute" : "read",
    status: "pending",
    rawInput: { description: lines.join(" "), tool: asking.name, arguments: given },
  }
  const update = { sessionId, update: { sessionUpdate: "tool_call", ...toolCall } }
  return {
    update: JSON.stringify({ jsonrpc: "2.0", method: "session/update", params: update }),
    request: JSON.stringify({
      jsonrpc: "2.0",
      id,
      method: "session/request_permission",
      params: { sessionId, toolCall, options: options(asking.remember) },
    }),
  }
}

export const settled = (id: string, sessionId: string, allowed: boolean): string =>
  JSON.stringify({
    jsonrpc: "2.0",
    method: "session/update",
    params: {
      sessionId,
      update: { sessionUpdate: "tool_call_update", toolCallId: id, status: allowed ? "completed" : "failed" },
    },
  })

export function chosen(reply: Message, remember: boolean): Chosen {
  const outcome = fields(fields(reply.result)?.outcome)
  if (outcome?.outcome !== "selected") return "unanswered"
  if (outcome.optionId === "allow-once") return "once"
  if (outcome.optionId === "allow-session" && remember) return "session"
  return "no"
}

const DECIDED: Record<Chosen, string> = {
  once: "allowed {} once",
  session: "allowed {} for this session",
  no: "said no to {}",
  unanswered: "didn't answer about {}",
}

export const decided = (answer: Chosen, name: string): string => `the person ${DECIDED[answer].replace("{}", name)}`
