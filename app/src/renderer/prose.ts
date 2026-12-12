const PROSE_FIELDS = new Set(["text", "note", "reason", "message", "description", "feedback", "prompt", "comment"])

export const isProseField = (field: string) => PROSE_FIELDS.has(field)
