import type { OpdsDownloadLinkDto, OpdsEntryDto } from '@/api/appHost'

export interface TaggedOpdsEntry {
  sourceId: string
  sourceName: string
  entry: OpdsEntryDto
}

const OPDS_STANDARD_LABEL_KEYS: Record<string, string> = {
  'recently added': 'repository.opdsNavLabels.recentlyAdded',
  'new arrivals': 'repository.opdsNavLabels.recentlyAdded',
  'all books': 'repository.opdsNavLabels.allBooks',
  'all books (a-z)': 'repository.opdsNavLabels.allBooks',
  'continue reading': 'repository.opdsNavLabels.continueReading',
  'keep reading': 'repository.opdsNavLabels.continueReading',
  'my favorites': 'repository.opdsNavLabels.favorites',
  favorites: 'repository.opdsNavLabels.favorites',
  libraries: 'repository.opdsNavLabels.libraries',
  'by library': 'repository.opdsNavLabels.libraries',
  'comic libraries': 'repository.opdsNavLabels.libraries',
  authors: 'repository.opdsNavLabels.authors',
  'by author': 'repository.opdsNavLabels.authors',
  tags: 'repository.opdsNavLabels.tags',
  'by tag': 'repository.opdsNavLabels.tags',
  'tags & genres': 'repository.opdsNavLabels.tagsAndGenres',
  genres: 'repository.opdsNavLabels.genres',
  'personal shelves': 'repository.opdsNavLabels.shelves',
  shelves: 'repository.opdsNavLabels.shelves',
  'shelves & favorites': 'repository.opdsNavLabels.shelvesAndFavorites',
  'latest updated': 'repository.opdsNavLabels.latestUpdated',
  'latest updated series': 'repository.opdsNavLabels.latestUpdated',
  'recently updated': 'repository.opdsNavLabels.latestUpdated',
  'all series': 'repository.opdsNavLabels.allSeries',
  'all comic series': 'repository.opdsNavLabels.allSeries',
  series: 'repository.opdsNavLabels.series',
  collections: 'repository.opdsNavLabels.collections',
  'read lists': 'repository.opdsNavLabels.readLists',
  'reading lists': 'repository.opdsNavLabels.readLists',
  publishers: 'repository.opdsNavLabels.publishers',
  'on deck': 'repository.opdsNavLabels.onDeck',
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
