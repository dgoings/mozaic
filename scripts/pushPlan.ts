export const pushedRefs = (input: string): readonly string[] =>
  input
    .split(/\r?\n/)
    .map((line) => line.trim().split(/\s+/)[2] ?? "")
    .filter((ref) => ref !== "")

export const onlyUnder = (input: string, prefix: string): boolean => {
  const refs = pushedRefs(input)
  return prefix !== "" && refs.length > 0 && refs.every((ref) => ref.startsWith(prefix))
}
