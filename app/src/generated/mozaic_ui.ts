import { Schema } from "effect"
import { F64, OptionalField, S32, U16, U32, U64, U8, WitBool, WitString } from "@mozaic/wit-json"

export const RequestName = WitString.pipe(Schema.brand("RequestName"))
export type RequestName = typeof RequestName.Type

export const QueryName = WitString.pipe(Schema.brand("QueryName"))
export type QueryName = typeof QueryName.Type

export const SettingName = WitString.pipe(Schema.brand("SettingName"))
export type SettingName = typeof SettingName.Type

export const BoolSetting = WitString.pipe(Schema.brand("BoolSetting"))
export type BoolSetting = typeof BoolSetting.Type

export const Tone = Schema.Literals(["ok", "warn", "bad", "info", "idle"])
export type Tone = typeof Tone.Type

export const Row = Schema.Struct({
  tone: OptionalField(Tone),
  label: WitString,
  detail: OptionalField(WitString),
  panel: OptionalField(WitString),
  at: OptionalField(U64),
})
export type Row = typeof Row.Type

export const Action = Schema.Struct({
  label: WitString,
  request: WitString,
  payload: WitString,
  strm: OptionalField(WitString),
  confirm: OptionalField(WitString),
})
export type Action = typeof Action.Type

export const Asked = Schema.Struct({
  request: WitString,
  payload: WitString,
  field: WitString,
  placeholder: WitString,
})
export type Asked = typeof Asked.Type

export const AskAction = Schema.Struct({
  label: WitString,
  asked: Asked,
  strm: OptionalField(WitString),
})
export type AskAction = typeof AskAction.Type

export const Sent = Schema.Struct({
  request: WitString,
  payload: WitString,
})
export type Sent = typeof Sent.Type

export const SettingChange = Schema.Struct({
  key: Schema.Array(WitString),
  value: WitString,
})
export type SettingChange = typeof SettingChange.Type

export const CommandInput = Schema.Struct({
  name: WitString,
  command: WitString,
  example: OptionalField(WitString),
  text: WitString,
})
export type CommandInput = typeof CommandInput.Type

export const FieldInput = Schema.Struct({
  prefix: WitString,
  text: WitString,
})
export type FieldInput = typeof FieldInput.Type

export const SheetInput = Schema.Union([
  Schema.TaggedStruct("field", FieldInput.fields),
  Schema.TaggedStruct("command", CommandInput.fields),
  Schema.TaggedStruct("typed", { value: WitString }),
])
export type SheetInput = typeof SheetInput.Type

export const Sheet = Schema.Struct({
  title: WitString,
  request: WitString,
  payload: WitString,
  panel: WitString,
  keep: OptionalField(WitString),
  dismiss: OptionalField(WitString),
  input: OptionalField(SheetInput),
})
export type Sheet = typeof Sheet.Type

export const SubEntry = Schema.Struct({
  label: WitString,
  description: OptionalField(WitString),
  current: WitBool,
  sent: Sent,
})
export type SubEntry = typeof SubEntry.Type

export const FoldGroup = Schema.Struct({
  title: WitString,
  closed: WitBool,
})
export type FoldGroup = typeof FoldGroup.Type

export const Quiet = Schema.Union([
  Schema.TaggedStruct("menuOnly", {}),
  Schema.TaggedStruct("afterSeconds", { value: U32 }),
])
export type Quiet = typeof Quiet.Type

export const Placing = Schema.Struct({
  quiet: OptionalField(Quiet),
  section: OptionalField(WitString),
  inline: WitBool,
  hover: OptionalField(WitString),
})
export type Placing = typeof Placing.Type

export const RunState = Schema.Literals(["working", "waiting", "idle", "stopped", "done", "failed", "cancelled"])
export type RunState = typeof RunState.Type

export const Badge = Schema.Struct({
  text: WitString,
  tone: OptionalField(Tone),
  color: OptionalField(WitString),
})
export type Badge = typeof Badge.Type

export const Grouping = Schema.Literals(["asGiven", "byWorkspace", "byGroup"])
export type Grouping = typeof Grouping.Type

export const FilterChip = Schema.Struct({
  label: WitString,
  tag: WitString,
  tone: OptionalField(Tone),
  sends: OptionalField(Action),
})
export type FilterChip = typeof FilterChip.Type

export const Filter = Schema.Struct({
  placeholder: WitString,
  chips: Schema.Array(FilterChip),
  current: OptionalField(WitString),
})
export type Filter = typeof Filter.Type

export const Split = Schema.Struct({
  chosen: WitBool,
})
export type Split = typeof Split.Type

export const Pages = Schema.Struct({
  titles: Schema.Array(WitString),
  start: U32,
})
export type Pages = typeof Pages.Type

export const Banner = Schema.Struct({
  tone: Tone,
  title: WitString,
  detail: OptionalField(WitString),
  output: OptionalField(WitString),
  primary: OptionalField(Action),
  actions: Schema.Array(Action),
})
export type Banner = typeof Banner.Type

export const FoldedText = Schema.Struct({
  label: WitString,
  text: WitString,
})
export type FoldedText = typeof FoldedText.Type

export const Branch = Schema.Struct({
  request: WitString,
  payload: WitString,
  lists: OptionalField(WitString),
})
export type Branch = typeof Branch.Type

export const TreeNode = Schema.Struct({
  label: WitString,
  action: OptionalField(Action),
  branch: OptionalField(Branch),
  path: OptionalField(WitString),
  hidden: OptionalField(WitBool),
  link: OptionalField(WitBool),
  opens: OptionalField(WitString),
})
export type TreeNode = typeof TreeNode.Type

export const Tree = Schema.Struct({
  label: WitString,
  top: Branch,
  empty: OptionalField(WitString),
  panel: OptionalField(WitString),
})
export type Tree = typeof Tree.Type

export const TreeRoot = Schema.Struct({
  path: WitString,
  label: WitString,
  detail: OptionalField(WitString),
  badges: Schema.Array(Badge),
  top: Branch,
  place: OptionalField(WitString),
  strm: OptionalField(WitString),
})
export type TreeRoot = typeof TreeRoot.Type

export const FileTree = Schema.Struct({
  label: WitString,
  roots: Schema.Array(TreeRoot),
  empty: OptionalField(WitString),
  noRoots: OptionalField(WitString),
  noRootsTitle: OptionalField(WitString),
  noRootsIcon: OptionalField(WitString),
  panel: OptionalField(WitString),
  hidden: OptionalField(WitString),
  workspace: OptionalField(WitString),
  changed: OptionalField(WitString),
})
export type FileTree = typeof FileTree.Type

export const ChoiceOption = Schema.Struct({
  value: WitString,
  label: WitString,
})
export type ChoiceOption = typeof ChoiceOption.Type

export const Choice = Schema.Struct({
  label: WitString,
  options: Schema.Array(ChoiceOption),
  chosen: WitString,
  sent: OptionalField(Sent),
})
export type Choice = typeof Choice.Type

export const Code = Schema.Struct({
  text: WitString,
  language: OptionalField(WitString),
})
export type Code = typeof Code.Type

export const Streaming = Schema.Struct({
  update: WitString,
  key: WitString,
  since: U32,
})
export type Streaming = typeof Streaming.Type

export const Prose = Schema.Struct({
  text: WitString,
  folder: OptionalField(WitString),
  language: OptionalField(WitString),
  streaming: OptionalField(Streaming),
  opens: OptionalField(Sent),
})
export type Prose = typeof Prose.Type

export const Diff = Schema.Struct({
  path: WitString,
  patch: WitString,
  added: U32,
  removed: U32,
  exact: WitBool,
  folder: OptionalField(WitString),
})
export type Diff = typeof Diff.Type

export const StepButton = Schema.Struct({
  label: WitString,
  tone: Tone,
  sent: Sent,
})
export type StepButton = typeof StepButton.Type

export const StepText = Schema.Struct({
  label: WitString,
  sent: Sent,
})
export type StepText = typeof StepText.Type

export const Step = Schema.Struct({
  id: WitString,
  tone: Tone,
  chip: WitString,
  title: WitString,
  explained: OptionalField(WitString),
  note: OptionalField(WitString),
  files: Schema.Array(WitString),
  diffs: Schema.Array(Diff),
  texts: Schema.Array(StepText),
  answers: Schema.Array(StepButton),
  open: WitBool,
  opened: OptionalField(Schema.Array(WitString)),
  agentName: OptionalField(WitString),
})
export type Step = typeof Step.Type

export const ShownSteps = Schema.Literals(["last", "all"])
export type ShownSteps = typeof ShownSteps.Type

export const StepTuning = Schema.Struct({
  shown: OptionalField(WitString),
  explain: OptionalField(WitString),
  expand: OptionalField(WitString),
  files: OptionalField(WitString),
})
export type StepTuning = typeof StepTuning.Type

export const FoldedRun = Schema.Struct({
  summary: WitString,
  count: U32,
  query: WitString,
  args: WitString,
})
export type FoldedRun = typeof FoldedRun.Type

export const Steps = Schema.Struct({
  items: Schema.Array(Step),
  folder: OptionalField(WitString),
  one: WitString,
  many: WitString,
  tuning: StepTuning,
  folded: OptionalField(FoldedRun),
})
export type Steps = typeof Steps.Type

export const Toggle = Schema.Struct({
  label: WitString,
  on: WitBool,
  description: OptionalField(WitString),
  sent: Sent,
})
export type Toggle = typeof Toggle.Type

export const PickOption = Schema.Struct({
  value: WitString,
  label: WitString,
  description: OptionalField(WitString),
})
export type PickOption = typeof PickOption.Type

export const Picks = Schema.Struct({
  options: Schema.Array(PickOption),
  many: WitBool,
})
export type Picks = typeof Picks.Type

export const PickList = Schema.Struct({
  label: OptionalField(WitString),
  picks: Picks,
  chosen: Schema.Array(WitString),
  sent: Sent,
})
export type PickList = typeof PickList.Type

export const FormInput = Schema.Union([
  Schema.TaggedStruct("line", { value: WitString }),
  Schema.TaggedStruct("lines", { value: WitString }),
  Schema.TaggedStruct("choice", { value: Schema.Array(ChoiceOption) }),
  Schema.TaggedStruct("picks", Picks.fields),
  Schema.TaggedStruct("removable", {}),
])
export type FormInput = typeof FormInput.Type

export const FormField = Schema.Struct({
  name: WitString,
  label: WitString,
  input: FormInput,
  value: WitString,
  segmented: OptionalField(WitBool),
})
export type FormField = typeof FormField.Type

export const ButtonOff = Schema.Struct({
  request: WitString,
  field: WitString,
  value: WitString,
  why: WitString,
})
export type ButtonOff = typeof ButtonOff.Type

export const Form = Schema.Struct({
  fields: Schema.Array(FormField),
  buttons: Schema.Array(Action),
  off: OptionalField(Schema.Array(ButtonOff)),
  preview: OptionalField(Action),
})
export type Form = typeof Form.Type

export const Fact = Schema.Struct({
  label: WitString,
  value: WitString,
  tone: OptionalField(Tone),
  quoted: OptionalField(WitBool),
  detail: OptionalField(FoldedText),
  was: OptionalField(WitString),
  change: OptionalField(Form),
})
export type Fact = typeof Fact.Type

export const Facts = Schema.Struct({
  title: WitString,
  facts: Schema.Array(Fact),
  rows: OptionalField(WitBool),
})
export type Facts = typeof Facts.Type

export const Money = Schema.Struct({
  amount: F64,
  currency: WitString,
})
export type Money = typeof Money.Type

export const CostLine = Schema.Struct({
  label: WitString,
  cost: Money,
})
export type CostLine = typeof CostLine.Type

export const Meter = Schema.Struct({
  used: U64,
  size: U64,
  cost: OptionalField(Money),
  breakdown: OptionalField(Schema.Array(CostLine)),
})
export type Meter = typeof Meter.Type

export const Does = Schema.Union([
  Schema.TaggedStruct("request", Sent.fields),
  Schema.TaggedStruct("ask", Asked.fields),
  Schema.TaggedStruct("link", { value: WitString }),
  Schema.TaggedStruct("copy", { value: WitString }),
  Schema.TaggedStruct("copyAnswer", Sent.fields),
  Schema.TaggedStruct("panel", { value: WitString }),
  Schema.TaggedStruct("setting", { value: Schema.Array(SettingChange) }),
  Schema.TaggedStruct("sheet", Sheet.fields),
  Schema.TaggedStruct("note", { value: WitString }),
  Schema.TaggedStruct("closeWorkspace", { value: WitString }),
  Schema.TaggedStruct("submenu", { value: Schema.Array(SubEntry) }),
  Schema.TaggedStruct("heading", {}),
  Schema.TaggedStruct("detail", Meter.fields),
])
export type Does = typeof Does.Type

export const Entry = Schema.Struct({
  label: WitString,
  description: OptionalField(WitString),
  current: WitBool,
  does: Does,
  fold: OptionalField(FoldGroup),
})
export type Entry = typeof Entry.Type

export const Item = Schema.Struct({
  text: WitString,
  detail: OptionalField(WitString),
  tone: OptionalField(Tone),
  menu: Schema.Array(Entry),
  more: OptionalField(WitString),
  placing: OptionalField(Placing),
})
export type Item = typeof Item.Type

export const ListEntry = Schema.Struct({
  row: Row,
  actions: Schema.Array(Action),
  key: OptionalField(WitString),
  glyph: OptionalField(WitString),
  color: OptionalField(WitString),
  current: WitBool,
  open: OptionalField(Action),
  rename: OptionalField(Asked),
  menu: Schema.Array(Entry),
  workspace: OptionalField(WitString),
  icon: OptionalField(WitString),
  controls: Schema.Array(Item),
  badges: Schema.Array(Badge),
  edge: OptionalField(Tone),
  tags: Schema.Array(WitString),
  group: OptionalField(WitString),
  mark: OptionalField(RunState),
})
export type ListEntry = typeof ListEntry.Type

export const Header = Schema.Struct({
  title: WitString,
  subtitle: OptionalField(WitString),
  description: OptionalField(WitString),
  glyph: OptionalField(WitString),
  color: OptionalField(WitString),
  icon: OptionalField(WitString),
  badges: Schema.Array(Badge),
  primary: OptionalField(Action),
  actions: Schema.Array(Action),
  menu: Schema.Array(Entry),
})
export type Header = typeof Header.Type

export const Listing = Schema.Struct({
  entries: Schema.Array(ListEntry),
  grouping: Grouping,
  foldInFront: WitBool,
  empty: OptionalField(WitString),
  reorder: OptionalField(WitString),
  stacked: OptionalField(WitBool),
})
export type Listing = typeof Listing.Type

export const GraphNode = Schema.Struct({
  id: WitString,
  label: WitString,
  detail: OptionalField(WitString),
  tone: OptionalField(Tone),
  action: OptionalField(Action),
})
export type GraphNode = typeof GraphNode.Type

export const EdgeStyle = Schema.Literals(["solid", "dashed"])
export type EdgeStyle = typeof EdgeStyle.Type

export const GraphEdge = Schema.Struct({
  from: WitString,
  to: WitString,
  style: EdgeStyle,
  faint: WitBool,
})
export type GraphEdge = typeof GraphEdge.Type

export const Graph = Schema.Struct({
  label: WitString,
  nodes: Schema.Array(GraphNode),
  edges: Schema.Array(GraphEdge),
})
export type Graph = typeof Graph.Type

export const BoardCard = Schema.Struct({
  key: WitString,
  title: WitString,
  kind: OptionalField(WitString),
  color: OptionalField(WitString),
  people: Schema.Array(WitString),
  badges: Schema.Array(Badge),
  links: Schema.Array(Item),
  actions: Schema.Array(Action),
  current: WitBool,
  popup: OptionalField(Sent),
  open: OptionalField(Action),
  menu: Schema.Array(Entry),
  tags: Schema.Array(WitString),
})
export type BoardCard = typeof BoardCard.Type

export const BoardColumn = Schema.Struct({
  key: WitString,
  title: WitString,
  cards: Schema.Array(BoardCard),
  total: OptionalField(U32),
  empty: OptionalField(WitString),
})
export type BoardColumn = typeof BoardColumn.Type

export const Board = Schema.Struct({
  label: WitString,
  columns: Schema.Array(BoardColumn),
  move: OptionalField(WitString),
  compact: OptionalField(WitBool),
})
export type Board = typeof Board.Type

export const BylinePart = Schema.Union([
  Schema.TaggedStruct("text", { value: WitString }),
  Schema.TaggedStruct("person", { value: WitString }),
  Schema.TaggedStruct("code", { value: WitString }),
  Schema.TaggedStruct("badge", Badge.fields),
])
export type BylinePart = typeof BylinePart.Type

export const Headline = Schema.Struct({
  title: WitString,
  number: OptionalField(WitString),
  crumb: OptionalField(WitString),
  icon: OptionalField(WitString),
  state: OptionalField(Badge),
  byline: Schema.Array(BylinePart),
  primary: OptionalField(Action),
  actions: Schema.Array(Action),
  menu: Schema.Array(Entry),
  band: WitBool,
})
export type Headline = typeof Headline.Type

export const Card = Schema.Struct({
  holds: U32,
  person: OptionalField(WitString),
  title: OptionalField(WitString),
  path: OptionalField(WitString),
  said: OptionalField(WitString),
  badges: Schema.Array(Badge),
  label: OptionalField(WitString),
  color: OptionalField(WitString),
  actions: Schema.Array(Action),
  rail: WitBool,
})
export type Card = typeof Card.Type

export const TimelineEvent = Schema.Struct({
  tone: OptionalField(Tone),
  person: OptionalField(WitString),
  text: WitString,
  when: OptionalField(WitString),
})
export type TimelineEvent = typeof TimelineEvent.Type

export const ActivityShows = Schema.Literals(["records", "log"])
export type ActivityShows = typeof ActivityShows.Type

export const OpensOutside = Schema.Literals(["newWindows", "otherSites"])
export type OpensOutside = typeof OpensOutside.Type

export const PageContext = Schema.Literals(["titleAndUrl", "visibleText"])
export type PageContext = typeof PageContext.Type

export const WebPage = Schema.Struct({
  url: WitString,
  outside: OpensOutside,
  context: OptionalField(WitString),
})
export type WebPage = typeof WebPage.Type

export const ActivityLog = Schema.Struct({
  pkg: WitString,
  shows: ActivityShows,
})
export type ActivityLog = typeof ActivityLog.Type

export const Output = Schema.Struct({
  pages: Schema.Array(WitString),
  dropped: U32,
})
export type Output = typeof Output.Type

export const Stored = Schema.Struct({
  content: WitString,
})
export type Stored = typeof Stored.Type

export const MadeBar = Schema.Struct({
  maker: OptionalField(WitString),
  label: OptionalField(WitString),
  tinted: WitBool,
  live: WitBool,
  revision: OptionalField(WitString),
  actions: Schema.Array(Action),
  agentName: OptionalField(WitString),
})
export type MadeBar = typeof MadeBar.Type

export const Density = Schema.Literals(["detailed", "compact", "raw"])
export type Density = typeof Density.Type

export const Spacing = Schema.Literals(["compact", "roomy"])
export type Spacing = typeof Spacing.Type

export const CursorShape = Schema.Literals(["block", "bar", "underline"])
export type CursorShape = typeof CursorShape.Type

export const OpenChapters = Schema.Literals(["latest", "all"])
export type OpenChapters = typeof OpenChapters.Type

export const Chapters = Schema.Struct({
  show: WitBool,
  breakAfter: U32,
  open: OpenChapters,
})
export type Chapters = typeof Chapters.Type

export const TerminalTuning = Schema.Struct({
  density: OptionalField(WitString),
  keepOpen: OptionalField(WitString),
  chapters: OptionalField(WitString),
  spacing: OptionalField(WitString),
  cursor: OptionalField(WitString),
  optionAsMeta: OptionalField(WitString),
  font: OptionalField(WitString),
  fontSize: OptionalField(WitString),
})
export type TerminalTuning = typeof TerminalTuning.Type

export const TerminalView = Schema.Struct({
  open: WitString,
  head: OptionalField(WitString),
  lead: OptionalField(WitString),
  trail: OptionalField(WitString),
  tuning: TerminalTuning,
})
export type TerminalView = typeof TerminalView.Type

export const Table = Schema.Struct({
  columns: Schema.Array(WitString),
  rows: Schema.Array(Schema.Array(WitString)),
})
export type Table = typeof Table.Type

export const Mark = Schema.Struct({
  line: U32,
  column: OptionalField(U32),
  tone: Tone,
  message: WitString,
})
export type Mark = typeof Mark.Type

export const TextView = Schema.Literals(["read", "edit"])
export type TextView = typeof TextView.Type

export const Editor = Schema.Struct({
  path: WitString,
  load: WitString,
  save: OptionalField(WitString),
  args: OptionalField(WitString),
  contentKind: WitString,
  changed: OptionalField(WitString),
  view: TextView,
  setView: OptionalField(WitString),
  image: OptionalField(WitString),
  wrapLines: OptionalField(WitString),
  lineNumbers: OptionalField(WitString),
  closeBrackets: OptionalField(WitString),
})
export type Editor = typeof Editor.Type

export const Popover = Schema.Struct({
  text: WitString,
  marks: Schema.Array(RunState),
  label: OptionalField(WitString),
  detail: OptionalField(WitString),
  query: WitString,
})
export type Popover = typeof Popover.Type

export const Progress = Schema.Struct({
  state: RunState,
  label: WitString,
  reason: OptionalField(WitString),
  since: OptionalField(U64),
  doing: OptionalField(WitString),
  heard: OptionalField(U64),
  quietAfter: OptionalField(WitString),
  step: OptionalField(WitString),
  plan: OptionalField(WitString),
  countsTo: OptionalField(U64),
  agentName: OptionalField(WitString),
})
export type Progress = typeof Progress.Type

export const ImageFormat = Schema.Literals(["png", "jpeg", "gif", "svg"])
export type ImageFormat = typeof ImageFormat.Type

export const Image = Schema.Struct({
  alt: WitString,
  caption: OptionalField(WitString),
  width: OptionalField(U32),
  content: OptionalField(WitString),
  format: OptionalField(ImageFormat),
  path: OptionalField(WitString),
  load: OptionalField(WitString),
})
export type Image = typeof Image.Type

export const OpenedPanels = Schema.Struct({
  panels: Schema.Array(WitString),
  style: OptionalField(WitString),
  floating: WitBool,
  seen: Sent,
  agentName: OptionalField(WitString),
})
export type OpenedPanels = typeof OpenedPanels.Type

export const Bar = Schema.Struct({
  label: WitString,
  percent: U32,
  detail: OptionalField(WitString),
  warnAt: OptionalField(U32),
  alarmAt: OptionalField(U32),
  tone: OptionalField(Tone),
})
export type Bar = typeof Bar.Type

export const Check = Schema.Struct({
  tone: Tone,
  label: WitString,
  detail: OptionalField(WitString),
  chips: Schema.Array(WitString),
})
export type Check = typeof Check.Type

export const Checklist = Schema.Struct({
  checks: Schema.Array(Check),
})
export type Checklist = typeof Checklist.Type

export const SectionHeading = Schema.Struct({
  title: WitString,
  count: OptionalField(WitString),
  folds: OptionalField(U32),
  closed: OptionalField(WitBool),
  sort: OptionalField(Choice),
  actions: Schema.Array(Action),
})
export type SectionHeading = typeof SectionHeading.Type

export const EmptyState = Schema.Struct({
  icon: OptionalField(WitString),
  title: WitString,
  detail: OptionalField(WitString),
  action: OptionalField(Action),
})
export type EmptyState = typeof EmptyState.Type

export const Block = Schema.Union([
  Schema.TaggedStruct("heading", { value: WitString }),
  Schema.TaggedStruct("text", { value: WitString }),
  Schema.TaggedStruct("markdown", { value: WitString }),
  Schema.TaggedStruct("code", Code.fields),
  Schema.TaggedStruct("row", Row.fields),
  Schema.TaggedStruct("action", Action.fields),
  Schema.TaggedStruct("back", Action.fields),
  Schema.TaggedStruct("primary", Action.fields),
  Schema.TaggedStruct("filter", Filter.fields),
  Schema.TaggedStruct("split", Split.fields),
  Schema.TaggedStruct("header", Header.fields),
  Schema.TaggedStruct("banner", Banner.fields),
  Schema.TaggedStruct("facts", Facts.fields),
  Schema.TaggedStruct("ask", AskAction.fields),
  Schema.TaggedStruct("listing", Listing.fields),
  Schema.TaggedStruct("tree", Tree.fields),
  Schema.TaggedStruct("fileTree", FileTree.fields),
  Schema.TaggedStruct("choice", Choice.fields),
  Schema.TaggedStruct("form", Form.fields),
  Schema.TaggedStruct("menu", Item.fields),
  Schema.TaggedStruct("tabs", Choice.fields),
  Schema.TaggedStruct("editor", Editor.fields),
  Schema.TaggedStruct("table", Table.fields),
  Schema.TaggedStruct("output", Output.fields),
  Schema.TaggedStruct("terminal", TerminalView.fields),
  Schema.TaggedStruct("prose", Prose.fields),
  Schema.TaggedStruct("diff", Diff.fields),
  Schema.TaggedStruct("steps", Steps.fields),
  Schema.TaggedStruct("toggle", Toggle.fields),
  Schema.TaggedStruct("picks", PickList.fields),
  Schema.TaggedStruct("meter", Meter.fields),
  Schema.TaggedStruct("graph", Graph.fields),
  Schema.TaggedStruct("board", Board.fields),
  Schema.TaggedStruct("activity", ActivityLog.fields),
  Schema.TaggedStruct("web", WebPage.fields),
  Schema.TaggedStruct("pages", Pages.fields),
  Schema.TaggedStruct("stored", Stored.fields),
  Schema.TaggedStruct("made", MadeBar.fields),
  Schema.TaggedStruct("popover", Popover.fields),
  Schema.TaggedStruct("progress", Progress.fields),
  Schema.TaggedStruct("image", Image.fields),
  Schema.TaggedStruct("opened", OpenedPanels.fields),
  Schema.TaggedStruct("headline", Headline.fields),
  Schema.TaggedStruct("card", Card.fields),
  Schema.TaggedStruct("event", TimelineEvent.fields),
  Schema.TaggedStruct("bar", Bar.fields),
  Schema.TaggedStruct("checklist", Checklist.fields),
  Schema.TaggedStruct("section", SectionHeading.fields),
  Schema.TaggedStruct("empty", EmptyState.fields),
])
export type Block = typeof Block.Type

export const NearbyPanel = Schema.Struct({
  panel: WitString,
  kind: WitString,
  title: WitString,
  folder: OptionalField(WitString),
  front: WitBool,
})
export type NearbyPanel = typeof NearbyPanel.Type

export const Here = Schema.Struct({
  workspace: OptionalField(WitString),
  panels: Schema.Array(NearbyPanel),
  chosen: OptionalField(WitString),
  home: WitString,
  folders: OptionalField(Schema.Array(WitString)),
})
export type Here = typeof Here.Type

export const Content = Schema.Array(Block)
export type Content = typeof Content.Type

export const Count = U32.pipe(Schema.brand("Count"))
export type Count = typeof Count.Type

export const Appearance = Schema.Literals(["light", "dark"])
export type Appearance = typeof Appearance.Type

export const Palette = Schema.Struct({
  bg: WitString,
  surface: WitString,
  surfaceSunken: WitString,
  line: WitString,
  fg: WitString,
  muted: WitString,
  faint: WitString,
  accent: WitString,
  accentSoft: WitString,
  red: WitString,
  orange: WitString,
  yellow: WitString,
  green: WitString,
  teal: WitString,
  cyan: WitString,
  blue: WitString,
  purple: WitString,
  pink: WitString,
  ok: WitString,
  warn: WitString,
  bad: WitString,
  shadow: WitString,
})
export type Palette = typeof Palette.Type

export const Roles = Schema.Struct({
  titlebarBg: OptionalField(WitString),
  titlebarFg: OptionalField(WitString),
  railBg: OptionalField(WitString),
  railIcon: OptionalField(WitString),
  railIconActive: OptionalField(WitString),
  railBadgeBg: OptionalField(WitString),
  railBadgeFg: OptionalField(WitString),
  sidebarBg: OptionalField(WitString),
  sidebarFg: OptionalField(WitString),
  canvasBg: OptionalField(WitString),
  canvasGrid: OptionalField(WitString),
  panelBg: OptionalField(WitString),
  panelBorder: OptionalField(WitString),
  panelFocusBorder: OptionalField(WitString),
  panelHeaderBg: OptionalField(WitString),
  panelHeaderFg: OptionalField(WitString),
  groupFrame: OptionalField(WitString),
  menuBg: OptionalField(WitString),
  menuFg: OptionalField(WitString),
  menuBorder: OptionalField(WitString),
  inputBg: OptionalField(WitString),
  inputBorder: OptionalField(WitString),
  inputFocusBorder: OptionalField(WitString),
  placeholder: OptionalField(WitString),
  buttonBg: OptionalField(WitString),
  buttonFg: OptionalField(WitString),
  buttonHoverBg: OptionalField(WitString),
  link: OptionalField(WitString),
  selection: OptionalField(WitString),
  focusRing: OptionalField(WitString),
  blockBg: OptionalField(WitString),
  blockFailed: OptionalField(WitString),
  chapterFg: OptionalField(WitString),
  chipBg: OptionalField(WitString),
  chipFg: OptionalField(WitString),
  agent: OptionalField(WitString),
  turnBg: OptionalField(WitString),
  toolRowBg: OptionalField(WitString),
  diffAdded: OptionalField(WitString),
  diffRemoved: OptionalField(WitString),
  diffAddedBg: OptionalField(WitString),
  diffRemovedBg: OptionalField(WitString),
  syntaxKeyword: OptionalField(WitString),
  syntaxString: OptionalField(WitString),
  syntaxNumber: OptionalField(WitString),
  syntaxFunction: OptionalField(WitString),
  syntaxType: OptionalField(WitString),
  syntaxProperty: OptionalField(WitString),
  syntaxVariable: OptionalField(WitString),
  syntaxConstant: OptionalField(WitString),
  syntaxComment: OptionalField(WitString),
  syntaxPunctuation: OptionalField(WitString),
  syntaxOperator: OptionalField(WitString),
  syntaxTag: OptionalField(WitString),
  syntaxHeading: OptionalField(WitString),
  syntaxLink: OptionalField(WitString),
  syntaxSelf: OptionalField(WitString),
  syntaxNamespace: OptionalField(WitString),
  syntaxMacro: OptionalField(WitString),
  syntaxAttribute: OptionalField(WitString),
  syntaxParameter: OptionalField(WitString),
  syntaxBuiltin: OptionalField(WitString),
  syntaxEscape: OptionalField(WitString),
  syntaxMeta: OptionalField(WitString),
  syntaxCode: OptionalField(WitString),
  syntaxInserted: OptionalField(WitString),
  syntaxDeleted: OptionalField(WitString),
})
export type Roles = typeof Roles.Type

export const Terminal = Schema.Struct({
  ansi: Schema.Array(WitString),
  foreground: WitString,
  background: WitString,
  cursor: WitString,
  selection: WitString,
  dimForeground: WitString,
})
export type Terminal = typeof Terminal.Type

export const Faces = Schema.Struct({
  ui: OptionalField(WitString),
  mono: OptionalField(WitString),
  frame: OptionalField(WitString),
  readout: OptionalField(WitString),
})
export type Faces = typeof Faces.Type

export const Theme = Schema.Struct({
  id: WitString,
  name: WitString,
  appearance: Appearance,
  palette: Palette,
  roles: OptionalField(Roles),
  terminal: Terminal,
  swatches: OptionalField(Schema.Array(WitString)),
  faces: OptionalField(Faces),
  corners: OptionalField(WitString),
  chrome: OptionalField(WitString),
})
export type Theme = typeof Theme.Type

export const Feature = Schema.Struct({
  id: WitString,
  date: WitString,
  title: WitString,
  how: WitString,
  app: OptionalField(WitString),
  settings: OptionalField(WitString),
  welcome: OptionalField(WitBool),
  developer: OptionalField(WitBool),
  ask: OptionalField(WitString),
})
export type Feature = typeof Feature.Type

export const CommandAsk = Schema.Struct({
  field: WitString,
  placeholder: WitString,
})
export type CommandAsk = typeof CommandAsk.Type

export const Command = Schema.Struct({
  id: WitString,
  label: WitString,
  group: WitString,
  detail: OptionalField(WitString),
  request: OptionalField(RequestName),
  payload: OptionalField(WitString),
  ask: OptionalField(CommandAsk),
  choices: OptionalField(RequestName),
  here: OptionalField(WitBool),
  strm: OptionalField(WitString),
  front: OptionalField(WitString),
  inline: OptionalField(WitBool),
  first: OptionalField(WitBool),
  help: OptionalField(WitBool),
})
export type Command = typeof Command.Type

export const Rail = Schema.Literals(["left", "top", "right"])
export type Rail = typeof Rail.Type

export const RailAction = Schema.Struct({
  id: WitString,
  title: WitString,
  icon: WitString,
  rail: OptionalField(Rail),
  toggles: OptionalField(BoolSetting),
  request: OptionalField(RequestName),
  payload: OptionalField(WitString),
})
export type RailAction = typeof RailAction.Type

export const RailButton = Schema.Struct({
  key: WitString,
  title: WitString,
  icon: WitString,
  opens: OptionalField(WitString),
})
export type RailButton = typeof RailButton.Type

export const RailButtons = Schema.Struct({
  buttons: Schema.Array(RailButton),
  away: Schema.Array(WitString),
})
export type RailButtons = typeof RailButtons.Type

export const Openings = Schema.Struct({
  sidebar: Schema.Array(WitString),
  dialog: Schema.Array(WitString),
  panel: Schema.Array(WitString),
  popover: Schema.Array(WitString),
})
export type Openings = typeof Openings.Type

export const Rails = Schema.Struct({
  left: RailButtons,
  top: RailButtons,
  right: RailButtons,
  hidden: Schema.Array(WitString),
  chosen: OptionalField(Openings),
})
export type Rails = typeof Rails.Type

export const ScratchKind = Schema.Struct({
  id: WitString,
  name: WitString,
  hint: WitString,
  panel: WitString,
  mode: OptionalField(WitString),
  command: OptionalField(WitString),
  example: OptionalField(WitString),
  save: OptionalField(RequestName),
  savesTo: OptionalField(RequestName),
})
export type ScratchKind = typeof ScratchKind.Type

export const Moment = Schema.Literals(["started", "folderChanged"])
export type Moment = typeof Moment.Type

export const WindowHook = Schema.Struct({
  when: Moment,
  request: RequestName,
})
export type WindowHook = typeof WindowHook.Type

export const Pixels = U16.pipe(Schema.brand("Pixels"))
export type Pixels = typeof Pixels.Type

export const Seconds = U32.pipe(Schema.brand("Seconds"))
export type Seconds = typeof Seconds.Type

export const Percent = U8.pipe(Schema.brand("Percent"))
export type Percent = typeof Percent.Type

export const Pick = Schema.Literals(["file", "folder"])
export type Pick = typeof Pick.Type

export const NewPanel = Schema.Literals(["alwaysNew", "newOrExisting", "oneShared"])
export type NewPanel = typeof NewPanel.Type

export const DockSide = Schema.Literals(["left", "right"])
export type DockSide = typeof DockSide.Type

export const PanelAsk = Schema.Struct({
  field: WitString,
  placeholder: WitString,
  pick: OptionalField(Pick),
})
export type PanelAsk = typeof PanelAsk.Type

export const Panel = Schema.Struct({
  id: OptionalField(WitString),
  title: WitString,
  label: OptionalField(WitString),
  query: QueryName,
  name: OptionalField(QueryName),
  key: OptionalField(QueryName),
  folder: OptionalField(QueryName),
  busy: OptionalField(QueryName),
  open: OptionalField(RequestName),
  ask: OptionalField(PanelAsk),
  here: OptionalField(WitBool),
  close: OptionalField(RequestName),
  reuse: OptionalField(SettingName),
  sheet: OptionalField(WitBool),
  icon: OptionalField(WitString),
  dock: OptionalField(DockSide),
  followsHere: OptionalField(WitBool),
  replaces: OptionalField(WitString),
  preview: OptionalField(QueryName),
  keep: OptionalField(RequestName),
})
export type Panel = typeof Panel.Type

export const Printed = Schema.Struct({
  text: WitString,
  code: U8,
})
export type Printed = typeof Printed.Type

export const ShellCommand = Schema.Struct({
  name: WitString,
  request: RequestName,
})
export type ShellCommand = typeof ShellCommand.Type

export const SweptContent = Schema.Struct({
  kind: WitString,
})
export type SweptContent = typeof SweptContent.Type

export const StyledRun = Schema.Struct({
  text: WitString,
  fg: U32,
  bg: U32,
  flgs: U16,
  cells: U16,
})
export type StyledRun = typeof StyledRun.Type

export const Opening = Schema.Literals(["asLeft", "atFirst", "held"])
export type Opening = typeof Opening.Type

export const StreamEntry = Schema.Struct({
  id: WitString,
  startedAt: U64,
  durationMs: OptionalField(U64),
  folder: OptionalField(WitString),
  title: WitString,
  styledTitle: OptionalField(Schema.Array(StyledRun)),
  sign: OptionalField(WitString),
  about: Schema.Array(WitString),
  tone: Tone,
  chip: WitString,
  note: OptionalField(WitString),
  body: Schema.Array(Block),
  buttons: Schema.Array(Entry),
  menu: Schema.Array(Entry),
  opens: Opening,
  stop: OptionalField(Sent),
  countsTo: OptionalField(U64),
})
export type StreamEntry = typeof StreamEntry.Type

export const StreamDivider = Schema.Struct({
  startedAt: U64,
  label: WitString,
  clears: WitBool,
  tone: OptionalField(Tone),
  hover: OptionalField(WitString),
})
export type StreamDivider = typeof StreamDivider.Type

export const StreamItem = Schema.Union([
  Schema.TaggedStruct("entry", StreamEntry.fields),
  Schema.TaggedStruct("divider", StreamDivider.fields),
])
export type StreamItem = typeof StreamItem.Type

export const StreamSource = Schema.Struct({
  query: QueryName,
  one: WitString,
  many: WitString,
  busy: OptionalField(QueryName),
})
export type StreamSource = typeof StreamSource.Type

export const StreamMenu = Schema.Struct({
  source: WitString,
  request: RequestName,
})
export type StreamMenu = typeof StreamMenu.Type

export const PanelState = Schema.Struct({
  query: QueryName,
  kinds: Schema.Array(WitString),
})
export type PanelState = typeof PanelState.Type

export const Viewer = Schema.Struct({
  title: WitString,
  types: Schema.Array(WitString),
  request: OptionalField(RequestName),
})
export type Viewer = typeof Viewer.Type

export const Marker = Schema.Struct({
  query: QueryName,
  chip: OptionalField(QueryName),
})
export type Marker = typeof Marker.Type

export const Launcher = Schema.Struct({
  request: RequestName,
})
export type Launcher = typeof Launcher.Type

export const Placed = Schema.Struct({
  panel: WitString,
  x: S32,
  y: S32,
  w: U32,
  h: U32,
})
export type Placed = typeof Placed.Type

export const Camera = Schema.Struct({
  x: S32,
  y: S32,
  zoom: U32,
})
export type Camera = typeof Camera.Type

export const Tiling = Schema.Literals(["one", "sideBySide", "grid", "mainStack"])
export type Tiling = typeof Tiling.Type

export const LayoutView = Schema.Literals(["canvas", "lst"])
export type LayoutView = typeof LayoutView.Type

export const Tabs = Schema.Struct({
  open: Schema.Array(WitString),
  active: OptionalField(WitString),
  tiling: Tiling,
})
export type Tabs = typeof Tabs.Type

export const Pane = Schema.Struct({
  panel: OptionalField(WitString),
  column: U32,
  row: U32,
  columns: U32,
  rows: U32,
})
export type Pane = typeof Pane.Type

export const TabSplit = Schema.Struct({
  panes: Schema.Array(Pane),
  focus: U32,
  shown: WitBool,
})
export type TabSplit = typeof TabSplit.Type

export const Arrangement = Schema.Struct({
  panels: Schema.Array(Placed),
  camera: OptionalField(Camera),
  tabs: Tabs,
  collapsed: Schema.Array(WitString),
  view: LayoutView,
  collapsedPanels: Schema.Array(WitString),
  sections: OptionalField(Schema.Array(WitString)),
  split: OptionalField(TabSplit),
})
export type Arrangement = typeof Arrangement.Type

export const DockedPanel = Schema.Struct({
  panel: WitString,
  kind: WitString,
})
export type DockedPanel = typeof DockedPanel.Type

export const Docked = Schema.Struct({
  panels: Schema.Array(DockedPanel),
})
export type Docked = typeof Docked.Type

export const Layout = Schema.Struct({
  arrangement: QueryName,
  place: RequestName,
  placeAll: RequestName,
  camera: RequestName,
  tabs: RequestName,
  view: RequestName,
  collapseGroup: RequestName,
  collapsePanel: RequestName,
  sections: RequestName,
  docked: OptionalField(QueryName),
  dock: OptionalField(RequestName),
  split: OptionalField(RequestName),
})
export type Layout = typeof Layout.Type

export const Selection = Schema.Struct({
  panel: WitString,
  path: OptionalField(WitString),
  firstLine: OptionalField(U32),
  lastLine: OptionalField(U32),
  text: WitString,
  url: OptionalField(WitString),
  title: OptionalField(WitString),
  entry: OptionalField(WitString),
  about: OptionalField(WitString),
  key: OptionalField(WitString),
  picture: OptionalField(WitString),
})
export type Selection = typeof Selection.Type

export const SelectionAction = Schema.Struct({
  label: WitString,
  icon: OptionalField(WitString),
  description: OptionalField(WitString),
  request: RequestName,
  asks: OptionalField(WitString),
  button: OptionalField(WitString),
  target: OptionalField(RequestName),
  wholeFile: OptionalField(WitString),
  group: OptionalField(WitString),
  copies: OptionalField(WitBool),
  bare: OptionalField(WitBool),
  captures: OptionalField(WitBool),
})
export type SelectionAction = typeof SelectionAction.Type

export const BarItem = Schema.Struct({
  key: WitString,
  block: Block,
})
export type BarItem = typeof BarItem.Type

export const FieldAttachment = Schema.Struct({
  key: WitString,
  label: WitString,
  image: OptionalField(WitString),
})
export type FieldAttachment = typeof FieldAttachment.Type

export const MenuEntry = Schema.Struct({
  name: WitString,
  hint: OptionalField(WitString),
  description: WitString,
})
export type MenuEntry = typeof MenuEntry.Type

export const MenuGroup = Schema.Struct({
  title: WitString,
  detail: OptionalField(WitString),
  entries: Schema.Array(MenuEntry),
})
export type MenuGroup = typeof MenuGroup.Type

export const InputMode = Schema.Struct({
  prefix: WitString,
  title: WitString,
  placeholder: WitString,
  request: RequestName,
  opened: OptionalField(RequestName),
  history: OptionalField(QueryName),
  bar: OptionalField(QueryName),
  attached: OptionalField(QueryName),
  attach: OptionalField(RequestName),
  detach: OptionalField(RequestName),
  attachPicture: OptionalField(RequestName),
  menu: OptionalField(RequestName),
})
export type InputMode = typeof InputMode.Type

export const SettingChoices = Schema.Struct({
  setting: SettingName,
  request: RequestName,
  empty: OptionalField(WitString),
})
export type SettingChoices = typeof SettingChoices.Type

export const SettingEditor = Schema.Struct({
  request: RequestName,
  settings: Schema.Array(SettingName),
  rails: OptionalField(WitBool),
})
export type SettingEditor = typeof SettingEditor.Type

export const SettingsTab = Schema.Struct({
  title: WitString,
  order: U32,
})
export type SettingsTab = typeof SettingsTab.Type

export const SettingAlso = Schema.Struct({
  setting: SettingName,
  on: WitString,
})
export type SettingAlso = typeof SettingAlso.Type

export const SettingGroup = Schema.Struct({
  title: WitString,
  settings: Schema.Array(SettingName),
  on: OptionalField(WitString),
  order: U32,
  fold: OptionalField(WitBool),
})
export type SettingGroup = typeof SettingGroup.Type

export const SettingRow = Schema.Struct({
  settings: Schema.Array(SettingName),
  label: OptionalField(WitString),
  doc: OptionalField(WitString),
  when: OptionalField(WitString),
  under: OptionalField(WitBool),
})
export type SettingRow = typeof SettingRow.Type

export const Scope = Schema.Literals(["terminal", "window", "workspace"])
export type Scope = typeof Scope.Type

export const Holds = Schema.Literals(["item", "blocks"])
export type Holds = typeof Holds.Type

export const Place = Schema.Struct({
  id: WitString,
  scope: Scope,
  description: WitString,
  holds: OptionalField(Holds),
})
export type Place = typeof Place.Type

export const PlacedItem = Schema.Struct({
  place: WitString,
  query: QueryName,
  shownWhile: OptionalField(BoolSetting),
  order: OptionalField(U32),
  strm: OptionalField(WitString),
})
export type PlacedItem = typeof PlacedItem.Type

export const PresetSetting = Schema.Struct({
  key: Schema.Array(WitString),
  value: WitString,
})
export type PresetSetting = typeof PresetSetting.Type

export const Preset = Schema.Struct({
  id: WitString,
  name: WitString,
  description: OptionalField(WitString),
  yours: WitBool,
  settings: Schema.Array(PresetSetting),
})
export type Preset = typeof Preset.Type
