export function SidebarIcon() {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <rect x="2" y="2.5" width="12" height="11" rx="2" />
      <path d="M6.5 2.5v11" />
    </svg>
  )
}

export function SidebarRightIcon() {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <rect x="2" y="2.5" width="12" height="11" rx="2" />
      <path d="M9.5 2.5v11" />
    </svg>
  )
}

export function ChevronUpIcon() {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path d="M4 10l4-4 4 4" />
    </svg>
  )
}

export function ChevronDownIcon() {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path d="M4 6l4 4 4-4" />
    </svg>
  )
}

export function ChevronLeftIcon() {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path d="M10 4l-4 4 4 4" />
    </svg>
  )
}

export function ChevronRightIcon() {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path d="M6 4l4 4-4 4" />
    </svg>
  )
}

export function ReloadIcon() {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path d="M12.5 8a4.5 4.5 0 1 1-1.3-3.2" />
      <path d="M12.5 3v2.5H10" />
    </svg>
  )
}

export function FitIcon() {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path d="M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10" />
    </svg>
  )
}

export function PutBackIcon() {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path d="M9.5 2.5h4v4M13.5 2.5 8 8M6.5 3.5h-3a1 1 0 0 0-1 1v8a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1v-3" />
    </svg>
  )
}

const NAMED: Record<string, string> = {
  wrench:
    "M10.5 2.5a3 3 0 0 0-2.8 4.1L2.8 11.5a1.2 1.2 0 0 0 1.7 1.7l4.9-4.9a3 3 0 0 0 4.1-2.8l-1.8 1.8-1.7-.4-.4-1.7z",
  server: "M3 3h10v4H3zM3 9h10v4H3zM5 5h.01M5 11h.01",
  list: "M5 4h8M5 8h8M5 12h8M2.5 4h.01M2.5 8h.01M2.5 12h.01",
  bell: "M4 11V7a4 4 0 0 1 8 0v4l1 1.5H3zM6.5 14h3",
  bolt: "M9 1.5 3.5 9H8l-1 5.5L12.5 7H8z",
  update: "M13 8a5 5 0 1 1-1.5-3.6M13 2.5v3h-3",
  folder: "M2 4.5h4l1.5 1.5H14v6.5H2z",
  sparkle: "M8 2v3M8 11v3M2 8h3M11 8h3M4 4l2 2M10 10l2 2M12 4l-2 2M6 10l-2 2",
  "split-right": "M3 3h10a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM8 3v10",
  "split-down": "M3 3h10a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM2 8h12",
  sidebar: "M4 2.5h8a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2zM6.5 2.5v11",
  explain: "M3 3h10a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H7.5L4.5 13.5V11H3a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM5 6h6M5 8h4",
  claude: "M8 1.75v12.5M1.75 8h12.5M3.6 3.6l8.8 8.8M12.4 3.6l-8.8 8.8",
  agent: "M3.5 5.5h9v7h-9zM8 5.5V3M6 8.5h.01M10 8.5h.01M6 11h4",
  puzzle: "M3 4h2.5a1.5 1.5 0 0 1 3 0H11v2.5a1.5 1.5 0 0 1 0 3V13H8.5a1.5 1.5 0 0 0-3 0H3V9.5a1.5 1.5 0 0 0 0-3z",
  copy: "M6 6h7.5v7.5H6zM3.5 10V3.5a1 1 0 0 1 1-1H10",
  add: "M8 2.5a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11zM8 5.5v5M5.5 8h5",
  branch:
    "M4.5 2a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zM4.5 5v6M4.5 11a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zM11.5 2a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zM11.5 5v1a3 3 0 0 1-3 3h-4",
  box: "M8 1.75 13.5 4.5v7L8 14.25 2.5 11.5v-7zM2.5 4.5 8 7.25l5.5-2.75M8 7.25v7",
  flag: "M3.5 14V2.5h8.5L10.5 5.5 12 8.5H3.5",
  terminal: "M2.5 3.5h11v9h-11zM5 6.5l2 1.5-2 1.5M8.5 10H11",
  file: "M9 1.5H4a1 1 0 0 0-1 1v11a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1V5.5zM9 1.5v4h4",
  globe: "M8 2a6 6 0 1 1 0 12A6 6 0 0 1 8 2zM2 8h12M8 2c-2.2 2.2-2.2 9.8 0 12M8 2c2.2 2.2 2.2 9.8 0 12",
  send: "M2.5 8h10M9 4l4 4-4 4",
  image:
    "M3 3h10a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM2 11.5l3.5-3.5 3 3 2-2 3.5 3.5M10.5 6h.01",
  sketch: "M2 12.5c1.6-1.6 2.6-1.6 3.6 0s2 1.6 3.4 0M7.5 8.5l5-5 1.5 1.5-5 5-2 .5z",
  sliders:
    "M2.5 4h6M11.5 4h2M10 2.5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zM2.5 8h1.5M7 8h6.5M5.5 6.5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zM2.5 12h5M10.5 12h3M9 10.5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3z",
}

export function NamedIcon({ name, title }: { name: string; title: string }) {
  const path = NAMED[name]
  if (path === undefined) return <span className="rail-letter">{title.slice(0, 1).toUpperCase()}</span>
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true" data-icon={name}>
      <path d={path} />
    </svg>
  )
}
