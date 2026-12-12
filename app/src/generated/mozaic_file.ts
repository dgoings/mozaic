import { Schema } from "effect"
import { OptionalField, U32, U64, WitBool, WitString } from "@mozaic/wit-json"
import { ContentRef } from "./mozaic_common.ts"
import { Block, Here, NewPanel, TreeNode } from "./mozaic_ui.ts"

export { ContentRef }

export { Block, Here, NewPanel, TreeNode }

export const View = Schema.Literals(["read", "edit"])
export type View = typeof View.Type

export const OpenedFile = Schema.Struct({
  path: WitString,
  view: View,
})
export type OpenedFile = typeof OpenedFile.Type

export const Loaded = Schema.Struct({
  content: ContentRef,
  modified: U64,
})
export type Loaded = typeof Loaded.Type

export const FileOpened = Schema.Struct({
  file: OpenedFile,
})
export type FileOpened = typeof FileOpened.Type

export const FilePreviewed = Schema.Struct({
  file: OpenedFile,
})
export type FilePreviewed = typeof FilePreviewed.Type

export const FileKept = Schema.Struct({
  path: WitString,
})
export type FileKept = typeof FileKept.Type

export const ViewChanged = Schema.Struct({
  view: View,
})
export type ViewChanged = typeof ViewChanged.Type

export const FileSaved = Schema.Struct({
  content: ContentRef,
})
export type FileSaved = typeof FileSaved.Type

export const FileChanged = Schema.Struct({
  modified: U64,
})
export type FileChanged = typeof FileChanged.Type

export const FoldersChanged = Schema.Struct({
  folders: Schema.Array(WitString),
})
export type FoldersChanged = typeof FoldersChanged.Type

export const OpensAs = Schema.Literals(["read", "edit"])
export type OpensAs = typeof OpensAs.Type

export const FilePath = WitString.pipe(Schema.brand("FilePath"))
export type FilePath = typeof FilePath.Type

export const Settings = Schema.Struct({
  newPanel: NewPanel,
  opensAs: OpensAs,
  wrapLines: WitBool,
  lineNumbers: WitBool,
  closeBrackets: WitBool,
  notes: FilePath,
  showHidden: WitBool,
  leftOut: Schema.Array(WitString),
  preview: WitBool,
})
export type Settings = typeof Settings.Type

export const Open = Schema.Struct({
  path: WitString,
  beside: OptionalField(WitString),
})
export type Open = typeof Open.Type

export const OpenReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type OpenReply = typeof OpenReply.Type

export const Show = Schema.Struct({
  path: WitString,
})
export type Show = typeof Show.Type

export const ShowReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type ShowReply = typeof ShowReply.Type

export const OpenAt = Schema.Struct({
  path: WitString,
  line: U32,
})
export type OpenAt = typeof OpenAt.Type

export const OpenAtReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type OpenAtReply = typeof OpenAtReply.Type

export const OpenFile = Schema.Struct({
  path: WitString,
  view: View,
})
export type OpenFile = typeof OpenFile.Type

export const OpenFileReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type OpenFileReply = typeof OpenFileReply.Type

export const OpenPath = Schema.Struct({
  path: WitString,
  view: OptionalField(View),
  preview: OptionalField(WitBool),
})
export type OpenPath = typeof OpenPath.Type

export const OpenPathReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type OpenPathReply = typeof OpenPathReply.Type

export const Keep = Schema.Struct({})
export type Keep = typeof Keep.Type

export const KeepReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type KeepReply = typeof KeepReply.Type

export const Load = Schema.Struct({})
export type Load = typeof Load.Type

export const LoadReply = Schema.Union([Schema.TaggedStruct("ok", { value: Loaded }), Schema.TaggedStruct("err", { value: WitString })])
export type LoadReply = typeof LoadReply.Type

export const Save = Schema.Struct({
  content: ContentRef,
  base: OptionalField(WitString),
})
export type Save = typeof Save.Type

export const SaveReply = Schema.Union([Schema.TaggedStruct("ok", { value: Loaded }), Schema.TaggedStruct("err", { value: WitString })])
export type SaveReply = typeof SaveReply.Type

export const SetView = Schema.Struct({
  view: View,
})
export type SetView = typeof SetView.Type

export const SetViewReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type SetViewReply = typeof SetViewReply.Type

export const CloseFile = Schema.Struct({})
export type CloseFile = typeof CloseFile.Type

export const CloseFileReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type CloseFileReply = typeof CloseFileReply.Type

export const Image = Schema.Struct({
  path: WitString,
})
export type Image = typeof Image.Type

export const ImageReply = Schema.Union([Schema.TaggedStruct("ok", { value: ContentRef }), Schema.TaggedStruct("err", { value: WitString })])
export type ImageReply = typeof ImageReply.Type

export const Table = Schema.Struct({
  path: WitString,
  content: ContentRef,
})
export type Table = typeof Table.Type

export const TableReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Array(Block) }), Schema.TaggedStruct("err", { value: WitString })])
export type TableReply = typeof TableReply.Type

export const Append = Schema.Struct({
  path: WitString,
  text: WitString,
})
export type Append = typeof Append.Type

export const AppendReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type AppendReply = typeof AppendReply.Type

export const AppendNote = Schema.Struct({
  text: WitString,
})
export type AppendNote = typeof AppendNote.Type

export const AppendNoteReply = Schema.Union([Schema.TaggedStruct("ok", { value: WitString }), Schema.TaggedStruct("err", { value: WitString })])
export type AppendNoteReply = typeof AppendNoteReply.Type

export const NotesPath = Schema.Struct({})
export type NotesPath = typeof NotesPath.Type

export const NotesPathReply = Schema.Union([Schema.TaggedStruct("ok", { value: WitString }), Schema.TaggedStruct("err", { value: WitString })])
export type NotesPathReply = typeof NotesPathReply.Type

export const ListFolder = Schema.Struct({
  path: WitString,
  beside: OptionalField(WitString),
})
export type ListFolder = typeof ListFolder.Type

export const ListFolderReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Array(TreeNode) }), Schema.TaggedStruct("err", { value: WitString })])
export type ListFolderReply = typeof ListFolderReply.Type

export const FindFiles = Schema.Struct({
  folder: WitString,
})
export type FindFiles = typeof FindFiles.Type

export const FindFilesReply = Schema.Union([Schema.TaggedStruct("ok", { value: ContentRef }), Schema.TaggedStruct("err", { value: WitString })])
export type FindFilesReply = typeof FindFilesReply.Type

export const File = Schema.Struct({})
export type File = typeof File.Type

export const FileReply = Schema.NullOr(OpenedFile)
export type FileReply = typeof FileReply.Type

export const Title = Schema.Struct({})
export type Title = typeof Title.Type

export const TitleReply = WitString
export type TitleReply = typeof TitleReply.Type

export const Path = Schema.Struct({})
export type Path = typeof Path.Type

export const PathReply = Schema.NullOr(WitString)
export type PathReply = typeof PathReply.Type

export const Previewing = Schema.Struct({})
export type Previewing = typeof Previewing.Type

export const PreviewingReply = WitBool
export type PreviewingReply = typeof PreviewingReply.Type

export const Panel = Schema.Struct({})
export type Panel = typeof Panel.Type

export const PanelReply = Schema.Array(Block)
export type PanelReply = typeof PanelReply.Type

export const Explorer = Schema.Struct({
  here: Here,
})
export type Explorer = typeof Explorer.Type

export const ExplorerReply = Schema.Array(Block)
export type ExplorerReply = typeof ExplorerReply.Type

export const facts = {
  "mozaic:file/file-opened": FileOpened,
  "mozaic:file/file-previewed": FilePreviewed,
  "mozaic:file/file-kept": FileKept,
  "mozaic:file/view-changed": ViewChanged,
  "mozaic:file/file-saved": FileSaved,
} as const

export const live = {
  "mozaic:file/file-changed": FileChanged,
  "mozaic:file/folders-changed": FoldersChanged,
} as const

export const requests = {
  "mozaic:file/open": { payload: Open, reply: OpenReply },
  "mozaic:file/show": { payload: Show, reply: ShowReply },
  "mozaic:file/open-at": { payload: OpenAt, reply: OpenAtReply },
  "mozaic:file/open-file": { payload: OpenFile, reply: OpenFileReply },
  "mozaic:file/open-path": { payload: OpenPath, reply: OpenPathReply },
  "mozaic:file/keep": { payload: Keep, reply: KeepReply },
  "mozaic:file/load": { payload: Load, reply: LoadReply },
  "mozaic:file/save": { payload: Save, reply: SaveReply },
  "mozaic:file/set-view": { payload: SetView, reply: SetViewReply },
  "mozaic:file/close-file": { payload: CloseFile, reply: CloseFileReply },
  "mozaic:file/image": { payload: Image, reply: ImageReply },
  "mozaic:file/table": { payload: Table, reply: TableReply },
  "mozaic:file/append": { payload: Append, reply: AppendReply },
  "mozaic:file/append-note": { payload: AppendNote, reply: AppendNoteReply },
  "mozaic:file/notes-path": { payload: NotesPath, reply: NotesPathReply },
  "mozaic:file/list-folder": { payload: ListFolder, reply: ListFolderReply },
  "mozaic:file/find-files": { payload: FindFiles, reply: FindFilesReply },
} as const

export const queries = {
  "mozaic:file/file": { args: File, reply: FileReply },
  "mozaic:file/title": { args: Title, reply: TitleReply },
  "mozaic:file/path": { args: Path, reply: PathReply },
  "mozaic:file/previewing": { args: Previewing, reply: PreviewingReply },
  "mozaic:file/panel": { args: Panel, reply: PanelReply },
  "mozaic:file/explorer": { args: Explorer, reply: ExplorerReply },
} as const
