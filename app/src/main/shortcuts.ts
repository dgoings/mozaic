export type MenuCommand = { readonly command: string; readonly label: string; readonly keys: string }

export type Shortcuts = Readonly<Record<string, string>>

const ARROWS = [
  ["Left", "left"],
  ["Right", "right"],
  ["Up", "up"],
  ["Down", "down"],
] as const

const RESIZES = { left: "Narrower", right: "Wider", up: "Shorter", down: "Taller" } as const

export const NEW: readonly MenuCommand[] = [
  { command: "new-workspace", label: "New Workspace…", keys: "CmdOrCtrl+N" },
  { command: "new-terminal", label: "New Terminal", keys: "CmdOrCtrl+T" },
  { command: "new-panel", label: "New Panel…", keys: "Shift+CmdOrCtrl+N" },
]

export const OPENING: readonly MenuCommand[] = [{ command: "open-file", label: "Open File…", keys: "CmdOrCtrl+O" }]

export const CLOSING: readonly MenuCommand[] = [{ command: "close", label: "Close", keys: "CmdOrCtrl+W" }]

export const STEPS: readonly MenuCommand[] = [
  { command: "next-tab", label: "Next Tab", keys: "Shift+CmdOrCtrl+]" },
  { command: "previous-tab", label: "Previous Tab", keys: "Shift+CmdOrCtrl+[" },
  { command: "next-panel", label: "Next Panel", keys: "Ctrl+Tab" },
  { command: "previous-panel", label: "Previous Panel", keys: "Ctrl+Shift+Tab" },
]

export const WORKSPACES: readonly MenuCommand[] = Array.from({ length: 9 }, (_, at) => ({
  command: `workspace-${at + 1}`,
  label: `Workspace ${at + 1}`,
  keys: `CmdOrCtrl+${at + 1}`,
}))

export const SIDEBARS: readonly MenuCommand[] = [
  { command: "toggle-left-sidebar", label: "Hide or Show Left Sidebar", keys: "CmdOrCtrl+B" },
  { command: "toggle-right-sidebar", label: "Hide or Show Right Sidebar", keys: "Alt+CmdOrCtrl+B" },
  ...Array.from({ length: 9 }, (_, at) => ({
    command: `show-rail-${at + 1}`,
    label: `Rail Button ${at + 1}`,
    keys: `Alt+CmdOrCtrl+${at + 1}`,
  })),
]

export const MOVES: readonly MenuCommand[] = ARROWS.map(([key, way]) => ({
  command: `move-${way}`,
  label: `Move Panel ${key}`,
  keys: `Alt+CmdOrCtrl+${key}`,
}))

export const RESIZING: readonly MenuCommand[] = ARROWS.map(([key, way]) => ({
  command: `resize-${way}`,
  label: `Make Panel ${RESIZES[way]}`,
  keys: `Shift+Alt+CmdOrCtrl+${key}`,
}))

export const SPLITS: readonly MenuCommand[] = [
  { command: "split-right", label: "Split Right", keys: "" },
  { command: "split-down", label: "Split Down", keys: "" },
  { command: "split-alone", label: "Show Pane Alone or Back to Split", keys: "" },
]

export const SNAPS: readonly MenuCommand[] = ARROWS.map(([key, way]) => ({
  command: `snap-${way}`,
  label: `Snap Panel ${key}`,
  keys: `Ctrl+CmdOrCtrl+${key}`,
}))

export const VIEW: readonly MenuCommand[] = [
  { command: "zoom-reset", label: "Actual Size", keys: "CmdOrCtrl+0" },
  { command: "zoom-in", label: "Zoom In", keys: "CmdOrCtrl+Plus" },
  { command: "zoom-out", label: "Zoom Out", keys: "CmdOrCtrl+-" },
]

export const AGENT: readonly MenuCommand[] = [
  { command: "start-thread", label: "Start a Thread…", keys: "Alt+CmdOrCtrl+M" },
]

export const MENU_COMMANDS: readonly { readonly menu: string; readonly commands: readonly MenuCommand[] }[] = [
  { menu: "File", commands: [...NEW, ...OPENING, ...CLOSING] },
  { menu: "View", commands: VIEW },
  { menu: "Go", commands: [...STEPS, ...WORKSPACES, ...SIDEBARS] },
  { menu: "Agent", commands: AGENT },
  { menu: "Window", commands: [...SPLITS, ...MOVES, ...RESIZING, ...SNAPS] },
]

export const keysFor = ({ command, keys }: MenuCommand, chosen: Shortcuts) => chosen[command] ?? keys

export const isShortcuts = (value: unknown): value is Shortcuts =>
  typeof value === "object" &&
  value !== null &&
  !Array.isArray(value) &&
  Object.values(value).every((keys) => typeof keys === "string")
