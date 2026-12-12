import { Schema } from "effect"
import { OptionalField, U32, WitBool, WitString } from "@mozaic/wit-json"
import { Block, Item, Selection } from "./mozaic_ui.ts"

export { Block, Item, Selection }

export const Comment = Schema.Struct({
  author: WitString,
  agent: WitBool,
  text: WitString,
})
export type Comment = typeof Comment.Type

export const Thread = Schema.Struct({
  id: WitString,
  quote: WitString,
  line: OptionalField(U32),
  resolved: WitBool,
  comments: Schema.Array(Comment),
  agent: OptionalField(WitString),
  agentName: OptionalField(WitString),
  place: OptionalField(WitString),
  answering: WitBool,
  unread: WitBool,
})
export type Thread = typeof Thread.Type

export const ThreadStarted = Schema.Struct({
  quote: WitString,
  line: OptionalField(U32),
  author: WitString,
  text: WitString,
})
export type ThreadStarted = typeof ThreadStarted.Type

export const ThreadReplied = Schema.Struct({
  thread: WitString,
  comment: Comment,
})
export type ThreadReplied = typeof ThreadReplied.Type

export const ThreadAsked = Schema.Struct({
  thread: WitString,
  terminal: WitString,
  name: WitString,
  place: WitString,
})
export type ThreadAsked = typeof ThreadAsked.Type

export const ThreadSeen = Schema.Struct({
  thread: WitString,
})
export type ThreadSeen = typeof ThreadSeen.Type

export const ThreadResolved = Schema.Struct({
  thread: WitString,
})
export type ThreadResolved = typeof ThreadResolved.Type

export const ThreadReopened = Schema.Struct({
  thread: WitString,
})
export type ThreadReopened = typeof ThreadReopened.Type

export const AgentsOffered = Schema.Literals(["thisWorkspace", "everyAgent"])
export type AgentsOffered = typeof AgentsOffered.Type

export const Settings = Schema.Struct({
  yourName: WitString,
  inbox: WitBool,
  agents: AgentsOffered,
})
export type Settings = typeof Settings.Type

export const StartThread = Schema.Struct({
  selection: Selection,
  text: WitString,
})
export type StartThread = typeof StartThread.Type

export const StartThreadReply = Schema.Union([Schema.TaggedStruct("ok", { value: WitString }), Schema.TaggedStruct("err", { value: WitString })])
export type StartThreadReply = typeof StartThreadReply.Type

export const ReplyThread = Schema.Struct({
  thread: WitString,
  text: WitString,
})
export type ReplyThread = typeof ReplyThread.Type

export const ReplyThreadReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type ReplyThreadReply = typeof ReplyThreadReply.Type

export const SeeThread = Schema.Struct({
  thread: WitString,
})
export type SeeThread = typeof SeeThread.Type

export const SeeThreadReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type SeeThreadReply = typeof SeeThreadReply.Type

export const ClaudeTarget = Schema.Struct({
  panel: WitString,
})
export type ClaudeTarget = typeof ClaudeTarget.Type

export const ClaudeTargetReply = Schema.Union([Schema.TaggedStruct("ok", { value: Item }), Schema.TaggedStruct("err", { value: WitString })])
export type ClaudeTargetReply = typeof ClaudeTargetReply.Type

export const LinkTerminal = Schema.Struct({
  panel: WitString,
  terminal: WitString,
})
export type LinkTerminal = typeof LinkTerminal.Type

export const LinkTerminalReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type LinkTerminalReply = typeof LinkTerminalReply.Type

export const ResolveThread = Schema.Struct({
  thread: WitString,
})
export type ResolveThread = typeof ResolveThread.Type

export const ResolveThreadReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type ResolveThreadReply = typeof ResolveThreadReply.Type

export const ReopenThread = Schema.Struct({
  thread: WitString,
})
export type ReopenThread = typeof ReopenThread.Type

export const ReopenThreadReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type ReopenThreadReply = typeof ReopenThreadReply.Type

export const Threads = Schema.Struct({})
export type Threads = typeof Threads.Type

export const ThreadsReply = Schema.Array(Thread)
export type ThreadsReply = typeof ThreadsReply.Type

export const ThreadCard = Schema.Struct({
  thread: WitString,
})
export type ThreadCard = typeof ThreadCard.Type

export const ThreadCardReply = Schema.Array(Block)
export type ThreadCardReply = typeof ThreadCardReply.Type

export const facts = {
  "mozaic:threads/thread-started": ThreadStarted,
  "mozaic:threads/thread-replied": ThreadReplied,
  "mozaic:threads/thread-asked": ThreadAsked,
  "mozaic:threads/thread-seen": ThreadSeen,
  "mozaic:threads/thread-resolved": ThreadResolved,
  "mozaic:threads/thread-reopened": ThreadReopened,
} as const

export const requests = {
  "mozaic:threads/start-thread": { payload: StartThread, reply: StartThreadReply },
  "mozaic:threads/reply-thread": { payload: ReplyThread, reply: ReplyThreadReply },
  "mozaic:threads/see-thread": { payload: SeeThread, reply: SeeThreadReply },
  "mozaic:threads/claude-target": { payload: ClaudeTarget, reply: ClaudeTargetReply },
  "mozaic:threads/link-terminal": { payload: LinkTerminal, reply: LinkTerminalReply },
  "mozaic:threads/resolve-thread": { payload: ResolveThread, reply: ResolveThreadReply },
  "mozaic:threads/reopen-thread": { payload: ReopenThread, reply: ReopenThreadReply },
} as const

export const queries = {
  "mozaic:threads/threads": { args: Threads, reply: ThreadsReply },
  "mozaic:threads/thread-card": { args: ThreadCard, reply: ThreadCardReply },
} as const
