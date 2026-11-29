import type { RouteLocationRaw, Router } from 'vue-router'
import type {
  OnlineBrowseCategory,
  OnlineSearchErrorItem,
} from '@/components/online-sources/onlineSearchBrowseTypes'
import type { PluginHomeSectionDto } from '@/components/online-sources/types'
import type { DomainPoolFetchResult } from '@/sources'
import type { MediaKind } from '@/types/api'

const MAX_SCROLL_ENTRIES = 80
const ONLINE_SNAPSHOT_TTL_MS = 30 * 60 * 1000
const POOL_SNAPSHOT_TTL_MS = 30 * 60 * 1000
const POPSTATE_WINDOW_MS = 900

const scrollMap = new Map<string, number>()
let lastWorkspaceFullPath: string | null = null
let lastPopstateTs = 0
let explicitBackIntent = false
let popstateBound = false

export interface OnlineBrowseSessionSnapshot {
  sources: unknown[]
  selectedSourceIds: string[]
  keyword: string
  hasSearched: boolean
  lastSearchKeyword: string
  lastSearchSourceIds: string[]
  lastSearchFilters: Record<string, unknown> | null
  searchFilters: Record<string, unknown>
  searchPage: number
  hasMoreResults: boolean
  searchResults: unknown[]
  searchErrors: OnlineSearchErrorItem[]
  browsePage: number
  hasMoreBrowse: boolean
  browseCategories: OnlineBrowseCategory[]
  activeCategoryId: string | null
  browseItems: unknown[]
  homeSections: PluginHomeSectionDto<unknown>[]
  exploreSupported: boolean
  exploreActivated: boolean
  savedAt: number
}

export interface PoolBrowseSessionSnapshot {
  selectedLibraryId: string | null
  page: number
  searchQuery: string
  total: number
  poolResult: DomainPoolFetchResult
  savedAt: number
}

const onlineSnapshots = new Map<string, OnlineBrowseSessionSnapshot>()
const poolSnapshots = new Map<MediaKind, PoolBrowseSessionSnapshot>()

function ensurePopstateListener(): void {
  if (popstateBound || typeof window === 'undefined') return
  popstateBound = true
  window.addEventListener(
    'popstate',
    () => {
      lastPopstateTs = Date.now()
    },
    { passive: true },
  )
}

function cleanPathname(pathOrFullPath: string): string {
  const withoutHash = pathOrFullPath.split('#')[0] ?? pathOrFullPath
  return withoutHash.split('?')[0] ?? withoutHash
}

export function isTransientPlaybackOrAuthPath(pathOrFullPath: string): boolean {
  const p = cleanPathname(pathOrFullPath)
  return (
    p === '/login' ||
    p === '/setup' ||
    p.startsWith('/book/play') ||
    p.startsWith('/book/read') ||
    p.startsWith('/book/online/read') ||
    p.startsWith('/comic/play') ||
    p.startsWith('/comic/read') ||
    p.startsWith('/comic/online/read') ||
    p.startsWith('/video/play') ||
    p.startsWith('/video/watch') ||
    p.startsWith('/video/online/watch')
  )
}

function isDetailOrPlaybackPath(pathOrFullPath: string | null | undefined): boolean {
  if (!pathOrFullPath) return false
  if (isTransientPlaybackOrAuthPath(pathOrFullPath)) return true
  const p = cleanPathname(pathOrFullPath)
  return /^\/(book|comic|music|video)\/items?(\/|$)/.test(p)
}

function isBrowseOverviewPath(pathOrFullPath: string): boolean {
  const p = cleanPathname(pathOrFullPath)
  return (
    /^\/(book|comic|music|video)(\/library|\/explore|\/history|\/settings)?$/.test(p) ||
    p.startsWith('/settings')
  )
}

export function saveRouteScroll(fullPath: string, scrollTop: number): void {
  ensurePopstateListener()
  if (!fullPath) return
  if (scrollMap.has(fullPath)) {
    scrollMap.delete(fullPath)
  }
  scrollMap.set(fullPath, Math.max(0, Math.round(scrollTop)))
  if (scrollMap.size > MAX_SCROLL_ENTRIES) {
    const oldest = scrollMap.keys().next().value
    if (oldest !== undefined) {
      scrollMap.delete(oldest)
    }
  }
}

export function getSavedRouteScroll(fullPath: string): number {
  return scrollMap.get(fullPath) ?? 0
}

export function rememberLastWorkspaceRoute(fullPath: string): void {
  ensurePopstateListener()
  if (fullPath) {
    lastWorkspaceFullPath = fullPath
  }
}

export function getLastWorkspaceRoute(): string | null {
  return lastWorkspaceFullPath
}

export function markBackNavigationIntent(): void {
  ensurePopstateListener()
  explicitBackIntent = true
}

export function consumeShouldRestoreScroll(
  toFullPath: string,
  fromFullPath: string | null,
): boolean {
  ensurePopstateListener()
  const hadExplicitBack = explicitBackIntent
  explicitBackIntent = false

  const hadRecentPopstate = Date.now() - lastPopstateTs < POPSTATE_WINDOW_MS
  if (hadExplicitBack || hadRecentPopstate) {
    lastPopstateTs = 0
    return true
  }

  if (
    isDetailOrPlaybackPath(fromFullPath) &&
    isBrowseOverviewPath(toFullPath) &&
    scrollMap.has(toFullPath)
  ) {
    return true
  }

  return false
}

export function navigateBackOrFallback(
  router: Router,
  fallback: RouteLocationRaw,
  options?: { replaceFallback?: boolean },
): void {
  ensurePopstateListener()
  const prev =
    typeof window !== 'undefined'
      ? (window.history.state as { back?: unknown } | null)?.back
      : null

  if (
    typeof prev === 'string' &&
    prev.startsWith('/') &&
    !isTransientPlaybackOrAuthPath(prev)
  ) {
    markBackNavigationIntent()
    router.back()
    return
  }

  markBackNavigationIntent()
  if (options?.replaceFallback) {
    void router.replace(fallback)
  } else {
    void router.push(fallback)
  }
}

export function saveOnlineBrowseSnapshot(
  domain: string,
  snapshot: Omit<OnlineBrowseSessionSnapshot, 'savedAt'>,
): void {
  if (!domain) return
  onlineSnapshots.set(domain, {
    ...snapshot,
    savedAt: Date.now(),
  })
}

export function getOnlineBrowseSnapshot(domain: string): OnlineBrowseSessionSnapshot | null {
  if (!domain) return null
  const snap = onlineSnapshots.get(domain)
  if (!snap) return null
  if (Date.now() - snap.savedAt > ONLINE_SNAPSHOT_TTL_MS) {
    onlineSnapshots.delete(domain)
    return null
  }
  return snap
}

export function clearOnlineBrowseSnapshot(domain?: string): void {
  if (domain) {
    onlineSnapshots.delete(domain)
  } else {
    onlineSnapshots.clear()
  }
}

export function savePoolBrowseSnapshot(
  domain: MediaKind,
  snapshot: Omit<PoolBrowseSessionSnapshot, 'savedAt'>,
): void {
  poolSnapshots.set(domain, {
    ...snapshot,
    savedAt: Date.now(),
  })
}

export function getPoolBrowseSnapshot(domain: MediaKind): PoolBrowseSessionSnapshot | null {
  const snap = poolSnapshots.get(domain)
  if (!snap) return null
  if (Date.now() - snap.savedAt > POOL_SNAPSHOT_TTL_MS) {
    poolSnapshots.delete(domain)
    return null
  }
  return snap
}

export function clearPoolBrowseSnapshot(domain?: MediaKind): void {
  if (domain) {
    poolSnapshots.delete(domain)
  } else {
    poolSnapshots.clear()
  }
}

export function clearAllBrowseSessions(): void {
  scrollMap.clear()
  onlineSnapshots.clear()
  poolSnapshots.clear()
  lastWorkspaceFullPath = null
  explicitBackIntent = false
}
