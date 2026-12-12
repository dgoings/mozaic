const HEREDOC = /<<-?\s*(["']?)([A-Za-z_][A-Za-z0-9_]*)\1[^\n]*\n[\s\S]*?\n\s*\2(?=\n|$)/g
const WORDS = /(?:^|[;&|(){}\n"'`]|\bdo\b|\bthen\b|\belse\b)\s*(until|while|for|done|sleep)(?=[\s;&|)"'`]|$)/g
const OPENING = new Set(["until", "while", "for"])

const withoutHeredocs = (command: string) => command.replace(HEREDOC, "")

export const waitsInALoop = (command: string) => {
  let depth = 0
  for (const match of withoutHeredocs(command).matchAll(WORDS)) {
    const word = match[1]
    if (word !== undefined && OPENING.has(word)) depth++
    else if (word === "done") depth = Math.max(0, depth - 1)
    else if (depth > 0) return true
  }
  return false
}

export const refusesWaiting = (command: string, background: boolean) => !background && waitsInALoop(command)

export const REFUSAL =
  "Don't wait by looping on sleep: it holds you for the whole wait. Start the command with run_in_background and move on to your next item; you get a notice when it ends."
