import type { OpdsDownloadLinkDto, OpdsEntryDto } from '@/api/appHost'

export interface TaggedOpdsEntry {
  sourceId: string
  sourceName: string
  entry: OpdsEntryDto
}

const OPDS_STANDARD_LABEL_KEYS: Record<string, string> = {
  'recently added': 'remote.opdsNavLabels.recentlyAdded',
  'new arrivals': 'remote.opdsNavLabels.recentlyAdded',
  'all books': 'remote.opdsNavLabels.allBooks',
  'all books (a-z)': 'remote.opdsNavLabels.allBooks',
  'continue reading': 'remote.opdsNavLabels.continueReading',
  'keep reading': 'remote.opdsNavLabels.continueReading',
  'my favorites': 'remote.opdsNavLabels.favorites',
  favorites: 'remote.opdsNavLabels.favorites',
  libraries: 'remote.opdsNavLabels.libraries',
  'by library': 'remote.opdsNavLabels.libraries',
  'comic libraries': 'remote.opdsNavLabels.libraries',
  authors: 'remote.opdsNavLabels.authors',
  'by author': 'remote.opdsNavLabels.authors',
  tags: 'remote.opdsNavLabels.tags',
  'by tag': 'remote.opdsNavLabels.tags',
  'tags & genres': 'remote.opdsNavLabels.tagsAndGenres',
  genres: 'remote.opdsNavLabels.genres',
  'personal shelves': 'remote.opdsNavLabels.shelves',
  shelves: 'remote.opdsNavLabels.shelves',
  'shelves & favorites': 'remote.opdsNavLabels.shelvesAndFavorites',
  'latest updated': 'remote.opdsNavLabels.latestUpdated',
  'latest updated series': 'remote.opdsNavLabels.latestUpdated',
  'recently updated': 'remote.opdsNavLabels.latestUpdated',
  'all series': 'remote.opdsNavLabels.allSeries',
  'all comic series': 'remote.opdsNavLabels.allSeries',
  series: 'remote.opdsNavLabels.series',
  collections: 'remote.opdsNavLabels.collections',
  'read lists': 'remote.opdsNavLabels.readLists',
  'reading lists': 'remote.opdsNavLabels.readLists',
  publishers: 'remote.opdsNavLabels.publishers',
  'on deck': 'remote.opdsNavLabels.onDeck',
}

export function formatOpdsNavTitle(
  raw: string,
  t: (key: string) => string,
  locale: string,
): string {
  const trimmed = raw.trim()
  if (!trimmed) return raw

  if (trimmed.includes(' / ')) {
    const parts = trimmed
      .split(' / ')
      .map((p) => p.trim())
      .filter(Boolean)
    if (parts.length === 2) {
      const enKey = OPDS_STANDARD_LABEL_KEYS[parts[0]!.toLowerCase()]
      if (enKey) return t(enKey)
      return locale.startsWith('zh') ? parts[1]! : parts[0]!
    }
  }

  const key = OPDS_STANDARD_LABEL_KEYS[trimmed.toLowerCase()]
  return key ? t(key) : trimmed
}

export function formatOpdsUpdatedDate(
  raw: string | null | undefined,
  locale: string,
): string {
  if (!raw) return ''
  const date = new Date(raw)
  if (Number.isNaN(date.getTime())) return raw
  return date.toLocaleDateString(locale || undefined, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
  })
}

export function opdsImportKey(sourceId: string, href: string): string {
  return `${sourceId}::${href}`
}

export function buildOpdsFilename(entry: OpdsEntryDto, dl: OpdsDownloadLinkDto): string {
  const safeBase = (entry.title || 'book')
    .replace(/[\\/:*?"<>|]+/g, '_')
    .trim()
    .slice(0, 120)
  const ext = dl.format.replace(/^\.+/, '').toLowerCase()
  return ext ? `${safeBase}.${ext}` : safeBase
}
