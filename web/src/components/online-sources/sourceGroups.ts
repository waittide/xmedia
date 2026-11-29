const GROUP_SEPARATOR_RE = /[,，、;；]+/

export function parseSourceGroups(raw?: string | null): string[] {
  if (!raw) return []
  const seen = new Set<string>()
  const result: string[] = []
  for (const part of raw.split(GROUP_SEPARATOR_RE)) {
    const trimmed = part.trim()
    if (trimmed && !seen.has(trimmed)) {
      seen.add(trimmed)
      result.push(trimmed)
    }
  }
  return result
}

export function serializeSourceGroups(groups: readonly string[]): string {
  return parseSourceGroups(groups.join(',')).join(', ')
}

export function normalizeSourceGroupInput(raw?: string | null): string {
  return serializeSourceGroups(parseSourceGroups(raw))
}
