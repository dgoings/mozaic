import { nextPlace, type Rect } from "./canvas.ts"

export type Showing = "terminal" | "claude" | "palette" | "extension" | "customize" | "new"

export type Group = "Use it" | "Change it"

export type Step = { readonly title: string; readonly how: string; readonly show: Showing; readonly group: Group }

export const STEPS: readonly Step[] = [
  {
    title: "Run a command",
    how: "Type it in a terminal and press Return. It becomes a block with its output, how long it took, and whether it worked, and its ⋮ menu can ask your agent about it.",
    show: "terminal",
    group: "Use it",
  },
  {
    title: "Type @ to ask your agent",
    how: "Start a terminal's line with @ and say what you'd like. Your agent works in that terminal's folder; ⌫ on an empty line goes back to the shell.",
    show: "claude",
    group: "Use it",
  },
  {
    title: "⌘P finds anything",
    how: "Commands, workspaces, panels, settings, and themes, by a few letters of their name.",
    show: "palette",
    group: "Use it",
  },
  {
    title: "See what an extension does",
    how: "The terminal, your agent, git, and the buttons on these rails are all extensions. Open git to see what it adds.",
    show: "extension",
    group: "Change it",
  },
  {
    title: "Change one with your agent",
    how: "Change it with your agent… makes your own copy, and your agent changes it while it rebuilds in front of you. Once you've kept a change you can offer it back.",
    show: "customize",
    group: "Change it",
  },
  {
    title: "Make your own",
    how: "New extension starts one from a template, and your agent can build it with you.",
    show: "new",
    group: "Change it",
  },
]

export const GROUPS: readonly Group[] = ["Use it", "Change it"]

export const stepsIn = (group: Group) => STEPS.filter((step) => step.group === group)

export const EXTENSIONS_PAGES: { readonly [show in "extension" | "customize" | "new"]: string } = {
  extension: "mozaic:git",
  customize: "mozaic:git",
  new: ":new",
}

export const FIRST_SIZES = { terminal: { w: 470, h: 600 }, welcome: { w: 410, h: 600 } }

export type FirstPlaces = { readonly terminal: Rect; readonly welcome: Rect }

export const firstPlaces = (): FirstPlaces => {
  const terminal = { x: 0, y: 0, ...FIRST_SIZES.terminal }
  return { terminal, welcome: nextPlace([terminal], FIRST_SIZES.welcome) }
}

export const welcomeDue = (since: string, welcomed: boolean) => since !== "" && !welcomed
