import type { LocaleCode } from '@/types/api'

export interface SupportedLocaleOption {
  code: LocaleCode
  nativeLabel: string
}

export const SUPPORTED_LOCALE_OPTIONS: readonly SupportedLocaleOption[] = [
  { code: 'zh-CN', nativeLabel: '简体中文' },
  { code: 'en-US', nativeLabel: 'English' },
]

export type RepositorySourceType = 'local' | 'remote'

const REPOSITORY_TYPE_RANK: Record<RepositorySourceType, number> = {
  local: 0,
  remote: 1,
}

export function resolveLocalizedName(
  defaultName: string,
  localizedNames: Record<string, string> | null | undefined,
  locale: string,
): string {
  if (localizedNames) {
    const exact = localizedNames[locale]?.trim()
    if (exact) return exact

    const lowerLocale = locale.toLowerCase()
    const langPrefix = lowerLocale.split('-')[0]
    for (const [key, value] of Object.entries(localizedNames)) {
      const trimmed = value?.trim()
      if (!trimmed) continue
      const lowerKey = key.toLowerCase()
      if (lowerKey === lowerLocale || lowerKey.split('-')[0] === langPrefix) {
        return trimmed
      }
    }
  }
  return defaultName
}

export function sanitizeLocalizedNames(
  raw: Record<string, string> | null | undefined,
): Record<string, string> {
  const out: Record<string, string> = {}
  if (!raw) return out
  for (const [rawKey, rawVal] of Object.entries(raw)) {
    const key = rawKey.trim()
    const val = rawVal.trim()
    if (key && val) {
      out[key] = val
    }
  }
  return out
}

export function areLocalizedNamesEqual(
  a: Record<string, string> | null | undefined,
  b: Record<string, string> | null | undefined,
): boolean {
  const cleanA = sanitizeLocalizedNames(a)
  const cleanB = sanitizeLocalizedNames(b)
  const keysA = Object.keys(cleanA).sort()
  const keysB = Object.keys(cleanB).sort()
  if (keysA.length !== keysB.length) return false
  return keysA.every((key, idx) => key === keysB[idx] && cleanA[key] === cleanB[key])
}

export function compareRepositoriesByTypeAndName<
  T extends { type: RepositorySourceType; name: string; id: string },
>(a: T, b: T, locale: string): number {
  const typeDiff = REPOSITORY_TYPE_RANK[a.type] - REPOSITORY_TYPE_RANK[b.type]
  if (typeDiff !== 0) return typeDiff
  const nameDiff = a.name.localeCompare(b.name, locale, {
    numeric: true,
    sensitivity: 'base',
  })
  if (nameDiff !== 0) return nameDiff
  return a.id.localeCompare(b.id)
}

export function sortExploreRepositories<
  T extends { type: RepositorySourceType; name: string; id: string },
>(items: readonly T[], locale: string): T[] {
  return [...items].sort((a, b) => compareRepositoriesByTypeAndName(a, b, locale))
}
