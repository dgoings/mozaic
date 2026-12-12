import type { Box } from "../main/pictures.ts"
import { capturePanel } from "./bridge.ts"

const nextFrame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()))

export const boxOf = ({ x, y, width, height }: DOMRect): Box => ({ x, y, width, height })

export const filled = (description: string, title: string | null) =>
  description.replaceAll("{panel}", title ?? "this panel")

export const takePicture = async (panel: string): Promise<string> => {
  const found = document.querySelector(`[data-panel="${CSS.escape(panel)}"]`)
  if (!found) throw new Error("There's no panel to take a picture of")
  await nextFrame()
  await nextFrame()
  const taken = await capturePanel(boxOf(found.getBoundingClientRect()))
  if ("problem" in taken) throw new Error(taken.problem)
  return taken.path
}
