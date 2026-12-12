import { Schema } from "effect"
import { OptionalField, U32, WitBool, WitString } from "@mozaic/wit-json"
import { Entry, Item } from "./mozaic_ui.ts"

export { Entry, Item }

export const Repo = Schema.Struct({
  root: WitString,
  branch: WitString,
  ahead: U32,
  behind: U32,
  changed: U32,
})
export type Repo = typeof Repo.Type

export const Branch = Schema.Struct({
  name: WitString,
  current: WitBool,
})
export type Branch = typeof Branch.Type

export const RepoSeen = Schema.Struct({
  repo: OptionalField(Repo),
})
export type RepoSeen = typeof RepoSeen.Type

export const DefaultBranchSeen = Schema.Struct({
  name: OptionalField(WitString),
})
export type DefaultBranchSeen = typeof DefaultBranchSeen.Type

export const BranchChanged = Schema.Struct({
  root: WitString,
  previous: WitString,
  current: WitString,
})
export type BranchChanged = typeof BranchChanged.Type

export const Branches = Schema.Struct({})
export type Branches = typeof Branches.Type

export const BranchesReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Array(Branch) }), Schema.TaggedStruct("err", { value: WitString })])
export type BranchesReply = typeof BranchesReply.Type

export const SwitchBranch = Schema.Struct({
  name: WitString,
  create: WitBool,
})
export type SwitchBranch = typeof SwitchBranch.Type

export const SwitchBranchReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Null }), Schema.TaggedStruct("err", { value: WitString })])
export type SwitchBranchReply = typeof SwitchBranchReply.Type

export const RepoOf = Schema.Struct({
  path: WitString,
})
export type RepoOf = typeof RepoOf.Type

export const RepoOfReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.NullOr(Repo) }), Schema.TaggedStruct("err", { value: WitString })])
export type RepoOfReply = typeof RepoOfReply.Type

export const BranchMenu = Schema.Struct({})
export type BranchMenu = typeof BranchMenu.Type

export const BranchMenuReply = Schema.Union([Schema.TaggedStruct("ok", { value: Schema.Array(Entry) }), Schema.TaggedStruct("err", { value: WitString })])
export type BranchMenuReply = typeof BranchMenuReply.Type

export const CurrentRepo = Schema.Struct({})
export type CurrentRepo = typeof CurrentRepo.Type

export const CurrentRepoReply = Schema.NullOr(Repo)
export type CurrentRepoReply = typeof CurrentRepoReply.Type

export const CurrentBranch = Schema.Struct({})
export type CurrentBranch = typeof CurrentBranch.Type

export const CurrentBranchReply = Schema.NullOr(Item)
export type CurrentBranchReply = typeof CurrentBranchReply.Type

export const facts = {
  "mozaic:git/repo-seen": RepoSeen,
  "mozaic:git/default-branch-seen": DefaultBranchSeen,
  "mozaic:git/branch-changed": BranchChanged,
} as const

export const requests = {
  "mozaic:git/branches": { payload: Branches, reply: BranchesReply },
  "mozaic:git/switch-branch": { payload: SwitchBranch, reply: SwitchBranchReply },
  "mozaic:git/repo-of": { payload: RepoOf, reply: RepoOfReply },
  "mozaic:git/branch-menu": { payload: BranchMenu, reply: BranchMenuReply },
} as const

export const queries = {
  "mozaic:git/current-repo": { args: CurrentRepo, reply: CurrentRepoReply },
  "mozaic:git/current-branch": { args: CurrentBranch, reply: CurrentBranchReply },
} as const
