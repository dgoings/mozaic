import { ChoiceMenu } from "./ChoiceMenu.tsx"
import type { Point } from "./canvas.ts"
import type { Connection } from "./connection.ts"
import { usePanelChoices } from "./described.ts"
import { type BodyProps, panelType } from "./panelTypes.tsx"
import type { MenuAction } from "./textMenu.ts"

export type Kinds = ReadonlyMap<string, string>

type PaneMenuProps = {
  connection: Connection
  panel: string
  kind: string
  at: Point
  before: readonly MenuAction[]
  onClose: () => void
}

export function PaneMenu({ connection, panel, kind, at, before, onClose }: PaneMenuProps) {
  const offered = usePanelChoices(connection, panel, kind)
  const choices = [...before, ...offered]
  return choices.length > 0 ? <ChoiceMenu at={at} label="Panel actions" choices={choices} onClose={onClose} /> : null
}

export function TabName({ kinds, panel }: { kinds: Kinds; panel: string }) {
  const kind = kinds.get(panel) ?? ""
  const { Name } = panelType(kind)
  return <Name panel={panel} kind={kind} />
}

type PanelBodyProps = Omit<BodyProps, "kind"> & { kinds: Kinds }

export function PanelBody({ kinds, ...body }: PanelBodyProps) {
  const kind = kinds.get(body.panel) ?? ""
  const { Body } = panelType(kind)
  return <Body {...body} kind={kind} />
}

export function PanelTools({ kinds, connection, panel }: { kinds: Kinds; connection: Connection; panel: string }) {
  const kind = kinds.get(panel) ?? ""
  const { Tools } = panelType(kind)
  return Tools ? <Tools connection={connection} panel={panel} kind={kind} /> : null
}
