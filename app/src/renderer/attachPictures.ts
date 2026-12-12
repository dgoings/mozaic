import { discardPicture, fitPicture, keepPicture } from "./bridge.ts"

export const PICTURE_TYPES: readonly string[] = ["image/png", "image/jpeg", "image/gif"]

export const PASTED = "Pasted picture"

export type Offered = {
  readonly file: File
  readonly name: string
  readonly fit: (file: File) => ReturnType<typeof fitPicture>
}

export const isPicture = ({ type }: Pick<File, "type">) => PICTURE_TYPES.includes(type)

export const picturesIn = (files: Iterable<File>): readonly File[] => [...files].filter(isPicture)

export const hasFiles = (types: readonly string[] | undefined) => types?.includes("Files") === true

export const pasted = (file: File): Offered => ({
  file,
  name: PASTED,
  fit: async (picture) => keepPicture(new Uint8Array(await picture.arrayBuffer())),
})

export const dropped = (file: File): Offered => ({ file, name: file.name, fit: fitPicture })

export const dropWords = (title: string) => `Drop to attach it for ${title}`

export type Attach = (path: string, name: string) => Promise<string | undefined>

export const attachAll = async (offered: readonly Offered[], attach: Attach): Promise<string | undefined> => {
  for (const { file, name, fit } of offered) {
    const fitted = await fit(file)
    if ("problem" in fitted) return fitted.problem
    const problem = await attach(fitted.path, name)
    discardPicture(fitted.path)
    if (problem !== undefined) return problem
  }
  return undefined
}
