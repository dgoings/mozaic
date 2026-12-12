import { Schema } from "effect"
import { F64, OptionalField, S32, U32, U64, U8, WitBool, WitString } from "@mozaic/wit-json"
import { ContentRef } from "./mozaic_common.ts"
import { BarItem, Block, ChoiceOption, Entry, FieldAttachment, Here, Item, MenuGroup, Percent, Printed, Progress, Seconds, Selection, Step, StreamItem } from "./mozaic_ui.ts"

export { ContentRef }

export { BarItem, Block, ChoiceOption, Entry, FieldAttachment, Here, Item, MenuGroup, Percent, Printed, Progress, Seconds, Selection, Step, StreamItem }

export const Attachment = Schema.Struct({
  command: WitString,
  exitCode: OptionalField(S32),
  lines: U32,
  cut: U32,
  output: ContentRef,
})
export type Attachment = typeof Attachment.Type

export const Excerpt = Schema.Struct({
  path: WitString,
  firstLine: OptionalField(U32),
  lastLine: OptionalField(U32),
  text: OptionalField(ContentRef),
  source: OptionalField(WitString),
})
export type Excerpt = typeof Excerpt.Type

export const Picture = Schema.Struct({
  name: WitString,
  mime: WitString,
  image: ContentRef,
})
export type Picture = typeof Picture.Type

export const ConfigChoice = Schema.Struct({
  value: WitString,
  name: WitString,
  description: OptionalField(WitString),
  group: OptionalField(WitString),
})
export type ConfigChoice = typeof ConfigChoice.Type

export const ConfigSelect = Schema.Struct({
  current: WitString,
  choices: Schema.Array(ConfigChoice),
})
export type ConfigSelect = typeof ConfigSelect.Type

export const ConfigValue = Schema.Union([
  Schema.TaggedStruct("select", ConfigSelect.fields),
  Schema.TaggedStruct("boolean", { value: WitBool }),
])
export type ConfigValue = typeof ConfigValue.Type

export const ConfigOption = Schema.Struct({
  id: WitString,
  name: WitString,
  description: OptionalField(WitString),
  category: OptionalField(WitString),
  value: ConfigValue,
})
export type ConfigOption = typeof ConfigOption.Type

export const ConfigSet = Schema.Union([
  Schema.TaggedStruct("choice", { value: WitString }),
  Schema.TaggedStruct("boolean", { value: WitBool }),
])
export type ConfigSet = typeof ConfigSet.Type

export const Cost = Schema.Struct({
  amount: F64,
  currency: WitString,
})
export type Cost = typeof Cost.Type

export const Usage = Schema.Struct({
  used: U64,
  size: U64,
  cost: OptionalField(Cost),
})
export type Usage = typeof Usage.Type

export const FileChange = Schema.Struct({
  path: WitString,
  added: U32,
  removed: U32,
  exact: WitBool,
  patch: ContentRef,
})
export type FileChange = typeof FileChange.Type

export const Variable = Schema.Struct({
  name: WitString,
  value: WitString,
})
export type Variable = typeof Variable.Type

export const Adapter = Schema.Struct({
  npm: WitString,
  version: WitString,
  entry: WitString,
})
export type Adapter = typeof Adapter.Type

export const SessionMeta = Schema.Struct({
  allowedTools: Schema.Array(WitString),
  toolResponse: Schema.Array(WitString),
})
export type SessionMeta = typeof SessionMeta.Type

export const Provider = Schema.Struct({
  provider: WitString,
  name: WitString,
  program: WitString,
  args: Schema.Array(WitString),
  env: Schema.Array(Variable),
  agentVersion: WitString,
  adapterVersion: OptionalField(WitString),
  adapter: OptionalField(Adapter),
  meta: OptionalField(SessionMeta),
  signIn: OptionalField(WitString),
  startMode: OptionalField(WitString),
  fallback: WitBool,
  folder: OptionalField(WitString),
  place: OptionalField(WitString),
})
export type Provider = typeof Provider.Type

export const ProviderState = Schema.Literals(["preparing", "ready", "unavailable"])
export type ProviderState = typeof ProviderState.Type

export const ProviderStatus = Schema.Struct({
  provider: WitString,
  name: WitString,
  state: ProviderState,
  detail: OptionalField(WitString),
})
export type ProviderStatus = typeof ProviderStatus.Type

export const ProviderPick = Schema.Struct({
  provider: WitString,
  name: WitString,
  place: OptionalField(WitString),
})
export type ProviderPick = typeof ProviderPick.Type

export const Session = Schema.Struct({
  provider: WitString,
  sessionId: WitString,
  cwd: WitString,
  agentVersion: WitString,
  adapterVersion: OptionalField(WitString),
  mode: OptionalField(WitString),
  modes: Schema.Array(WitString),
  steering: WitBool,
  options: Schema.Array(ConfigOption),
  usage: OptionalField(Usage),
  ended: OptionalField(WitString),
  place: OptionalField(WitString),
})
export type Session = typeof Session.Type

export const ToolCall = Schema.Struct({
  id: WitString,
  title: WitString,
  kind: WitString,
  status: WitString,
  locations: Schema.Array(WitString),
  input: OptionalField(ContentRef),
  explanation: OptionalField(WitString),
  changes: Schema.Array(FileChange),
})
export type ToolCall = typeof ToolCall.Type

export const Answer = Schema.Literals(["allowed", "rejected", "cancelled"])
export type Answer = typeof Answer.Type

export const Tool = Schema.Struct({
  id: WitString,
  title: WitString,
  kind: WitString,
  status: WitString,
  locations: Schema.Array(WitString),
  input: OptionalField(ContentRef),
  output: OptionalField(ContentRef),
  explanation: OptionalField(WitString),
  answered: OptionalField(Answer),
  changes: Schema.Array(FileChange),
})
export type Tool = typeof Tool.Type

export const AskOption = Schema.Struct({
  id: WitString,
  name: WitString,
  kind: WitString,
})
export type AskOption = typeof AskOption.Type

export const Ask = Schema.Struct({
  ask: WitString,
  tool: WitString,
  title: WitString,
  options: Schema.Array(AskOption),
})
export type Ask = typeof Ask.Type

export const QuestionOption = Schema.Struct({
  label: WitString,
  description: OptionalField(WitString),
})
export type QuestionOption = typeof QuestionOption.Type

export const Question = Schema.Struct({
  question: WitString,
  tool: WitString,
  header: WitString,
  text: WitString,
  many: WitBool,
  options: Schema.Array(QuestionOption),
})
export type Question = typeof Question.Type

export const QuestionReply = Schema.Struct({
  picked: Schema.Array(WitString),
  other: OptionalField(WitString),
})
export type QuestionReply = typeof QuestionReply.Type

export const QuestionAnswer = Schema.Union([
  Schema.TaggedStruct("answered", QuestionReply.fields),
  Schema.TaggedStruct("skipped", {}),
  Schema.TaggedStruct("cancelled", {}),
])
export type QuestionAnswer = typeof QuestionAnswer.Type

export const TurnQuestion = Schema.Struct({
  question: Question,
  answer: OptionalField(QuestionAnswer),
})
export type TurnQuestion = typeof TurnQuestion.Type

export const Part = Schema.Union([
  Schema.TaggedStruct("text", { value: WitString }),
  Schema.TaggedStruct("tool", { value: WitString }),
  Schema.TaggedStruct("steered", { value: WitString }),
  Schema.TaggedStruct("subagent", { value: WitString }),
])
export type Part = typeof Part.Type

export const TurnStatus = Schema.Literals(["running", "finished", "interrupted"])
export type TurnStatus = typeof TurnStatus.Type

export const SubagentState = Schema.Literals(["running", "waiting", "done", "failed", "stopped", "unknown"])
export type SubagentState = typeof SubagentState.Type

export const SessionDownHow = Schema.Literals(["ended", "stopped", "failed"])
export type SessionDownHow = typeof SessionDownHow.Type

export const SessionState = Schema.Literals(["live", "stopped", "ended", "failed"])
export type SessionState = typeof SessionState.Type

export const SessionRow = Schema.Struct({
  strm: WitString,
  panel: WitString,
  workspace: WitString,
  provider: WitString,
  providerName: WitString,
  place: OptionalField(WitString),
  state: SessionState,
  since: U64,
  reason: OptionalField(WitString),
  cost: OptionalField(Cost),
})
export type SessionRow = typeof SessionRow.Type

export const MemoryReading = Schema.Struct({
  strm: WitString,
  rssKb: U64,
  localOnly: WitBool,
})
export type MemoryReading = typeof MemoryReading.Type

export const MidWork = Schema.Struct({
  tool: OptionalField(WitString),
  subagents: U32,
  asking: OptionalField(WitString),
  carryingOn: WitBool,
})
export type MidWork = typeof MidWork.Type

export const Subagent = Schema.Struct({
  sessionId: WitString,
  strm: WitString,
  title: WitString,
  role: OptionalField(WitString),
  state: SubagentState,
  reason: OptionalField(WitString),
  lastTool: OptionalField(WitString),
  tools: U32,
  startedAt: U64,
  activeAt: U64,
  endedAt: OptionalField(U64),
})
export type Subagent = typeof Subagent.Type

export const PlanStatus = Schema.Literals(["pending", "inProgress", "completed"])
export type PlanStatus = typeof PlanStatus.Type

export const PlanEntry = Schema.Struct({
  content: WitString,
  status: PlanStatus,
})
export type PlanEntry = typeof PlanEntry.Type

export const CarryOn = Schema.Struct({
  turn: U32,
  prompt: WitString,
  byItself: WitBool,
  sendAt: OptionalField(U64),
})
export type CarryOn = typeof CarryOn.Type

export const Touched = Schema.Struct({
  paths: Schema.Array(WitString),
  inputs: Schema.Array(ContentRef),
})
export type Touched = typeof Touched.Type

export const AgentListed = Schema.Struct({
  terminal: WitString,
  name: WitString,
  folder: WitString,
  workspace: WitString,
  workspaceName: WitString,
  here: WitBool,
  state: WitString,
})
export type AgentListed = typeof AgentListed.Type

export const ThreadQuestion = Schema.Struct({
  thread: WitString,
  strm: WitString,
  author: WitString,
  place: WitString,
  quote: WitString,
  text: WitString,
  reply: WitBool,
})
export type ThreadQuestion = typeof ThreadQuestion.Type

export const ThreadAgent = Schema.Struct({
  terminal: WitString,
  name: WitString,
  folder: WitString,
})
export type ThreadAgent = typeof ThreadAgent.Type

export const OwedAnswer = Schema.Struct({
  terminal: WitString,
  name: WitString,
  seq: U64,
  request: WitString,
  startedAt: U64,
})
export type OwedAnswer = typeof OwedAnswer.Type

export const OfferedCommand = Schema.Struct({
  name: WitString,
  description: WitString,
  hint: OptionalField(WitString),
})
export type OfferedCommand = typeof OfferedCommand.Type

export const Turn = Schema.Struct({
  turn: U32,
  seq: U64,
  prompt: WitString,
  cwd: WitString,
  contextNote: OptionalField(WitString),
  attachment: OptionalField(Attachment),
  excerpts: Schema.Array(Excerpt),
  pictures: Schema.Array(Picture),
  sentBy: OptionalField(WitString),
  parts: Schema.Array(Part),
  tools: Schema.Array(Tool),
  asking: Schema.Array(Ask),
  questions: Schema.Array(TurnQuestion),
  subagents: Schema.Array(Subagent),
  status: TurnStatus,
  stopReason: OptionalField(WitString),
  durationMs: OptionalField(U64),
  startedAt: U64,
})
export type Turn = typeof Turn.Type

export const Said = Schema.Struct({
  turn: U32,
  seq: U64,
  prompt: WitString,
  texts: Schema.Array(WitString),
  status: TurnStatus,
})
export type Said = typeof Said.Type

export const AttachedExcerpt = Schema.Struct({
  key: WitString,
  excerpt: Excerpt,
})
export type AttachedExcerpt = typeof AttachedExcerpt.Type

export const AttachedPicture = Schema.Struct({
  key: WitString,
  picture: Picture,
})
export type AttachedPicture = typeof AttachedPicture.Type

export const Prompted = Schema.Literals(["started", "steered", "queued"])
export type Prompted = typeof Prompted.Type

export const ToolPart = Schema.Literals(["input", "output"])
export type ToolPart = typeof ToolPart.Type

export const SubagentPart = Schema.Literals(["prompt", "reply", "tools"])
export type SubagentPart = typeof SubagentPart.Type

export const LimitWindow = Schema.Literals(["fiveHour", "sevenDay", "sevenDayOpus", "sevenDaySonnet", "overage"])
export type LimitWindow = typeof LimitWindow.Type

export const LimitStatus = Schema.Literals(["allowed", "warning", "reached"])
export type LimitStatus = typeof LimitStatus.Type

export const LimitWarning = Schema.Literals(["first", "again"])
export type LimitWarning = typeof LimitWarning.Type

export const UsageLimit = Schema.Struct({
  window: LimitWindow,
  status: LimitStatus,
  used: OptionalField(U8),
  resetsAt: OptionalField(U64),
  resets: OptionalField(WitString),
  warned: OptionalField(LimitWarning),
  terminal: WitString,
  readAt: U64,
  read: WitString,
})
export type UsageLimit = typeof UsageLimit.Type

export const ProviderReady = Schema.Struct({
  provider: Provider,
})
export type ProviderReady = typeof ProviderReady.Type

export const ProviderChanged = Schema.Struct({
  status: ProviderStatus,
})
export type ProviderChanged = typeof ProviderChanged.Type

export const ProviderWanted = Schema.Struct({
  strm: WitString,
})
export type ProviderWanted = typeof ProviderWanted.Type

export const SessionStarted = Schema.Struct({
  provider: WitString,
  sessionId: WitString,
  cwd: WitString,
  agentVersion: WitString,
  adapterVersion: OptionalField(WitString),
  mode: OptionalField(WitString),
  modes: Schema.Array(WitString),
  steering: WitBool,
  options: Schema.Array(ConfigOption),
  place: OptionalField(WitString),
})
export type SessionStarted = typeof SessionStarted.Type

export const OptionsChanged = Schema.Struct({
  options: Schema.Array(ConfigOption),
})
export type OptionsChanged = typeof OptionsChanged.Type

export const UsageChanged = Schema.Struct({
  usage: Usage,
})
export type UsageChanged = typeof UsageChanged.Type

export const SessionFailed = Schema.Struct({
  provider: WitString,
  fallback: WitBool,
  reason: WitString,
  name: OptionalField(WitString),
})
export type SessionFailed = typeof SessionFailed.Type

export const SessionEnded = Schema.Struct({
  reason: WitString,
})
export type SessionEnded = typeof SessionEnded.Type

export const SessionStopped = Schema.Struct({
  reason: WitString,
})
export type SessionStopped = typeof SessionStopped.Type

export const SessionLive = Schema.Struct({
  strm: WitString,
  provider: WitString,
  cwd: WitString,
  panel: WitString,
  workspace: WitString,
})
export type SessionLive = typeof SessionLive.Type

export const SessionDown = Schema.Struct({
  strm: WitString,
  how: SessionDownHow,
  reason: WitString,
})
export type SessionDown = typeof SessionDown.Type

export const CommandsOffered = Schema.Struct({
  commands: Schema.Array(OfferedCommand),
})
export type CommandsOffered = typeof CommandsOffered.Type

export const ModeChanged = Schema.Struct({
  mode: WitString,
})
export type ModeChanged = typeof ModeChanged.Type

export const SessionRestarted = Schema.Struct({
  turn: U32,
  reason: WitString,
  when: WitString,
})
export type SessionRestarted = typeof SessionRestarted.Type

export const SessionLost = Schema.Struct({
  reason: WitString,
})
export type SessionLost = typeof SessionLost.Type

export const CarryOnPlanned = Schema.Struct({
  turn: U32,
  sendAt: U64,
})
export type CarryOnPlanned = typeof CarryOnPlanned.Type

export const CarryOnCancelled = Schema.Struct({
  turn: U32,
})
export type CarryOnCancelled = typeof CarryOnCancelled.Type

export const CarryOnSent = Schema.Struct({
  turn: U32,
})
export type CarryOnSent = typeof CarryOnSent.Type

export const CarryOnDismissed = Schema.Struct({
  turn: U32,
})
export type CarryOnDismissed = typeof CarryOnDismissed.Type

export const TurnStarted = Schema.Struct({
  turn: U32,
  prompt: WitString,
  cwd: WitString,
  contextNote: OptionalField(WitString),
  attachment: OptionalField(Attachment),
  excerpts: Schema.Array(Excerpt),
})
export type TurnStarted = typeof TurnStarted.Type

export const TurnOpened = Schema.Struct({
  turn: U32,
  cwd: WitString,
})
export type TurnOpened = typeof TurnOpened.Type

export const TextAdded = Schema.Struct({
  turn: U32,
  text: WitString,
})
export type TextAdded = typeof TextAdded.Type

export const Steered = Schema.Struct({
  turn: U32,
  text: WitString,
})
export type Steered = typeof Steered.Type

export const PromptQueued = Schema.Struct({
  text: WitString,
})
export type PromptQueued = typeof PromptQueued.Type

export const SendOpened = Schema.Struct({
  excerpt: OptionalField(Excerpt),
  origin: OptionalField(WitString),
  agents: Schema.Array(AgentListed),
  picked: OptionalField(WitString),
})
export type SendOpened = typeof SendOpened.Type

export const SendDone = Schema.Struct({
  text: WitString,
})
export type SendDone = typeof SendDone.Type

export const SendPicked = Schema.Struct({
  terminal: WitString,
})
export type SendPicked = typeof SendPicked.Type

export const MessageSent = Schema.Struct({
  turn: U32,
  request: WitString,
  asked: WitString,
  terminal: WitString,
  name: WitString,
  reply: WitBool,
})
export type MessageSent = typeof MessageSent.Type

export const AnswerHeard = Schema.Struct({
  request: WitString,
  name: WitString,
  tookMs: U64,
})
export type AnswerHeard = typeof AnswerHeard.Type

export const MessageReceived = Schema.Struct({
  turn: U32,
  request: WitString,
  terminal: WitString,
  name: WitString,
  reply: WitBool,
})
export type MessageReceived = typeof MessageReceived.Type

export const MessageAnswered = Schema.Struct({
  turn: U32,
})
export type MessageAnswered = typeof MessageAnswered.Type

export const ThreadAnswered = Schema.Struct({
  thread: WitString,
  strm: WitString,
  name: WitString,
  text: WitString,
})
export type ThreadAnswered = typeof ThreadAnswered.Type

export const ToolCalled = Schema.Struct({
  turn: U32,
  tool: ToolCall,
})
export type ToolCalled = typeof ToolCalled.Type

export const ToolUpdated = Schema.Struct({
  turn: U32,
  id: WitString,
  title: OptionalField(WitString),
  status: OptionalField(WitString),
  input: OptionalField(ContentRef),
  output: OptionalField(ContentRef),
  explanation: OptionalField(WitString),
  changes: OptionalField(Schema.Array(FileChange)),
})
export type ToolUpdated = typeof ToolUpdated.Type

export const PermissionAsked = Schema.Struct({
  turn: U32,
  ask: Ask,
})
export type PermissionAsked = typeof PermissionAsked.Type

export const PermissionAnswered = Schema.Struct({
  turn: U32,
  ask: WitString,
  chosen: OptionalField(WitString),
})
export type PermissionAnswered = typeof PermissionAnswered.Type

export const QuestionAsked = Schema.Struct({
  turn: U32,
  question: Question,
})
export type QuestionAsked = typeof QuestionAsked.Type

export const QuestionAnswered = Schema.Struct({
  turn: U32,
  question: WitString,
  answer: QuestionAnswer,
})
export type QuestionAnswered = typeof QuestionAnswered.Type

export const AnswerChanged = Schema.Struct({
  turn: U32,
  question: WitString,
  answer: QuestionReply,
})
export type AnswerChanged = typeof AnswerChanged.Type

export const TurnFinished = Schema.Struct({
  turn: U32,
  stopReason: WitString,
  durationMs: U64,
})
export type TurnFinished = typeof TurnFinished.Type

export const TurnInterrupted = Schema.Struct({
  turn: U32,
  reason: WitString,
})
export type TurnInterrupted = typeof TurnInterrupted.Type

export const ExcerptAttached = Schema.Struct({
  attached: AttachedExcerpt,
})
export type ExcerptAttached = typeof ExcerptAttached.Type

export const PictureAttached = Schema.Struct({
  attached: AttachedPicture,
})
export type PictureAttached = typeof PictureAttached.Type

export const PicturesSent = Schema.Struct({
  turn: U32,
  pictures: Schema.Array(Picture),
})
export type PicturesSent = typeof PicturesSent.Type

export const ExcerptDetached = Schema.Struct({
  key: WitString,
})
export type ExcerptDetached = typeof ExcerptDetached.Type

export const AttachmentsSent = Schema.Struct({
  keys: Schema.Array(WitString),
})
export type AttachmentsSent = typeof AttachmentsSent.Type

export const SubagentStarted = Schema.Struct({
  turn: U32,
  sessionId: WitString,
  strm: WitString,
  title: WitString,
  role: OptionalField(WitString),
  cwd: OptionalField(WitString),
})
export type SubagentStarted = typeof SubagentStarted.Type

export const SubagentChanged = Schema.Struct({
  sessionId: WitString,
  state: SubagentState,
  reason: OptionalField(WitString),
})
export type SubagentChanged = typeof SubagentChanged.Type

export const SubagentProgressed = Schema.Struct({
  sessionId: WitString,
  lastTool: WitString,
  tools: U32,
})
export type SubagentProgressed = typeof SubagentProgressed.Type

export const PlanUpdated = Schema.Struct({
  turn: U32,
  entries: Schema.Array(PlanEntry),
})
export type PlanUpdated = typeof PlanUpdated.Type

export const ThoughtHeard = Schema.Struct({
  turn: U32,
})
export type ThoughtHeard = typeof ThoughtHeard.Type

export const PanelOpened = Schema.Struct({
  panel: WitString,
})
export type PanelOpened = typeof PanelOpened.Type

export const AnswerMoved = Schema.Struct({
  turn: U32,
  lines: U32,
  path: WitString,
})
export type AnswerMoved = typeof AnswerMoved.Type

export const OpenedSeen = Schema.Struct({
  panels: Schema.Array(WitString),
})
export type OpenedSeen = typeof OpenedSeen.Type

export const CommandStarted = Schema.Struct({
  turn: U32,
  terminal: WitString,
  block: U64,
  command: WitString,
})
export type CommandStarted = typeof CommandStarted.Type

export const CommandFinished = Schema.Struct({
  block: U64,
  exitCode: OptionalField(S32),
  durationMs: U64,
})
export type CommandFinished = typeof CommandFinished.Type

export const ProviderChosen = Schema.Struct({
  provider: WitString,
})
export type ProviderChosen = typeof ProviderChosen.Type

export const DefaultProvider = Schema.Struct({
  provider: WitString,
})
export type DefaultProvider = typeof DefaultProvider.Type

export const ProvidersListed = Schema.Struct({
  providers: Schema.Array(ProviderPick),
  automatic: OptionalField(WitString),
})
export type ProvidersListed = typeof ProvidersListed.Type

export const AutomaticPicked = Schema.Struct({
  provider: WitString,
})
export type AutomaticPicked = typeof AutomaticPicked.Type

export const SubagentBegan = Schema.Struct({
  parent: WitString,
  sessionId: WitString,
  title: WitString,
  role: OptionalField(WitString),
})
export type SubagentBegan = typeof SubagentBegan.Type

export const LimitRead = Schema.Struct({
  limit: UsageLimit,
})
export type LimitRead = typeof LimitRead.Type

export const LimitReset = Schema.Struct({
  window: LimitWindow,
})
export type LimitReset = typeof LimitReset.Type

export const SubagentCost = Schema.Struct({
  sessionId: WitString,
  cost: Cost,
})
export type SubagentCost = typeof SubagentCost.Type

export const TextStreamed = Schema.Struct({
  key: WitString,
  offset: U32,
  text: WitString,
})
export type TextStreamed = typeof TextStreamed.Type

export const WhenShellMoves = Schema.Literals(["note", "stayPut", "newSession"])
export type WhenShellMoves = typeof WhenShellMoves.Type

export const UsageWarnings = Schema.Struct({
  warnAt: Percent,
  warnAgainAt: Percent,
  inbox: WitBool,
})
export type UsageWarnings = typeof UsageWarnings.Type

export const ToolCalls = Schema.Literals(["last", "all"])
export type ToolCalls = typeof ToolCalls.Type

export const OpenedNotice = Schema.Literals(["line", "chip"])
export type OpenedNotice = typeof OpenedNotice.Type

export const ResumeAtStart = Schema.Literals(["all", "cutOff"])
export type ResumeAtStart = typeof ResumeAtStart.Type

export const MemoryPressure = Schema.Literals(["off", "warning", "critical"])
export type MemoryPressure = typeof MemoryPressure.Type

export const LongSkillAnswers = Schema.Literals(["inAPanel", "inTheTurn"])
export type LongSkillAnswers = typeof LongSkillAnswers.Type

export const Settings = Schema.Struct({
  provider: WitString,
  whenShellMoves: WhenShellMoves,
  toolFiles: WitBool,
  toolCalls: ToolCalls,
  expandEdits: WitBool,
  explainTools: WitBool,
  quickQuestion: WitString,
  announceAfter: Seconds,
  mozaicTools: WitBool,
  quietReads: WitBool,
  nameOpenedPanels: WitBool,
  openExcerpts: WitBool,
  insideContainers: WitBool,
  tellWhenCommandsFinish: WitBool,
  usageWarnings: UsageWarnings,
  noActivityAfter: Seconds,
  openedNotice: OpenedNotice,
  longSkillAnswers: LongSkillAnswers,
  carryOnACutOffTurn: WitBool,
  carryOnAfter: Seconds,
  stopIdleAfter: Seconds,
  resumeAtStart: ResumeAtStart,
  liveSessions: U32,
  stopUnderPressure: MemoryPressure,
})
export type Settings = typeof Settings.Type

export const AgentWanted = Schema.Struct({
  cwd: WitString,
})
export type AgentWanted = typeof AgentWanted.Type

export const AgentWantedReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type AgentWantedReply = typeof AgentWantedReply.Type

export const ResumeWanted = Schema.Struct({})
export type ResumeWanted = typeof ResumeWanted.Type

export const ResumeWantedReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type ResumeWantedReply = typeof ResumeWantedReply.Type

export const Prompt = Schema.Struct({
  text: WitString,
  cwd: WitString,
  attachment: OptionalField(Attachment),
  excerpts: Schema.Array(Excerpt),
})
export type Prompt = typeof Prompt.Type

export const PromptReply = Schema.Union([Schema.TaggedStruct("ok", { value: Prompted }), Schema.TaggedStruct("err", { value: WitString })])
export type PromptReply = typeof PromptReply.Type

export const CommandMenu = Schema.Struct({
  id: WitString,
})
export type CommandMenu = typeof CommandMenu.Type

export const CommandMenuReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Array(Entry) }), Schema.TaggedStruct("err", { value: WitString })])
export type CommandMenuReply = typeof CommandMenuReply.Type

export const AskAboutCommand = Schema.Struct({
  command: WitString,
})
export type AskAboutCommand = typeof AskAboutCommand.Type

export const AskAboutCommandReply = Schema.Union([Schema.TaggedStruct("ok", { value: Prompted }), Schema.TaggedStruct("err", { value: WitString })])
export type AskAboutCommandReply = typeof AskAboutCommandReply.Type

export const NoteOpened = Schema.Struct({
  panel: WitString,
})
export type NoteOpened = typeof NoteOpened.Type

export const NoteOpenedReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type NoteOpenedReply = typeof NoteOpenedReply.Type

export const ClearOpened = Schema.Struct({
  panels: Schema.Array(WitString),
})
export type ClearOpened = typeof ClearOpened.Type

export const ClearOpenedReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type ClearOpenedReply = typeof ClearOpenedReply.Type

export const Cancel = Schema.Struct({})
export type Cancel = typeof Cancel.Type

export const CancelReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type CancelReply = typeof CancelReply.Type

export const Attach = Schema.Struct({
  selection: Selection,
})
export type Attach = typeof Attach.Type

export const AttachReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type AttachReply = typeof AttachReply.Type

export const Detach = Schema.Struct({
  key: WitString,
})
export type Detach = typeof Detach.Type

export const DetachReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type DetachReply = typeof DetachReply.Type

export const AttachPicture = Schema.Struct({
  path: WitString,
  name: OptionalField(WitString),
})
export type AttachPicture = typeof AttachPicture.Type

export const AttachPictureReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type AttachPictureReply = typeof AttachPictureReply.Type

export const AttachCapture = Schema.Struct({
  selection: Selection,
  text: WitString,
})
export type AttachCapture = typeof AttachCapture.Type

export const AttachCaptureReply = Schema.Union([Schema.TaggedStruct("ok", { value: WitString }), Schema.TaggedStruct("err", { value: WitString })])
export type AttachCaptureReply = typeof AttachCaptureReply.Type

export const TellClaude = Schema.Struct({
  selection: Selection,
  text: WitString,
})
export type TellClaude = typeof TellClaude.Type

export const TellClaudeReply = Schema.Union([Schema.TaggedStruct("ok", { value: WitString }), Schema.TaggedStruct("err", { value: WitString })])
export type TellClaudeReply = typeof TellClaudeReply.Type

export const AskAbout = Schema.Struct({
  selection: Selection,
  text: WitString,
})
export type AskAbout = typeof AskAbout.Type

export const AskAboutReply = Schema.Union([Schema.TaggedStruct("ok", { value: WitString }), Schema.TaggedStruct("err", { value: WitString })])
export type AskAboutReply = typeof AskAboutReply.Type

export const AddToPrompt = Schema.Struct({
  selection: Selection,
  text: WitString,
})
export type AddToPrompt = typeof AddToPrompt.Type

export const AddToPromptReply = Schema.Union([Schema.TaggedStruct("ok", { value: WitString }), Schema.TaggedStruct("err", { value: WitString })])
export type AddToPromptReply = typeof AddToPromptReply.Type

export const CopyAsContext = Schema.Struct({
  selection: Selection,
  text: WitString,
})
export type CopyAsContext = typeof CopyAsContext.Type

export const CopyAsContextReply = Schema.Union([Schema.TaggedStruct("ok", { value: WitString }), Schema.TaggedStruct("err", { value: WitString })])
export type CopyAsContextReply = typeof CopyAsContextReply.Type

export const SendToAbout = Schema.Struct({
  selection: Selection,
  text: WitString,
})
export type SendToAbout = typeof SendToAbout.Type

export const SendToAboutReply = Schema.Union([Schema.TaggedStruct("ok", { value: WitString }), Schema.TaggedStruct("err", { value: WitString })])
export type SendToAboutReply = typeof SendToAboutReply.Type

export const OpenSendTo = Schema.Struct({
  here: OptionalField(Here),
})
export type OpenSendTo = typeof OpenSendTo.Type

export const OpenSendToReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type OpenSendToReply = typeof OpenSendToReply.Type

export const StartSendTo = Schema.Struct({
  excerpt: OptionalField(Excerpt),
  near: OptionalField(WitString),
})
export type StartSendTo = typeof StartSendTo.Type

export const StartSendToReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type StartSendToReply = typeof StartSendToReply.Type

export const PickSendTo = Schema.Struct({
  values: Schema.Array(WitString),
})
export type PickSendTo = typeof PickSendTo.Type

export const PickSendToReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type PickSendToReply = typeof PickSendToReply.Type

export const SendFromCard = Schema.Struct({
  to: WitString,
  excerpt: OptionalField(Excerpt),
  text: WitString,
  context: WitString,
})
export type SendFromCard = typeof SendFromCard.Type

export const SendFromCardReply = Schema.Union([Schema.TaggedStruct("ok", { value: WitString }), Schema.TaggedStruct("err", { value: WitString })])
export type SendFromCardReply = typeof SendFromCardReply.Type

export const SendTo = Schema.Struct({
  to: WitString,
  text: WitString,
  quote: OptionalField(WitString),
  reply: OptionalField(WitBool),
})
export type SendTo = typeof SendTo.Type

export const SendToReply = Schema.Union([Schema.TaggedStruct("ok", { value: WitString }), Schema.TaggedStruct("err", { value: WitString })])
export type SendToReply = typeof SendToReply.Type

export const Agents = Schema.Struct({})
export type Agents = typeof Agents.Type

export const AgentsReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Array(AgentListed) }), Schema.TaggedStruct("err", { value: WitString })])
export type AgentsReply = typeof AgentsReply.Type

export const AskInThread = Schema.Struct({
  question: ThreadQuestion,
  near: OptionalField(WitString),
  to: OptionalField(WitString),
})
export type AskInThread = typeof AskInThread.Type

export const AskInThreadReply = Schema.Union([Schema.TaggedStruct("ok", { value: ThreadAgent }), Schema.TaggedStruct("err", { value: WitString })])
export type AskInThreadReply = typeof AskInThreadReply.Type

export const ClaudeTarget = Schema.Struct({
  panel: WitString,
})
export type ClaudeTarget = typeof ClaudeTarget.Type

export const ClaudeTargetReply = Schema.Union([Schema.TaggedStruct("ok", { value: Item }), Schema.TaggedStruct("err", { value: WitString })])
export type ClaudeTargetReply = typeof ClaudeTargetReply.Type

export const ThreadTarget = Schema.Struct({
  panel: WitString,
  everyone: WitBool,
})
export type ThreadTarget = typeof ThreadTarget.Type

export const ThreadTargetReply = Schema.Union([Schema.TaggedStruct("ok", { value: Item }), Schema.TaggedStruct("err", { value: WitString })])
export type ThreadTargetReply = typeof ThreadTargetReply.Type

export const LinkTerminal = Schema.Struct({
  panel: WitString,
  terminal: WitString,
})
export type LinkTerminal = typeof LinkTerminal.Type

export const LinkTerminalReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type LinkTerminalReply = typeof LinkTerminalReply.Type

export const CarryOnNow = Schema.Struct({
  turn: U32,
})
export type CarryOnNow = typeof CarryOnNow.Type

export const CarryOnNowReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type CarryOnNowReply = typeof CarryOnNowReply.Type

export const CancelCarryOn = Schema.Struct({
  turn: U32,
})
export type CancelCarryOn = typeof CancelCarryOn.Type

export const CancelCarryOnReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type CancelCarryOnReply = typeof CancelCarryOnReply.Type

export const StartFresh = Schema.Struct({
  turn: U32,
})
export type StartFresh = typeof StartFresh.Type

export const StartFreshReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type StartFreshReply = typeof StartFreshReply.Type

export const RetryStart = Schema.Struct({})
export type RetryStart = typeof RetryStart.Type

export const RetryStartReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type RetryStartReply = typeof RetryStartReply.Type

export const ToolText = Schema.Struct({
  text: ContentRef,
  part: ToolPart,
})
export type ToolText = typeof ToolText.Type

export const ToolTextReply = Schema.Union([Schema.TaggedStruct("ok", { value: WitString }), Schema.TaggedStruct("err", { value: WitString })])
export type ToolTextReply = typeof ToolTextReply.Type

export const SubagentText = Schema.Struct({
  strm: WitString,
  part: SubagentPart,
})
export type SubagentText = typeof SubagentText.Type

export const SubagentTextReply = Schema.Union([Schema.TaggedStruct("ok", { value: WitString }), Schema.TaggedStruct("err", { value: WitString })])
export type SubagentTextReply = typeof SubagentTextReply.Type

export const AnswerAsk = Schema.Struct({
  ask: WitString,
  chosen: OptionalField(WitString),
})
export type AnswerAsk = typeof AnswerAsk.Type

export const AnswerAskReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type AnswerAskReply = typeof AnswerAskReply.Type

export const AnswerQuestion = Schema.Struct({
  question: WitString,
  picked: Schema.Array(WitString),
  other: WitString,
  skip: WitBool,
})
export type AnswerQuestion = typeof AnswerQuestion.Type

export const AnswerQuestionReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type AnswerQuestionReply = typeof AnswerQuestionReply.Type

export const ChangeAnswer = Schema.Struct({
  question: WitString,
  picked: Schema.Array(WitString),
  other: WitString,
})
export type ChangeAnswer = typeof ChangeAnswer.Type

export const ChangeAnswerReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type ChangeAnswerReply = typeof ChangeAnswerReply.Type

export const ChooseProvider = Schema.Struct({
  provider: WitString,
})
export type ChooseProvider = typeof ChooseProvider.Type

export const ChooseProviderReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type ChooseProviderReply = typeof ChooseProviderReply.Type

export const SetOption = Schema.Struct({
  id: WitString,
  value: ConfigSet,
})
export type SetOption = typeof SetOption.Type

export const SetOptionReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type SetOptionReply = typeof SetOptionReply.Type

export const RecentPrompts = Schema.Struct({})
export type RecentPrompts = typeof RecentPrompts.Type

export const RecentPromptsReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Array(Entry) }), Schema.TaggedStruct("err", { value: WitString })])
export type RecentPromptsReply = typeof RecentPromptsReply.Type

export const SessionOptions = Schema.Struct({})
export type SessionOptions = typeof SessionOptions.Type

export const SessionOptionsReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Array(ChoiceOption) }), Schema.TaggedStruct("err", { value: WitString })])
export type SessionOptionsReply = typeof SessionOptionsReply.Type

export const ProviderChoices = Schema.Struct({})
export type ProviderChoices = typeof ProviderChoices.Type

export const ProviderChoicesReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Array(ChoiceOption) }), Schema.TaggedStruct("err", { value: WitString })])
export type ProviderChoicesReply = typeof ProviderChoicesReply.Type

export const ProviderPicks = Schema.Struct({})
export type ProviderPicks = typeof ProviderPicks.Type

export const ProviderPicksReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Array(Entry) }), Schema.TaggedStruct("err", { value: WitString })])
export type ProviderPicksReply = typeof ProviderPicksReply.Type

export const ResolvePath = Schema.Struct({
  text: WitString,
  folder: WitString,
  turn: U32,
})
export type ResolvePath = typeof ResolvePath.Type

export const ResolvePathReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Array(WitString) }), Schema.TaggedStruct("err", { value: WitString })])
export type ResolvePathReply = typeof ResolvePathReply.Type

export const SkillMenu = Schema.Struct({
  text: WitString,
  cwd: WitString,
})
export type SkillMenu = typeof SkillMenu.Type

export const SkillMenuReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Array(MenuGroup) }), Schema.TaggedStruct("err", { value: WitString })])
export type SkillMenuReply = typeof SkillMenuReply.Type

export const Claudes = Schema.Struct({
  args: Schema.Array(WitString),
  cwd: WitString,
  colored: WitBool,
})
export type Claudes = typeof Claudes.Type

export const ClaudesReply = Schema.Union([Schema.TaggedStruct("ok", { value: Printed }), Schema.TaggedStruct("err", { value: WitString })])
export type ClaudesReply = typeof ClaudesReply.Type

export const SessionsPrinted = Schema.Struct({
  args: Schema.Array(WitString),
  cwd: WitString,
  colored: WitBool,
})
export type SessionsPrinted = typeof SessionsPrinted.Type

export const SessionsPrintedReply = Schema.Union([Schema.TaggedStruct("ok", { value: Printed }), Schema.TaggedStruct("err", { value: WitString })])
export type SessionsPrintedReply = typeof SessionsPrintedReply.Type

export const StopSession = Schema.Struct({})
export type StopSession = typeof StopSession.Type

export const StopSessionReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type StopSessionReply = typeof StopSessionReply.Type

export const EndSession = Schema.Struct({})
export type EndSession = typeof EndSession.Type

export const EndSessionReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type EndSessionReply = typeof EndSessionReply.Type

export const SessionMemory = Schema.Struct({})
export type SessionMemory = typeof SessionMemory.Type

export const SessionMemoryReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Array(MemoryReading) }), Schema.TaggedStruct("err", { value: WitString })])
export type SessionMemoryReply = typeof SessionMemoryReply.Type

export const CurrentProvider = Schema.Struct({})
export type CurrentProvider = typeof CurrentProvider.Type

export const CurrentProviderReply = Schema.NullOr(Provider)
export type CurrentProviderReply = typeof CurrentProviderReply.Type

export const Providers = Schema.Struct({})
export type Providers = typeof Providers.Type

export const ProvidersReply = Schema.Array(Provider)
export type ProvidersReply = typeof ProvidersReply.Type

export const ProviderStatuses = Schema.Struct({})
export type ProviderStatuses = typeof ProviderStatuses.Type

export const ProviderStatusesReply = Schema.Array(ProviderStatus)
export type ProviderStatusesReply = typeof ProviderStatusesReply.Type

export const StreamProvider = Schema.Struct({})
export type StreamProvider = typeof StreamProvider.Type

export const StreamProviderReply = WitString
export type StreamProviderReply = typeof StreamProviderReply.Type

export const ChosenProvider = Schema.Struct({})
export type ChosenProvider = typeof ChosenProvider.Type

export const ChosenProviderReply = WitString
export type ChosenProviderReply = typeof ChosenProviderReply.Type

export const AutomaticProvider = Schema.Struct({})
export type AutomaticProvider = typeof AutomaticProvider.Type

export const AutomaticProviderReply = Schema.NullOr(WitString)
export type AutomaticProviderReply = typeof AutomaticProviderReply.Type

export const CurrentSession = Schema.Struct({})
export type CurrentSession = typeof CurrentSession.Type

export const CurrentSessionReply = Schema.NullOr(Session)
export type CurrentSessionReply = typeof CurrentSessionReply.Type

export const StoppedSession = Schema.Struct({})
export type StoppedSession = typeof StoppedSession.Type

export const StoppedSessionReply = Schema.NullOr(WitString)
export type StoppedSessionReply = typeof StoppedSessionReply.Type

export const OfferedCommands = Schema.Struct({})
export type OfferedCommands = typeof OfferedCommands.Type

export const OfferedCommandsReply = Schema.Array(OfferedCommand)
export type OfferedCommandsReply = typeof OfferedCommandsReply.Type

export const LastTurns = Schema.Struct({
  count: U32,
})
export type LastTurns = typeof LastTurns.Type

export const LastTurnsReply = Schema.Array(Turn)
export type LastTurnsReply = typeof LastTurnsReply.Type

export const TurnFiles = Schema.Struct({
  turn: U32,
})
export type TurnFiles = typeof TurnFiles.Type

export const TurnFilesReply = Touched
export type TurnFilesReply = typeof TurnFilesReply.Type

export const Items = Schema.Struct({
  count: U32,
})
export type Items = typeof Items.Type

export const ItemsReply = Schema.Array(StreamItem)
export type ItemsReply = typeof ItemsReply.Type

export const RunSteps = Schema.Struct({
  seq: U64,
  run: U32,
})
export type RunSteps = typeof RunSteps.Type

export const RunStepsReply = Schema.Array(Step)
export type RunStepsReply = typeof RunStepsReply.Type

export const SessionBar = Schema.Struct({})
export type SessionBar = typeof SessionBar.Type

export const SessionBarReply = Schema.Array(BarItem)
export type SessionBarReply = typeof SessionBarReply.Type

export const Attached = Schema.Struct({})
export type Attached = typeof Attached.Type

export const AttachedReply = Schema.Array(FieldAttachment)
export type AttachedReply = typeof AttachedReply.Type

export const AttachedExcerpts = Schema.Struct({})
export type AttachedExcerpts = typeof AttachedExcerpts.Type

export const AttachedExcerptsReply = Schema.Array(AttachedExcerpt)
export type AttachedExcerptsReply = typeof AttachedExcerptsReply.Type

export const AttachedPictures = Schema.Struct({})
export type AttachedPictures = typeof AttachedPictures.Type

export const AttachedPicturesReply = Schema.Array(AttachedPicture)
export type AttachedPicturesReply = typeof AttachedPicturesReply.Type

export const Prompts = Schema.Struct({})
export type Prompts = typeof Prompts.Type

export const PromptsReply = Schema.Array(WitString)
export type PromptsReply = typeof PromptsReply.Type

export const Busy = Schema.Struct({})
export type Busy = typeof Busy.Type

export const BusyReply = WitBool
export type BusyReply = typeof BusyReply.Type

export const WouldCutOff = Schema.Struct({})
export type WouldCutOff = typeof WouldCutOff.Type

export const WouldCutOffReply = Schema.NullOr(MidWork)
export type WouldCutOffReply = typeof WouldCutOffReply.Type

export const LatestSaid = Schema.Struct({})
export type LatestSaid = typeof LatestSaid.Type

export const LatestSaidReply = Schema.NullOr(Said)
export type LatestSaidReply = typeof LatestSaidReply.Type

export const SaidAt = Schema.Struct({
  seq: U64,
})
export type SaidAt = typeof SaidAt.Type

export const SaidAtReply = Schema.NullOr(Said)
export type SaidAtReply = typeof SaidAtReply.Type

export const Subagents = Schema.Struct({})
export type Subagents = typeof Subagents.Type

export const SubagentsReply = Schema.Array(Subagent)
export type SubagentsReply = typeof SubagentsReply.Type

export const CarryingOn = Schema.Struct({
  now: U64,
})
export type CarryingOn = typeof CarryingOn.Type

export const CarryingOnReply = Schema.NullOr(CarryOn)
export type CarryingOnReply = typeof CarryingOnReply.Type

export const SendCard = Schema.Struct({})
export type SendCard = typeof SendCard.Type

export const SendCardReply = Schema.Array(Block)
export type SendCardReply = typeof SendCardReply.Type

export const SendCardKey = Schema.Struct({})
export type SendCardKey = typeof SendCardKey.Type

export const SendCardKeyReply = Schema.NullOr(WitString)
export type SendCardKeyReply = typeof SendCardKeyReply.Type

export const AnswerDue = Schema.Struct({
  turn: U32,
})
export type AnswerDue = typeof AnswerDue.Type

export const AnswerDueReply = Schema.NullOr(OwedAnswer)
export type AnswerDueReply = typeof AnswerDueReply.Type

export const QueuedPrompts = Schema.Struct({})
export type QueuedPrompts = typeof QueuedPrompts.Type

export const QueuedPromptsReply = Schema.Array(WitString)
export type QueuedPromptsReply = typeof QueuedPromptsReply.Type

export const ClaudeState = Schema.Struct({})
export type ClaudeState = typeof ClaudeState.Type

export const ClaudeStateReply = Schema.NullOr(Progress)
export type ClaudeStateReply = typeof ClaudeStateReply.Type

export const Plan = Schema.Struct({})
export type Plan = typeof Plan.Type

export const PlanReply = Schema.Array(Block)
export type PlanReply = typeof PlanReply.Type

export const Running = Schema.Struct({})
export type Running = typeof Running.Type

export const RunningReply = Schema.Array(Block)
export type RunningReply = typeof RunningReply.Type

export const CommandsRunning = Schema.Struct({})
export type CommandsRunning = typeof CommandsRunning.Type

export const CommandsRunningReply = Schema.Array(CommandStarted)
export type CommandsRunningReply = typeof CommandsRunningReply.Type

export const AskedQuestion = Schema.Struct({
  question: WitString,
})
export type AskedQuestion = typeof AskedQuestion.Type

export const AskedQuestionReply = Schema.NullOr(TurnQuestion)
export type AskedQuestionReply = typeof AskedQuestionReply.Type

export const ToolLines = Schema.Struct({
  count: U32,
})
export type ToolLines = typeof ToolLines.Type

export const ToolLinesReply = Schema.Array(WitString)
export type ToolLinesReply = typeof ToolLinesReply.Type

export const UsageLimits = Schema.Struct({})
export type UsageLimits = typeof UsageLimits.Type

export const UsageLimitsReply = Schema.Array(UsageLimit)
export type UsageLimitsReply = typeof UsageLimitsReply.Type

export const ClaudeUsage = Schema.Struct({})
export type ClaudeUsage = typeof ClaudeUsage.Type

export const ClaudeUsageReply = Schema.Array(Block)
export type ClaudeUsageReply = typeof ClaudeUsageReply.Type

export const UsageStatus = Schema.Struct({})
export type UsageStatus = typeof UsageStatus.Type

export const UsageStatusReply = Schema.NullOr(Item)
export type UsageStatusReply = typeof UsageStatusReply.Type

export const Sessions = Schema.Struct({})
export type Sessions = typeof Sessions.Type

export const SessionsReply = Schema.Array(SessionRow)
export type SessionsReply = typeof SessionsReply.Type

export const facts = {
  "mozaic:agent/provider-ready": ProviderReady,
  "mozaic:agent/provider-changed": ProviderChanged,
  "mozaic:agent/provider-wanted": ProviderWanted,
  "mozaic:agent/session-started": SessionStarted,
  "mozaic:agent/options-changed": OptionsChanged,
  "mozaic:agent/usage-changed": UsageChanged,
  "mozaic:agent/session-failed": SessionFailed,
  "mozaic:agent/session-ended": SessionEnded,
  "mozaic:agent/session-stopped": SessionStopped,
  "mozaic:agent/session-live": SessionLive,
  "mozaic:agent/session-down": SessionDown,
  "mozaic:agent/commands-offered": CommandsOffered,
  "mozaic:agent/mode-changed": ModeChanged,
  "mozaic:agent/session-restarted": SessionRestarted,
  "mozaic:agent/session-lost": SessionLost,
  "mozaic:agent/carry-on-planned": CarryOnPlanned,
  "mozaic:agent/carry-on-cancelled": CarryOnCancelled,
  "mozaic:agent/carry-on-sent": CarryOnSent,
  "mozaic:agent/carry-on-dismissed": CarryOnDismissed,
  "mozaic:agent/turn-started": TurnStarted,
  "mozaic:agent/turn-opened": TurnOpened,
  "mozaic:agent/text-added": TextAdded,
  "mozaic:agent/steered": Steered,
  "mozaic:agent/prompt-queued": PromptQueued,
  "mozaic:agent/send-opened": SendOpened,
  "mozaic:agent/send-done": SendDone,
  "mozaic:agent/send-picked": SendPicked,
  "mozaic:agent/message-sent": MessageSent,
  "mozaic:agent/answer-heard": AnswerHeard,
  "mozaic:agent/message-received": MessageReceived,
  "mozaic:agent/message-answered": MessageAnswered,
  "mozaic:agent/thread-answered": ThreadAnswered,
  "mozaic:agent/tool-called": ToolCalled,
  "mozaic:agent/tool-updated": ToolUpdated,
  "mozaic:agent/permission-asked": PermissionAsked,
  "mozaic:agent/permission-answered": PermissionAnswered,
  "mozaic:agent/question-asked": QuestionAsked,
  "mozaic:agent/question-answered": QuestionAnswered,
  "mozaic:agent/answer-changed": AnswerChanged,
  "mozaic:agent/turn-finished": TurnFinished,
  "mozaic:agent/turn-interrupted": TurnInterrupted,
  "mozaic:agent/excerpt-attached": ExcerptAttached,
  "mozaic:agent/picture-attached": PictureAttached,
  "mozaic:agent/pictures-sent": PicturesSent,
  "mozaic:agent/excerpt-detached": ExcerptDetached,
  "mozaic:agent/attachments-sent": AttachmentsSent,
  "mozaic:agent/subagent-started": SubagentStarted,
  "mozaic:agent/subagent-changed": SubagentChanged,
  "mozaic:agent/subagent-progressed": SubagentProgressed,
  "mozaic:agent/plan-updated": PlanUpdated,
  "mozaic:agent/thought-heard": ThoughtHeard,
  "mozaic:agent/panel-opened": PanelOpened,
  "mozaic:agent/answer-moved": AnswerMoved,
  "mozaic:agent/opened-seen": OpenedSeen,
  "mozaic:agent/command-started": CommandStarted,
  "mozaic:agent/command-finished": CommandFinished,
  "mozaic:agent/provider-chosen": ProviderChosen,
  "mozaic:agent/default-provider": DefaultProvider,
  "mozaic:agent/providers-listed": ProvidersListed,
  "mozaic:agent/automatic-picked": AutomaticPicked,
  "mozaic:agent/subagent-began": SubagentBegan,
  "mozaic:agent/limit-read": LimitRead,
  "mozaic:agent/limit-reset": LimitReset,
  "mozaic:agent/subagent-cost": SubagentCost,
} as const

export const live = {
  "mozaic:agent/text-streamed": TextStreamed,
} as const

export const requests = {
  "mozaic:agent/agent-wanted": { payload: AgentWanted, reply: AgentWantedReply },
  "mozaic:agent/resume-wanted": { payload: ResumeWanted, reply: ResumeWantedReply },
  "mozaic:agent/prompt": { payload: Prompt, reply: PromptReply },
  "mozaic:agent/command-menu": { payload: CommandMenu, reply: CommandMenuReply },
  "mozaic:agent/ask-about-command": { payload: AskAboutCommand, reply: AskAboutCommandReply },
  "mozaic:agent/note-opened": { payload: NoteOpened, reply: NoteOpenedReply },
  "mozaic:agent/clear-opened": { payload: ClearOpened, reply: ClearOpenedReply },
  "mozaic:agent/cancel": { payload: Cancel, reply: CancelReply },
  "mozaic:agent/attach": { payload: Attach, reply: AttachReply },
  "mozaic:agent/detach": { payload: Detach, reply: DetachReply },
  "mozaic:agent/attach-picture": { payload: AttachPicture, reply: AttachPictureReply },
  "mozaic:agent/attach-capture": { payload: AttachCapture, reply: AttachCaptureReply },
  "mozaic:agent/tell-claude": { payload: TellClaude, reply: TellClaudeReply },
  "mozaic:agent/ask-about": { payload: AskAbout, reply: AskAboutReply },
  "mozaic:agent/add-to-prompt": { payload: AddToPrompt, reply: AddToPromptReply },
  "mozaic:agent/copy-as-context": { payload: CopyAsContext, reply: CopyAsContextReply },
  "mozaic:agent/send-to-about": { payload: SendToAbout, reply: SendToAboutReply },
  "mozaic:agent/open-send-to": { payload: OpenSendTo, reply: OpenSendToReply },
  "mozaic:agent/start-send-to": { payload: StartSendTo, reply: StartSendToReply },
  "mozaic:agent/pick-send-to": { payload: PickSendTo, reply: PickSendToReply },
  "mozaic:agent/send-from-card": { payload: SendFromCard, reply: SendFromCardReply },
  "mozaic:agent/send-to": { payload: SendTo, reply: SendToReply },
  "mozaic:agent/agents": { payload: Agents, reply: AgentsReply },
  "mozaic:agent/ask-in-thread": { payload: AskInThread, reply: AskInThreadReply },
  "mozaic:agent/claude-target": { payload: ClaudeTarget, reply: ClaudeTargetReply },
  "mozaic:agent/thread-target": { payload: ThreadTarget, reply: ThreadTargetReply },
  "mozaic:agent/link-terminal": { payload: LinkTerminal, reply: LinkTerminalReply },
  "mozaic:agent/carry-on-now": { payload: CarryOnNow, reply: CarryOnNowReply },
  "mozaic:agent/cancel-carry-on": { payload: CancelCarryOn, reply: CancelCarryOnReply },
  "mozaic:agent/start-fresh": { payload: StartFresh, reply: StartFreshReply },
  "mozaic:agent/retry-start": { payload: RetryStart, reply: RetryStartReply },
  "mozaic:agent/tool-text": { payload: ToolText, reply: ToolTextReply },
  "mozaic:agent/subagent-text": { payload: SubagentText, reply: SubagentTextReply },
  "mozaic:agent/answer-ask": { payload: AnswerAsk, reply: AnswerAskReply },
  "mozaic:agent/answer-question": { payload: AnswerQuestion, reply: AnswerQuestionReply },
  "mozaic:agent/change-answer": { payload: ChangeAnswer, reply: ChangeAnswerReply },
  "mozaic:agent/choose-provider": { payload: ChooseProvider, reply: ChooseProviderReply },
  "mozaic:agent/set-option": { payload: SetOption, reply: SetOptionReply },
  "mozaic:agent/recent-prompts": { payload: RecentPrompts, reply: RecentPromptsReply },
  "mozaic:agent/session-options": { payload: SessionOptions, reply: SessionOptionsReply },
  "mozaic:agent/provider-choices": { payload: ProviderChoices, reply: ProviderChoicesReply },
  "mozaic:agent/provider-picks": { payload: ProviderPicks, reply: ProviderPicksReply },
  "mozaic:agent/resolve-path": { payload: ResolvePath, reply: ResolvePathReply },
  "mozaic:agent/skill-menu": { payload: SkillMenu, reply: SkillMenuReply },
  "mozaic:agent/claudes": { payload: Claudes, reply: ClaudesReply },
  "mozaic:agent/sessions-printed": { payload: SessionsPrinted, reply: SessionsPrintedReply },
  "mozaic:agent/stop-session": { payload: StopSession, reply: StopSessionReply },
  "mozaic:agent/end-session": { payload: EndSession, reply: EndSessionReply },
  "mozaic:agent/session-memory": { payload: SessionMemory, reply: SessionMemoryReply },
} as const

export const queries = {
  "mozaic:agent/current-provider": { args: CurrentProvider, reply: CurrentProviderReply },
  "mozaic:agent/providers": { args: Providers, reply: ProvidersReply },
  "mozaic:agent/provider-statuses": { args: ProviderStatuses, reply: ProviderStatusesReply },
  "mozaic:agent/stream-provider": { args: StreamProvider, reply: StreamProviderReply },
  "mozaic:agent/chosen-provider": { args: ChosenProvider, reply: ChosenProviderReply },
  "mozaic:agent/automatic-provider": { args: AutomaticProvider, reply: AutomaticProviderReply },
  "mozaic:agent/current-session": { args: CurrentSession, reply: CurrentSessionReply },
  "mozaic:agent/stopped-session": { args: StoppedSession, reply: StoppedSessionReply },
  "mozaic:agent/offered-commands": { args: OfferedCommands, reply: OfferedCommandsReply },
  "mozaic:agent/last-turns": { args: LastTurns, reply: LastTurnsReply },
  "mozaic:agent/turn-files": { args: TurnFiles, reply: TurnFilesReply },
  "mozaic:agent/items": { args: Items, reply: ItemsReply },
  "mozaic:agent/run-steps": { args: RunSteps, reply: RunStepsReply },
  "mozaic:agent/session-bar": { args: SessionBar, reply: SessionBarReply },
  "mozaic:agent/attached": { args: Attached, reply: AttachedReply },
  "mozaic:agent/attached-excerpts": { args: AttachedExcerpts, reply: AttachedExcerptsReply },
  "mozaic:agent/attached-pictures": { args: AttachedPictures, reply: AttachedPicturesReply },
  "mozaic:agent/prompts": { args: Prompts, reply: PromptsReply },
  "mozaic:agent/busy": { args: Busy, reply: BusyReply },
  "mozaic:agent/would-cut-off": { args: WouldCutOff, reply: WouldCutOffReply },
  "mozaic:agent/latest-said": { args: LatestSaid, reply: LatestSaidReply },
  "mozaic:agent/said-at": { args: SaidAt, reply: SaidAtReply },
  "mozaic:agent/subagents": { args: Subagents, reply: SubagentsReply },
  "mozaic:agent/carrying-on": { args: CarryingOn, reply: CarryingOnReply },
  "mozaic:agent/send-card": { args: SendCard, reply: SendCardReply },
  "mozaic:agent/send-card-key": { args: SendCardKey, reply: SendCardKeyReply },
  "mozaic:agent/answer-due": { args: AnswerDue, reply: AnswerDueReply },
  "mozaic:agent/queued-prompts": { args: QueuedPrompts, reply: QueuedPromptsReply },
  "mozaic:agent/claude-state": { args: ClaudeState, reply: ClaudeStateReply },
  "mozaic:agent/plan": { args: Plan, reply: PlanReply },
  "mozaic:agent/running": { args: Running, reply: RunningReply },
  "mozaic:agent/commands-running": { args: CommandsRunning, reply: CommandsRunningReply },
  "mozaic:agent/asked-question": { args: AskedQuestion, reply: AskedQuestionReply },
  "mozaic:agent/tool-lines": { args: ToolLines, reply: ToolLinesReply },
  "mozaic:agent/usage-limits": { args: UsageLimits, reply: UsageLimitsReply },
  "mozaic:agent/claude-usage": { args: ClaudeUsage, reply: ClaudeUsageReply },
  "mozaic:agent/usage-status": { args: UsageStatus, reply: UsageStatusReply },
  "mozaic:agent/sessions": { args: Sessions, reply: SessionsReply },
} as const
