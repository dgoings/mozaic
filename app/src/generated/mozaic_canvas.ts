import { Schema } from "effect"
import { OptionalField, S32, U32, WitBool, WitString } from "@mozaic/wit-json"
import { Block, Percent, Pixels, Rails } from "./mozaic_ui.ts"

export { Block, Percent, Pixels, Rails }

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

export const View = Schema.Literals(["canvas", "lst"])
export type View = typeof View.Type

export const Tabs = Schema.Struct({
  open: Schema.Array(WitString),
  active: OptionalField(WitString),
  tiling: Tiling,
})
export type Tabs = typeof Tabs.Type

export const DockSide = Schema.Literals(["left", "right"])
export type DockSide = typeof DockSide.Type

export const DockedPanel = Schema.Struct({
  panel: WitString,
  kind: WitString,
})
export type DockedPanel = typeof DockedPanel.Type

export const Docking = Schema.Struct({
  panels: Schema.Array(DockedPanel),
})
export type Docking = typeof Docking.Type

export const Pane = Schema.Struct({
  panel: OptionalField(WitString),
  column: U32,
  row: U32,
  columns: U32,
  rows: U32,
})
export type Pane = typeof Pane.Type

export const Split = Schema.Struct({
  panes: Schema.Array(Pane),
  focus: U32,
  shown: WitBool,
})
export type Split = typeof Split.Type

export const Arrangement = Schema.Struct({
  panels: Schema.Array(Placed),
  camera: OptionalField(Camera),
  tabs: Tabs,
  collapsed: Schema.Array(WitString),
  view: View,
  collapsedPanels: Schema.Array(WitString),
  sections: OptionalField(Schema.Array(WitString)),
  split: OptionalField(Split),
})
export type Arrangement = typeof Arrangement.Type

export const PanelPlaced = Schema.Struct({
  placed: Placed,
})
export type PanelPlaced = typeof PanelPlaced.Type

export const CameraMoved = Schema.Struct({
  camera: Camera,
})
export type CameraMoved = typeof CameraMoved.Type

export const TabsChanged = Schema.Struct({
  tabs: Tabs,
})
export type TabsChanged = typeof TabsChanged.Type

export const PanelsPlaced = Schema.Struct({
  panels: Schema.Array(Placed),
})
export type PanelsPlaced = typeof PanelsPlaced.Type

export const GroupCollapsed = Schema.Struct({
  group: WitString,
  collapsed: WitBool,
})
export type GroupCollapsed = typeof GroupCollapsed.Type

export const ViewChanged = Schema.Struct({
  view: View,
})
export type ViewChanged = typeof ViewChanged.Type

export const PanelCollapsed = Schema.Struct({
  panel: WitString,
  collapsed: WitBool,
})
export type PanelCollapsed = typeof PanelCollapsed.Type

export const SectionsArranged = Schema.Struct({
  sections: OptionalField(Schema.Array(WitString)),
})
export type SectionsArranged = typeof SectionsArranged.Type

export const PanelsDocked = Schema.Struct({
  panels: Schema.Array(DockedPanel),
})
export type PanelsDocked = typeof PanelsDocked.Type

export const SplitChanged = Schema.Struct({
  split: Split,
})
export type SplitChanged = typeof SplitChanged.Type

export const WorkspaceView = Schema.Literals(["canvas", "listView"])
export type WorkspaceView = typeof WorkspaceView.Type

export const SidebarLayout = Schema.Literals(["tabs", "folding", "stack"])
export type SidebarLayout = typeof SidebarLayout.Type

export const FilterStyle = Schema.Literals(["dropdown", "chips"])
export type FilterStyle = typeof FilterStyle.Type

export const CodeColors = Schema.Literals(["quiet", "plain", "full"])
export type CodeColors = typeof CodeColors.Type

export const BracketColors = Schema.Literals(["quiet", "byDepth"])
export type BracketColors = typeof BracketColors.Type

export const DiffView = Schema.Literals(["unified", "split"])
export type DiffView = typeof DiffView.Type

export const SeveralMatches = Schema.Literals(["menu", "closest", "all"])
export type SeveralMatches = typeof SeveralMatches.Type

export const OpenFiles = Schema.Struct({
  markdownLinks: WitBool,
  codePaths: WitBool,
  several: SeveralMatches,
})
export type OpenFiles = typeof OpenFiles.Type

export const AskBox = Schema.Literals(["floating", "footer"])
export type AskBox = typeof AskBox.Type

export const CanvasSnap = Schema.Literals(["off", "edges"])
export type CanvasSnap = typeof CanvasSnap.Type

export const Selection = Schema.Struct({
  bar: WitBool,
  askBox: AskBox,
})
export type Selection = typeof Selection.Type

export const Settings = Schema.Struct({
  theme: WitString,
  lightTheme: WitString,
  darkTheme: WitString,
  codeColors: CodeColors,
  bracketColors: BracketColors,
  diffView: DiffView,
  openFiles: OpenFiles,
  selection: Selection,
  workspaceView: WorkspaceView,
  sidebarLayout: SidebarLayout,
  filterStyle: FilterStyle,
  tileGap: Pixels,
  mainShare: Percent,
  panelWidth: Pixels,
  panelHeight: Pixels,
  canvasSnap: CanvasSnap,
  hiddenApps: Schema.Array(WitString),
  hiddenActions: Schema.Array(WitString),
  leftRail: Schema.Array(WitString),
  topRail: Schema.Array(WitString),
  rightRail: Schema.Array(WitString),
  dialogApps: Schema.Array(WitString),
  panelApps: Schema.Array(WitString),
  sidebarApps: Schema.Array(WitString),
  popoverApps: Schema.Array(WitString),
})
export type Settings = typeof Settings.Type

export const PlacePanel = Schema.Struct({
  panel: WitString,
  x: S32,
  y: S32,
  w: U32,
  h: U32,
})
export type PlacePanel = typeof PlacePanel.Type

export const PlacePanelReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type PlacePanelReply = typeof PlacePanelReply.Type

export const MoveCamera = Schema.Struct({
  x: S32,
  y: S32,
  zoom: U32,
})
export type MoveCamera = typeof MoveCamera.Type

export const MoveCameraReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type MoveCameraReply = typeof MoveCameraReply.Type

export const SetTabs = Schema.Struct({
  open: Schema.Array(WitString),
  active: OptionalField(WitString),
  tiling: Tiling,
})
export type SetTabs = typeof SetTabs.Type

export const SetTabsReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type SetTabsReply = typeof SetTabsReply.Type

export const PlacePanels = Schema.Struct({
  panels: Schema.Array(Placed),
})
export type PlacePanels = typeof PlacePanels.Type

export const PlacePanelsReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type PlacePanelsReply = typeof PlacePanelsReply.Type

export const CollapseGroup = Schema.Struct({
  group: WitString,
  collapsed: WitBool,
})
export type CollapseGroup = typeof CollapseGroup.Type

export const CollapseGroupReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type CollapseGroupReply = typeof CollapseGroupReply.Type

export const ShowAs = Schema.Struct({
  view: View,
})
export type ShowAs = typeof ShowAs.Type

export const ShowAsReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type ShowAsReply = typeof ShowAsReply.Type

export const CollapsePanel = Schema.Struct({
  panel: WitString,
  collapsed: WitBool,
})
export type CollapsePanel = typeof CollapsePanel.Type

export const CollapsePanelReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type CollapsePanelReply = typeof CollapsePanelReply.Type

export const ArrangeSections = Schema.Struct({
  sections: OptionalField(Schema.Array(WitString)),
})
export type ArrangeSections = typeof ArrangeSections.Type

export const ArrangeSectionsReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type ArrangeSectionsReply = typeof ArrangeSectionsReply.Type

export const DockPanels = Schema.Struct({
  panels: Schema.Array(DockedPanel),
})
export type DockPanels = typeof DockPanels.Type

export const DockPanelsReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type DockPanelsReply = typeof DockPanelsReply.Type

export const DockPanel = Schema.Struct({
  panel: WitString,
  kind: WitString,
  side: DockSide,
})
export type DockPanel = typeof DockPanel.Type

export const DockPanelReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type DockPanelReply = typeof DockPanelReply.Type

export const UndockPanel = Schema.Struct({
  panel: WitString,
})
export type UndockPanel = typeof UndockPanel.Type

export const UndockPanelReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type UndockPanelReply = typeof UndockPanelReply.Type

export const RailEditor = Schema.Struct({
  rails: Rails,
})
export type RailEditor = typeof RailEditor.Type

export const RailEditorReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Array(Block) }), Schema.TaggedStruct("err", { value: WitString })])
export type RailEditorReply = typeof RailEditorReply.Type

export const SetSplit = Schema.Struct({
  split: Split,
})
export type SetSplit = typeof SetSplit.Type

export const SetSplitReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type SetSplitReply = typeof SetSplitReply.Type

export const Layout = Schema.Struct({})
export type Layout = typeof Layout.Type

export const LayoutReply = Arrangement
export type LayoutReply = typeof LayoutReply.Type

export const Docked = Schema.Struct({})
export type Docked = typeof Docked.Type

export const DockedReply = Docking
export type DockedReply = typeof DockedReply.Type

export const facts = {
  "mozaic:canvas/panel-placed": PanelPlaced,
  "mozaic:canvas/camera-moved": CameraMoved,
  "mozaic:canvas/tabs-changed": TabsChanged,
  "mozaic:canvas/panels-placed": PanelsPlaced,
  "mozaic:canvas/group-collapsed": GroupCollapsed,
  "mozaic:canvas/view-changed": ViewChanged,
  "mozaic:canvas/panel-collapsed": PanelCollapsed,
  "mozaic:canvas/sections-arranged": SectionsArranged,
  "mozaic:canvas/panels-docked": PanelsDocked,
  "mozaic:canvas/split-changed": SplitChanged,
} as const

export const requests = {
  "mozaic:canvas/place-panel": { payload: PlacePanel, reply: PlacePanelReply },
  "mozaic:canvas/move-camera": { payload: MoveCamera, reply: MoveCameraReply },
  "mozaic:canvas/set-tabs": { payload: SetTabs, reply: SetTabsReply },
  "mozaic:canvas/place-panels": { payload: PlacePanels, reply: PlacePanelsReply },
  "mozaic:canvas/collapse-group": { payload: CollapseGroup, reply: CollapseGroupReply },
  "mozaic:canvas/show-as": { payload: ShowAs, reply: ShowAsReply },
  "mozaic:canvas/collapse-panel": { payload: CollapsePanel, reply: CollapsePanelReply },
  "mozaic:canvas/arrange-sections": { payload: ArrangeSections, reply: ArrangeSectionsReply },
  "mozaic:canvas/dock-panels": { payload: DockPanels, reply: DockPanelsReply },
  "mozaic:canvas/dock-panel": { payload: DockPanel, reply: DockPanelReply },
  "mozaic:canvas/undock-panel": { payload: UndockPanel, reply: UndockPanelReply },
  "mozaic:canvas/rail-editor": { payload: RailEditor, reply: RailEditorReply },
  "mozaic:canvas/set-split": { payload: SetSplit, reply: SetSplitReply },
} as const

export const queries = {
  "mozaic:canvas/layout": { args: Layout, reply: LayoutReply },
  "mozaic:canvas/docked": { args: Docked, reply: DockedReply },
} as const
