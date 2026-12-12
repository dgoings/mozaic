import { Schema } from "effect"
import { Feature as Offered } from "../generated/mozaic_ui.ts"
import type { OfferedContribution, OfferedSection } from "../generated/mozaic_window.ts"

export type Feature = {
  readonly key: string
  readonly id: string
  readonly date: string
  readonly area: string
  readonly title: string
  readonly how: string
  readonly app?: string | null
  readonly settings?: string | null
  readonly welcome?: boolean | null
  readonly developer?: boolean | null
  readonly ask?: string | null
}

const MOZAIC = "Mozaic"

export const FEATURES: readonly Feature[] = [
  {
    key: "resize-edges",
    id: "resize-edges",
    date: "2026-12-08",
    area: MOZAIC,
    title: "Resize a panel from any edge",
    how: "On the canvas, drag any edge or corner of a panel, just outside its border, to resize it; the opposite side stays put. Dragging its header still moves it.",
  },
  {
    key: "snap-panels",
    id: "snap-panels",
    date: "2026-12-08",
    area: MOZAIC,
    title: "Snap a panel to half the view",
    how: "Click a panel and press ⌃⌘ and an arrow: ← and → fit it to the left or right half of what's in view, ↑ and ↓ to the top or bottom half. ⌘O opens ⌘P with / typed, to find a file by name.",
  },
  {
    key: "palette-files",
    id: "palette-files",
    date: "2026-12-08",
    area: MOZAIC,
    title: "⌘P opens files by name",
    how: "Press ⌘P and type / and part of a file's name, such as /authts. Files from this workspace's folders show with the ones you opened lately first; Return opens one in the free space nearest the middle of your view, or brings it forward if it is open.",
  },
  {
    key: "skill-groups",
    id: "skill-groups",
    date: "2026-12-07",
    area: MOZAIC,
    title: "Skills are grouped by plugin, and each group folds",
    how: "Type / in Claude's field: every plugin is its own group with its count. Click a heading, or press the left and right arrows, to fold or open it; Option-click folds or opens all. Mozaic remembers which are folded, and typing a search opens the groups that match.",
  },
  {
    key: "sketch-opens",
    id: "sketch-opens",
    date: "2026-12-07",
    area: MOZAIC,
    title: "A sketch keeps what it opens beside it",
    how: "Click files or links in a sketch, such as a PR tour: each opens as its own panel to the sketch's right, in the order you clicked, grouped with the sketch, and the canvas pans to it without changing your zoom.",
  },
  {
    key: "hidden-actions",
    id: "hidden-actions",
    date: "2026-12-07",
    area: MOZAIC,
    title: "Hide actions you don't use",
    how: "Settings → Appearance → Selection → Hidden actions: add an action's name, such as Copy as context, and it leaves every right-click menu, ⋯ menu, and selection bar.",
    settings: "hidden actions",
  },
  {
    key: "reveal-in-files",
    id: "reveal-in-files",
    date: "2026-12-07",
    area: MOZAIC,
    title: "Reveal a file in Files",
    how: "Right-click a file, open a file panel's ⋯ menu, or press ⌘P and choose Reveal in Files: Files opens, shows the file in its folders, and takes keyboard focus there.",
  },
  {
    key: "bracket-colors",
    id: "bracket-colors",
    date: "2026-12-07",
    area: MOZAIC,
    title: "Brackets colored by depth",
    how: "Settings → Appearance → Bracket colors → By depth gives each level of nesting in code its own color, in answers, sketches, diffs, and the editor, from your theme's colors.",
    settings: "bracket colors",
  },
  {
    key: "vscode-colors-more",
    id: "vscode-colors-more",
    date: "2026-12-07",
    area: MOZAIC,
    title: "TOML, YAML, and more languages get VS Code's colors",
    how: "Open a .toml, .yaml, .cshtml, .svelte, .bicep, or Makefile, or ask Claude for a toml or yaml block: they color with VS Code's grammars in your theme's colors, as do about forty languages CodeMirror doesn't know.",
    settings: "code colors",
  },
  {
    key: "vscode-colors-editor",
    id: "vscode-colors-editor",
    date: "2026-12-07",
    area: MOZAIC,
    title: "The editor colors like answers do",
    how: "Open a file in C#, shell, or another language: the editor now uses the same VS Code grammars and your theme's colors as answers and sketches, and typing in a large file stays instant.",
    settings: "code colors",
  },
  {
    key: "vscode-colors",
    id: "vscode-colors",
    date: "2026-12-07",
    area: MOZAIC,
    title: "Code is colored the way VS Code does it",
    how: "Ask Claude for code in C#, shell, Kotlin, or an Angular template, or open a diff: answers, sketches, diffs, and shell sessions now color with VS Code's own grammars in your theme's colors, and more of the code gets a color. It matches VS Code without its language servers' extra colors.",
    settings: "code colors",
  },
  {
    key: "colored-diffs",
    id: "colored-diffs",
    date: "2026-12-07",
    area: MOZAIC,
    title: "Diffs color the code in them",
    how: "A diff in an answer or a sketch whose language is known, such as a code block marked diff typescript, now colors its code on lines tinted like a file's changes. Settings → Appearance → Code colors → Full also reaches sketches.",
    settings: "code colors",
  },
  {
    key: "long-skill-answers",
    id: "long-skill-answers",
    date: "2026-12-07",
    area: MOZAIC,
    title: "A skill's long answer opens as a panel",
    how: "Run a skill whose answer runs past 40 lines: it opens beside the terminal as a page, and the turn keeps its first line. Settings → Agent → Long skill answers → In the turn keeps it in the terminal.",
    settings: "long-skill-answers",
  },
  {
    key: "skills-menu",
    id: "skills-menu",
    date: "2026-12-07",
    area: MOZAIC,
    title: "Type / in Claude's field to pick a skill",
    how: "Type @ then /: a menu lists your skills, the project's, plugins', and Claude Code's, narrowing as you type. ⇥ or ↩ puts the skill in the field with what it takes greyed after it.",
  },
  {
    key: "panel-text-size",
    id: "panel-text-size",
    date: "2026-12-07",
    area: MOZAIC,
    title: "Zoom one panel's text",
    how: "Click a panel and press ⌘+ or ⌘−: only that panel's text changes size, and ⌘0 sets it back. With no panel focused they zoom the window as before.",
  },
  {
    key: "panels-remember-scroll",
    id: "panels-remember-scroll",
    date: "2026-12-07",
    area: MOZAIC,
    title: "Panels remember where you were",
    how: "Scroll a terminal, a file, or a page, then open another panel as a tab, dock it, or let the window reload: each comes back where you left it, and a file keeps its cursor.",
  },
  {
    key: "file-branch-chip",
    id: "file-branch-chip",
    date: "2026-12-07",
    area: MOZAIC,
    title: "A file panel shows when it's on another branch",
    how: "Open a file Claude changed in a worktree: its title says ⎇ and the branch, such as ⎇ tune, when that isn't the branch of the terminal it opened from.",
  },
  {
    key: "paths-find-their-file",
    id: "paths-find-their-file",
    date: "2026-12-07",
    area: MOZAIC,
    title: "A path in Claude's answer finds its file",
    how: "Click a bare file name, a path from a subfolder, or a path in a worktree Claude worked in: it opens that copy. Several matches ask in a menu; Settings → Opening files can open the nearest or all. Nothing found says where it looked.",
    settings: "open-files",
  },
  {
    key: "web-keeps-its-place",
    id: "web-keeps-its-place",
    date: "2026-12-07",
    area: MOZAIC,
    title: "A web page keeps its place",
    how: "A web panel stays on the same page and scroll when you open another panel as a tab, dock it, or switch workspaces, and returns there after the window reloads itself.",
  },
  {
    key: "code-excerpts-open",
    id: "code-excerpts-open",
    date: "2026-12-07",
    area: MOZAIC,
    title: "Excerpts open when Claude's answer ends",
    how: "When Claude's answer names places like src/lib.rs:42 in code marks, each opens beside its terminal as an excerpt. The next answer, or a click in Files, replaces them; edit one or double-click its title to keep it.",
  },
  {
    key: "code-excerpts",
    id: "code-excerpts",
    date: "2026-12-07",
    area: MOZAIC,
    title: "Code Claude points at opens as an excerpt",
    how: "Click a path:line in Claude's message and its file opens folded to the function the line is in. Click a bar to show 20 more lines, ⌥-click for all, or press Whole file.",
  },
  {
    key: "sidebar-tidy",
    id: "sidebar-tidy",
    date: "2026-12-05",
    area: MOZAIC,
    title: "Sidebar tabs only when there are several",
    how: "A sidebar with one app shows its title as before, and the tabs appear once a second app opens. A docked panel's Put back is now a small icon that shows when you point at its title or tab.",
  },
  {
    key: "filter-dropdown",
    id: "filter-dropdown",
    date: "2026-12-05",
    area: MOZAIC,
    title: "Filters are a dropdown",
    how: "Open Extensions: the chips are now one Show button above the search, such as Show: All 15, and Store is its last choice. Settings has Filter style to bring the chips back.",
    app: "extensions",
  },
  {
    key: "extension-icons",
    id: "extension-icons",
    date: "2026-12-05",
    area: MOZAIC,
    title: "Extensions have icons and colors",
    how: "Open Extensions: each built-in extension now shows its own icon in its own color, in the list and on its page, instead of two letters.",
    app: "extensions",
  },
  {
    key: "sidebar-tabs",
    id: "sidebar-tabs",
    date: "2026-12-05",
    area: MOZAIC,
    title: "Sidebars show one app at a time",
    how: "Each sidebar has a tab for every app open in it, so you switch instead of scrolling. ⌥-click a tab or rail button to split the sidebar, press the rail button of the app showing to hide it, and use ⌘B or ⌥⌘B to hide the left or right sidebar and ⌥⌘1 to ⌥⌘9 for the rail buttons. Settings has Sidebar layout for folding or the old stack.",
  },
  {
    key: "sketch-prototypes",
    id: "sketch-prototypes",
    date: "2026-12-05",
    area: MOZAIC,
    title: "Sketches ask one question at a time",
    how: "A sketch with options to pick is a prototype: it asks one question at a time under a row of questions, with Back, Next, and a review before Send my picks. Settings has a switch to see every question at once.",
    ask: "draw a prototype with three questions I can pick through",
  },
  {
    key: "sketch-sent-picks",
    id: "sketch-sent-picks",
    date: "2026-12-05",
    area: MOZAIC,
    title: "Send my picks, then Send and close",
    how: "Once you send a prototype's picks, it says what was sent and what your agent did with it; change a pick and Send N changes sends just that. Send and close sends and closes the sketch.",
  },
  {
    key: "drag-panel-to-dock",
    id: "drag-panel-to-dock",
    date: "2026-12-05",
    area: MOZAIC,
    title: "Drag a panel's title into a sidebar",
    how: "Drag a canvas panel by its title over the left or right sidebar or rail and let go: it docks there, before the rail button you let go over. Over the top rail it just moves.",
  },
  {
    key: "hide-whats-new",
    id: "hide-whats-new",
    date: "2026-12-05",
    area: MOZAIC,
    title: "Hide a What's new entry",
    how: "Point at an entry here and click × to hide it; Show hidden at the bottom brings them back.",
  },
  {
    key: "rail-button-menu",
    id: "rail-button-menu",
    date: "2026-12-05",
    area: MOZAIC,
    title: "Rail and Open as on a rail button",
    how: "Right-click a rail button: Rail moves it to another rail or hides it, and Open as opens it as a sidebar, panel, dialog, or popover right now and remembers the choice.",
    ask: "open Files as a dialog from the rail",
  },
  {
    key: "friendlier-whats-new",
    id: "friendlier-whats-new",
    date: "2026-12-05",
    area: MOZAIC,
    title: "A friendlier What's new",
    how: "What's new now groups what you can try under Today, This week, and Earlier, one line each; Ask your agent puts the prompt in your terminal.",
    ask: "draw how a right-click reaches an extension as a sketch",
  },
  {
    key: "update-pill",
    id: "update-pill",
    date: "2026-12-05",
    area: MOZAIC,
    title: "Update waiting in a pill",
    how: "When an update waits, the title bar says Update waiting in an amber-tinted pill, readable in every theme.",
  },
  {
    key: "title-bar-words",
    id: "title-bar-words",
    date: "2026-12-05",
    area: MOZAIC,
    title: "Words in the title bar",
    how: "The buttons at the right end of the title bar now say what they are: Find, Explain tool calls, Claude usage, and Inbox. In a narrow window the words drop out and the icons stay.",
  },
  {
    key: "list-row-marks",
    id: "list-row-marks",
    date: "2026-12-05",
    area: MOZAIC,
    title: "Marks on the List's rows",
    how: "The Overview's List now marks each panel the way its tab does: a dot while it works, amber while it waits on you, and ✕ when its last command failed. A ● after the name means unsaved edits.",
  },
  {
    key: "long-output-folds",
    id: "long-output-folds",
    date: "2026-12-05",
    area: MOZAIC,
    title: "Long command output in one line",
    how: "A command that prints more than 20 lines opens as one line, such as 301 lines · the last: done. Choose Show the output to open all of it; Copy output and your agent still get every line.",
  },
  {
    key: "sketch-notes",
    id: "sketch-notes",
    date: "2026-12-04",
    area: MOZAIC,
    title: "Notes on your picks, and Send my picks",
    how: "In a sketch your agent drew, choose Add a note… under a pick; Send my picks at the bottom sends every pick and note back.",
    ask: "draw three layouts for my settings page as a sketch, then wait for my picks",
  },
  {
    key: "settings-nine-tabs",
    id: "settings-nine-tabs",
    date: "2026-12-04",
    area: MOZAIC,
    title: "Settings in nine tabs",
    how: "Settings is now nine tabs, each with its presets row first and its settings under Customize.",
    settings: "theme",
  },
  {
    key: "sidebar-width",
    id: "sidebar-width",
    date: "2026-12-04",
    area: MOZAIC,
    title: "Make a sidebar wider",
    how: "Drag a sidebar's inner edge to make it wider or narrower; double-click it to put it back.",
  },
  {
    key: "feedback-without-gh",
    id: "feedback-without-gh",
    date: "2026-12-04",
    area: MOZAIC,
    title: "Send feedback works without gh",
    how: "Without gh signed in, Send feedback opens your issue in the browser, filled in, for you to submit.",
  },
  {
    key: "feedback-says-whats-sent",
    id: "feedback-says-whats-sent",
    date: "2026-12-05",
    area: MOZAIC,
    title: "Send feedback says what it sends",
    how: "Under Send as an issue, a line says the issue is public on GitHub, and What's sent opens to the exact lines it adds: Mozaic's and macOS's versions and the names of your extensions.",
  },
  {
    key: "naming-the-agent",
    id: "naming-the-agent",
    date: "2026-12-05",
    area: MOZAIC,
    title: "Your agent, named where it works",
    how: "Where an agent is running, Mozaic names it, and where it explains or starts one it says your agent: Send feedback's second button is Change it with your agent, and a command's menu says Ask your agent: when no agent has said its name.",
  },
  {
    key: "agent-does-what-you-do",
    id: "agent-does-what-you-do",
    date: "2026-12-04",
    area: MOZAIC,
    title: "Your agent can do what you can",
    how: "Ask your agent to dock a panel in a sidebar and put it back, or to open Welcome; its Mozaic tool calls now read in plain words.",
    ask: "dock my terminal in the left sidebar, then put it back",
  },
  {
    key: "first-run-welcome",
    id: "first-run-welcome",
    date: "2026-12-04",
    area: MOZAIC,
    title: "A first launch you can start from",
    how: "A new Mozaic shows your terminal and Welcome side by side: use it, change it, and make your own, each with a Show me.",
    app: "welcome",
  },
  {
    key: "daemon-restarts-itself",
    id: "daemon-restarts-itself",
    date: "2026-12-04",
    area: MOZAIC,
    title: "Daemon updates land by themselves",
    how: "A merge that changes the daemon restarts it once no Claude is mid-work, or when you click Deploy now; terminals keep running.",
    developer: true,
  },
  {
    key: "window-restarts-itself",
    id: "window-restarts-itself",
    date: "2026-12-04",
    area: MOZAIC,
    title: "The window restarts itself",
    how: "After a build that changes the window's main process, Mozaic restarts once you pause for ten seconds, and opens where you left it.",
    developer: true,
  },
  {
    key: "window-reloads-itself",
    id: "window-reloads-itself",
    date: "2026-12-04",
    area: MOZAIC,
    title: "The window reloads itself",
    how: "After a new build of the window, Mozaic refreshes once you pause for ten seconds, keeping your unsaved edits and what you were typing.",
    developer: true,
  },
  {
    key: "kit-blocks",
    id: "kit-blocks",
    date: "2026-12-04",
    area: MOZAIC,
    title: "Bars, headings with folds, and empty states",
    how: "Click your Claude usage on the top rail to see each limit as a bar; empty Inbox and Files, and folds under headings, look new too.",
  },
  {
    key: "button-rows-segments",
    id: "button-rows-segments",
    date: "2026-12-04",
    area: MOZAIC,
    title: "Choices as segments",
    how: "Settings options that have a few choices sit side by side as segments, and buttons on a page share one row.",
  },
  {
    key: "quiet-fills",
    id: "quiet-fills",
    date: "2026-12-04",
    area: MOZAIC,
    title: "A quieter look",
    how: "Groups are soft fills instead of outlined boxes, buttons are filled, and dim text is readable in every theme.",
  },
  {
    key: "new-panel-menu",
    id: "new-panel-menu",
    date: "2026-12-04",
    area: MOZAIC,
    title: "New panel in one place",
    how: "Right-click the canvas or press ⇧⌘N for New panel: your last three kinds first, then every kind A to Z.",
  },
  {
    key: "dock-panels",
    id: "dock-panels",
    date: "2026-11-24",
    area: MOZAIC,
    title: "Dock a panel in a sidebar",
    how: "Drag a terminal tab onto the left or right rail, or pick Dock in ▸ Left sidebar from its ⋮: it stays beside you in every workspace.",
  },
  {
    key: "mouse-back",
    id: "mouse-back",
    date: "2026-11-24",
    area: MOZAIC,
    title: "The mouse's back button",
    how: "Open an extension's page in Extensions and press your mouse's back button: it goes back to the list. On a web page in a panel, back and forward go through its history.",
    app: "extensions",
  },
  {
    key: "welcome",
    id: "welcome",
    date: "2026-11-23",
    area: MOZAIC,
    title: "A Welcome guide",
    how: "A new Mozaic opens a Welcome panel beside its first terminal: things to try, each with a Show me button. ⌘P → Show Welcome opens it again.",
    app: "welcome",
  },
  {
    key: "one-alert",
    id: "one-alert",
    date: "2026-11-23",
    area: MOZAIC,
    title: "One way to ask before closing",
    how: "Closing a panel with something running, a workspace, or an edited file asks in one alert with buttons named for what they do.",
  },
  {
    key: "your-shortcuts",
    id: "your-shortcuts",
    date: "2026-11-23",
    area: MOZAIC,
    title: "Shortcuts you choose",
    how: "Settings → Shortcuts lists every menu command with its keys: click one and press new keys; Reset goes back.",
  },
  {
    key: "settings-tabs",
    id: "settings-tabs",
    date: "2026-11-23",
    area: MOZAIC,
    title: "Settings by what's in each tab",
    how: "Settings' tabs say what they hold, like Appearance and layout or Notifications, with the theme picked from a menu.",
  },
  {
    key: "panel-names",
    id: "panel-names",
    date: "2026-11-23",
    area: MOZAIC,
    title: "Name a panel",
    how: "A panel's ⋮ menu → Rename… names it wherever it shows; Use its own name goes back.",
  },
  {
    key: "presets-in-use",
    id: "presets-in-use",
    date: "2026-11-23",
    area: MOZAIC,
    title: "Presets say when they're in use",
    how: "In Settings, a preset whose values are all in effect reads in use, and the ▾ beside one of yours renames it or moves it to the Trash.",
  },
  {
    key: "mac-shortcuts",
    id: "mac-shortcuts",
    date: "2026-11-23",
    area: MOZAIC,
    title: "Mac shortcuts for workspaces, tabs, and panels",
    how: "⌘N makes a workspace, ⌘T a terminal, ⌘1 to ⌘9 open a workspace, and ⌃Tab moves between panels; the menu bar lists them all.",
  },
  {
    key: "keyboard-throughout",
    id: "keyboard-throughout",
    date: "2026-11-23",
    area: MOZAIC,
    title: "Menus, trees, and dialogs from the keyboard",
    how: "Every menu, the Files tree, dialogs, and the Inbox work from the keyboard, and Escape in a sidebar goes back to your panel.",
  },
  {
    key: "scratch-button",
    id: "scratch-button",
    date: "2026-11-23",
    area: MOZAIC,
    title: "Ask or run from ⌘P",
    how: "Press ⌘P and type a question or a command: Ask your agent and Run in a shell are the last two rows. The pencil beside ⌘P is gone.",
  },
  {
    key: "prompt-hint",
    id: "prompt-hint",
    date: "2026-11-23",
    area: MOZAIC,
    title: "An empty prompt says what @ and ? do",
    how: "Click into a terminal with an empty prompt: faint text says @ asks Claude and ? searches your commands and prompts.",
  },
  {
    key: "numbered-names",
    id: "numbered-names",
    date: "2026-11-23",
    area: MOZAIC,
    title: "Panels with one name are numbered",
    how: "Two terminals in one folder read home and home 2 in headers, tabs, the list, and the palette.",
  },
  {
    key: "close-in-front",
    id: "close-in-front",
    date: "2026-11-23",
    area: MOZAIC,
    title: "⌘W closes what's in front",
    how: "⌘W closes the open dialog or sheet, else your tab, else your panel, asking first when something's running or unsaved.",
  },
  {
    key: "unsaved-edits",
    id: "unsaved-edits",
    date: "2026-11-23",
    area: MOZAIC,
    title: "Unsaved edits show",
    how: "A dot beside a file's name says it isn't saved, ⌘S says Saved, and closing it asks to save.",
  },
  {
    key: "find-bar",
    id: "find-bar",
    date: "2026-11-19",
    area: MOZAIC,
    title: "Find in a file or a terminal",
    how: "Press ⌘F in a file or a terminal's stream: matches are marked, Return or ⌘G goes to the next, and Escape closes it.",
  },
  {
    key: "extension-features",
    id: "extension-features",
    date: "2026-11-16",
    area: MOZAIC,
    title: "What's new comes from each extension, with Show me",
    how: "Each entry here names the extension that added it; an extension lists its own as [[feature]] tables in its mozaic.toml.",
    developer: true,
  },
  {
    key: "ext-link",
    id: "ext-link",
    date: "2026-11-13",
    area: MOZAIC,
    title: "Your own extensions",
    how: "Run mozaic ext link <extension folder> from the Mozaic checkout: it builds the folder and Mozaic loads it; ext unlink takes it out.",
    developer: true,
  },
  {
    key: "mozaic-build",
    id: "mozaic-build",
    date: "2026-11-13",
    area: MOZAIC,
    title: "Build one extension",
    how: "In the checkout, mozaic build extensions/git --into target/extensions/git rebuilds just git in seconds and the app reloads it.",
    developer: true,
  },
  {
    key: "extension-tools",
    id: "extension-tools",
    date: "2026-11-13",
    area: MOZAIC,
    title: "Extensions give Claude tools",
    how: "Ask your agent which branch is this? Claude can use the git extension's tools, and any extension can offer its own.",
    ask: "which branch is this?",
  },
  {
    key: "mozaic-tools",
    id: "mozaic-tools",
    date: "2026-11-13",
    area: MOZAIC,
    title: "Claude can see Mozaic",
    how: "Run a command that fails and ask your agent why: Claude reads its output, lists your panels, opens files, and checks git.",
    ask: "why did that fail?",
  },
  {
    key: "settings-batch-2",
    id: "settings-batch-2",
    date: "2026-11-12",
    area: MOZAIC,
    title: "Even more settings",
    how: "In Settings, Agent → Announce after, Attention, Terminal's Option as Meta, and Canvas's new panel size are new.",
  },
  {
    key: "palette-repeat",
    id: "palette-repeat",
    date: "2026-11-12",
    area: MOZAIC,
    title: "Repeat and Prompts in the palette",
    how: "Press ⌘P with a terminal in front: Repeat runs one of its recent commands again, and Prompts asks Claude one of your recent questions again.",
  },
  {
    key: "whats-new",
    id: "whats-new",
    date: "2026-11-12",
    area: MOZAIC,
    title: "What's new",
    how: "Click the sparkle on the right rail for this list; Mark all seen clears the dots.",
  },
  {
    key: "settings-batch-1",
    id: "settings-batch-1",
    date: "2026-11-12",
    area: MOZAIC,
    title: "More settings",
    how: "Open Settings (⌘,) and look under Terminal for font size and cursor, File for line wrapping, and Agent for tool calls.",
  },
  {
    key: "settings-screen",
    id: "settings-screen",
    date: "2026-11-12",
    area: MOZAIC,
    title: "One Settings screen",
    how: "Press ⌘, for every extension's settings, with a tab per extension, a description under each, and search.",
  },
  {
    key: "palette",
    id: "palette",
    date: "2026-11-12",
    area: MOZAIC,
    title: "Command palette",
    how: "Press ⌘P to jump to a workspace or panel, ask your agent, run a command in a shell, show a sidebar app, or run an action.",
  },
  {
    key: "survival",
    id: "survival",
    date: "2026-11-12",
    area: MOZAIC,
    title: "Shells survive restarts",
    how: "Shells keep running when Mozaic or its daemon restarts; a command cut off by a reboot offers Re-run.",
  },
]

const decodeFeature = Schema.decodeUnknownSync(Offered)

const area = (pkg: string) => pkg.replace(/^mozaic:/, "")

export const offeredFeatures = (
  offered: readonly OfferedContribution[],
  sections: readonly OfferedSection[],
): readonly Feature[] =>
  offered.flatMap(({ pkg, table }) => {
    try {
      const feature = decodeFeature(JSON.parse(table))
      const own = sections.some((section) => section.pkg === pkg && section.section === feature.app)
      return [
        {
          ...feature,
          key: `${pkg}/${feature.id}`,
          area: area(pkg),
          app: own ? `${pkg}/${feature.app}` : feature.app,
        },
      ]
    } catch {
      return []
    }
  })

export const welcomeApp = (features: readonly Feature[]) =>
  features.find((feature) => feature.welcome === true && feature.app)?.app ?? null

export const isSeen = (feature: Feature, seen: ReadonlySet<string>, since = "") =>
  feature.date <= since || seen.has(feature.key) || seen.has(feature.id)

export const unseen = (features: readonly Feature[], seen: ReadonlySet<string>, since = "") =>
  features.filter((feature) => !isSeen(feature, seen, since))

export const unnoticed = (
  features: readonly Feature[],
  seen: ReadonlySet<string>,
  since: string,
  noticed: ReadonlySet<string>,
) => unseen(features, seen, since).filter(({ key }) => !noticed.has(key))

const WEEK_DAYS = 7

const daysBefore = (date: string, days: number) => {
  const day = new Date(`${date}T12:00:00Z`)
  day.setUTCDate(day.getUTCDate() - days)
  return day.toISOString().slice(0, 10)
}

export const byWhen = (features: readonly Feature[], today: string) => {
  const weekStart = daysBefore(today, WEEK_DAYS - 1)
  const newestFirst = [...features].sort((one, other) => other.date.localeCompare(one.date))
  const tried = newestFirst.filter(({ developer }) => developer !== true)
  return {
    today: tried.filter(({ date }) => date >= today),
    week: tried.filter(({ date }) => date < today && date >= weekStart),
    earlier: tried.filter(({ date }) => date < weekStart),
    developers: newestFirst.filter(({ developer }) => developer === true),
  }
}

export const EARLIER_SHOWN = 10

export const shownEarlier = <A>(listed: readonly A[], open: boolean) =>
  open
    ? { shown: listed, hidden: 0 }
    : { shown: listed.slice(0, EARLIER_SHOWN), hidden: Math.max(0, listed.length - EARLIER_SHOWN) }

export const withoutHidden = <A extends { readonly key: string }>(listed: readonly A[], hidden: ReadonlySet<string>) =>
  listed.filter(({ key }) => !hidden.has(key))
