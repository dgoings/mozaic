const CLAUDE = "Claude"

export const agentNamed = (name: string | null): string => name ?? CLAUDE

export const agentIcon = (name: string | null): string => (agentNamed(name) === CLAUDE ? "claude" : "agent")
