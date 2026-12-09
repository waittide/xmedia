<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter, type RouteLocationRaw } from 'vue-router'
import {
  LuArrowLeft,
  LuBookOpen,
  LuCheck,
  LuChevronDown,
  LuChevronRight,
  LuCloud,
  LuDatabase,
  LuDisc3,
  LuFilm,
  LuGlobe,
  LuImage,
  LuLibrary,
  LuLoader2,
  LuPlay,
  LuPlus,
  LuSearch,
  LuSparkles,
  LuTv,
  LuX,
} from 'vue-icons-plus/lu'
import { api as coreApi, withAuthToken } from '@/api/client'
import type { OnlineSourceSummaryDto } from '@/components/online-sources/types'
import { Button, Input, MediaCoverImage, Skeleton } from '@/components/ui'
import { getSwr, invalidateSwr, setSwr } from '@/composables/useSwrCache'
import { api as bookApi } from '@/domains/book/api'
import { onlineBookApi } from '@/domains/book/onlineApi'
import { api as comicApi } from '@/domains/comic/api'
import { onlineComicApi, resolveOnlineComicCoverUrl } from '@/domains/comic/onlineApi'
import { saveOnlineComicContext } from '@/domains/comic/utils/mappers'
import { api as musicApi, buildCoverUrl as buildMusicCoverUrl } from '@/domains/music/api'
import {
  onlineMusicApi,
  resolveOnlineMusicCoverUrl,
  type OnlineMusicTrackDto,
} from '@/domains/music/onlineApi'
import { usePlayerStore } from '@/domains/music/player'
import type { TrackDto } from '@/domains/music/types'
import { api as videoApi, buildPosterUrl as buildVideoPosterUrl } from '@/domains/video/api'
import { buildOnlineVideoDetailRoute } from '@/domains/video/composables/useOnlineVideoContext'
import { onlineVideoApi, resolveOnlineVideoPosterUrl } from '@/domains/video/onlineApi'
import {
  getDomainPlugin,
  isMediaKind,
  itemRoute,
  playRoute,
  type PoolPosterCardVM,
  type PoolTrackItemVM,
} from '@/sources'
import { useAppClientStore } from '@/stores/appServers'
import { useDomainStore } from '@/stores/domain'
import { useSnackbarStore } from '@/stores/snackbar'
import type { CoreLibraryDto, MediaKind } from '@/types/api'
import { resolveLocalizedName } from '@/utils/localizedName'

defineOptions({ name: 'DomainSearchView' })

interface SearchFilterPrefs {
  local: boolean
  pool: boolean
  remote: boolean
  online: boolean
  /** Empty = all mounted pool libraries */
  poolLibraryIds: string[]
  /** Empty = all enabled online plugins */
  onlineSourceIds: string[]
}

interface UnifiedCardItem {
  key: string
  title: string
  subtitle?: string
  cover: string | null
  badge?: string
  to?: RouteLocationRaw
  onClick?: () => void
  /** Pool bind support */
  poolItemId?: string
  bound?: boolean
  kind?: 'poster' | 'track'
}

interface SearchResultsCache {
  localItems: UnifiedCardItem[]
  poolItems: UnifiedCardItem[]
  onlineItems: UnifiedCardItem[]
  onlineErrors: string[]
}

function prefsStorageKey(d: MediaKind): string {
  return `xmedia:unified-search:v1:${d}`
}

function loadPrefs(d: MediaKind): SearchFilterPrefs {
  try {
    const raw = window.localStorage.getItem(prefsStorageKey(d))
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<SearchFilterPrefs>
      return {
        local: parsed.local ?? true,
        pool: parsed.pool ?? true,
        remote: parsed.remote ?? true,
        online: parsed.online ?? true,
        poolLibraryIds: Array.isArray(parsed.poolLibraryIds) ? parsed.poolLibraryIds : [],
        onlineSourceIds: Array.isArray(parsed.onlineSourceIds) ? parsed.onlineSourceIds : [],
      }
    }
  } catch {
    // ignore
  }
  // Default: ALL sources checked!
  return {
    local: true,
    pool: true,
    remote: true,
    online: true,
    poolLibraryIds: [],
    onlineSourceIds: [],
  }
}

function savePrefs(d: MediaKind, prefs: SearchFilterPrefs): void {
  try {
    window.localStorage.setItem(prefsStorageKey(d), JSON.stringify(prefs))
  } catch {
    // ignore
  }
}

const { t, locale } = useI18n()
const route = useRoute()
const router = useRouter()
const domainStore = useDomainStore()
const appClientStore = useAppClientStore()
const playerStore = usePlayerStore()
const snackbar = useSnackbarStore()

const domain = computed<MediaKind>(() => {
  const metaDomain = route.meta.domain
  if (isMediaKind(metaDomain)) return metaDomain
  return domainStore.activeDomain
})

const repositoryProtocol = computed(
  () => getDomainPlugin(domain.value).onlineSources.repositoryProtocol,
)

const remoteRepositories = computed(() => {
  if (!appClientStore.isStandaloneApp) return []
  if (repositoryProtocol.value === 'opds') return appClientStore.opdsRepositories
  if (repositoryProtocol.value === 'subsonic') return appClientStore.subsonicRepositories
  if (repositoryProtocol.value === 'jellyfin') return appClientStore.jellyfinRepositories
  return []
})

const searchInput = ref('')
const committedQuery = ref('')
const searchInputRef = ref<InstanceType<typeof Input> | null>(null)

const localRepositories = ref<CoreLibraryDto[]>([])
const onlineSources = ref<OnlineSourceSummaryDto[]>([])
const enabledOnlineSources = computed(() => onlineSources.value.filter((s) => s.enabled))
const prefs = ref<SearchFilterPrefs>(loadPrefs(domain.value))
const showLibraryPicker = ref(false)
const showPluginPicker = ref(false)

// Per-section independent search state
const localLoading = ref(false)
const localError = ref<string | null>(null)
const localItems = ref<UnifiedCardItem[]>([])

const poolLoading = ref(false)
const poolError = ref<string | null>(null)
const poolItems = ref<UnifiedCardItem[]>([])
const bindingPoolIds = ref<Set<string>>(new Set())

const onlineLoading = ref(false)
const onlineError = ref<string | null>(null)
const onlineErrors = ref<string[]>([])
const onlineItems = ref<UnifiedCardItem[]>([])

let activeAbort: AbortController | null = null
let searchSeq = 0
let sourcesSeq = 0

const hasPoolSources = computed(() => localRepositories.value.length > 0)
const hasRemoteRepositories = computed(() => remoteRepositories.value.length > 0)
const hasOnlineSources = computed(() => enabledOnlineSources.value.length > 0)

const activeScopeCount = computed(() => {
  let n = 0
  if (prefs.value.local) n += 1
  if (prefs.value.pool && hasPoolSources.value) n += 1
  if (prefs.value.remote && hasRemoteRepositories.value) n += 1
  if (prefs.value.online && hasOnlineSources.value) n += 1
  return n
})

const isSearchingAny = computed(() => localLoading.value || poolLoading.value || onlineLoading.value)

const totalResultCount = computed(
  () =>
    (prefs.value.local ? localItems.value.length : 0) +
    (prefs.value.pool && hasPoolSources.value ? poolItems.value.length : 0) +
    (prefs.value.remote && hasRemoteRepositories.value ? remoteRepositories.value.length : 0) +
    (prefs.value.online && hasOnlineSources.value ? onlineItems.value.length : 0),
)

const isSquareDomain = computed(() => domain.value === 'music')

const domainFallbackIcon = computed(() => {
  switch (domain.value) {
    case 'comic':
      return LuImage
    case 'video':
      return LuFilm
    case 'music':
      return LuDisc3
    case 'book':
    default:
      return LuBookOpen
  }
})

function updatePrefs(patch: Partial<SearchFilterPrefs>, triggerSearch = true): void {
  prefs.value = { ...prefs.value, ...patch }
  savePrefs(domain.value, prefs.value)
  if (triggerSearch && committedQuery.value.trim()) {
    void executeSearch(committedQuery.value.trim())
  }
}

function toggleScope(key: 'local' | 'pool' | 'remote' | 'online'): void {
  updatePrefs({ [key]: !prefs.value[key] })
}

function selectAllScopes(): void {
  updatePrefs({
    local: true,
    pool: true,
    remote: true,
    online: true,
    poolLibraryIds: [],
    onlineSourceIds: [],
  })
}

function isPoolLibrarySelected(id: string): boolean {
  return prefs.value.poolLibraryIds.length === 0 || prefs.value.poolLibraryIds.includes(id)
}

function togglePoolLibrary(id: string): void {
  const allIds = localRepositories.value.map((l) => l.id)
  if (prefs.value.poolLibraryIds.length === 0) {
    // Narrow to single library
    updatePrefs({ pool: true, poolLibraryIds: [id] })
    return
  }
  const set = new Set(prefs.value.poolLibraryIds)
  if (set.has(id)) set.delete(id)
  else set.add(id)
  const next = set.size === 0 || set.size >= allIds.length ? [] : Array.from(set)
  updatePrefs({ pool: true, poolLibraryIds: next })
}

function isOnlinePluginSelected(id: string): boolean {
  return prefs.value.onlineSourceIds.length === 0 || prefs.value.onlineSourceIds.includes(id)
}

function toggleOnlinePlugin(id: string): void {
  const allIds = enabledOnlineSources.value.map((s) => s.id)
  if (prefs.value.onlineSourceIds.length === 0) {
    updatePrefs({ online: true, onlineSourceIds: [id] })
    return
  }
  const set = new Set(prefs.value.onlineSourceIds)
  if (set.has(id)) set.delete(id)
  else set.add(id)
  const next = set.size === 0 || set.size >= allIds.length ? [] : Array.from(set)
  updatePrefs({ online: true, onlineSourceIds: next })
}

async function loadDomainSources(targetDomain: MediaKind): Promise<void> {
  const seq = ++sourcesSeq
  const cacheKey = `explore:sources:${targetDomain}`
  const cached = getSwr<{
    localRepositories: CoreLibraryDto[]
    onlineSources: OnlineSourceSummaryDto[]
  }>(cacheKey)
  if (cached) {
    localRepositories.value = cached.localRepositories ?? []
    onlineSources.value = cached.onlineSources
  }
  const plugin = getDomainPlugin(targetDomain)
  const [libsRes, onlineRes] = await Promise.allSettled([
    coreApi.listLibraries(targetDomain),
    plugin.onlineSources.getAdapter().listSources(),
  ])
  if (seq !== sourcesSeq) return
  if (libsRes.status === 'fulfilled') {
    localRepositories.value = libsRes.value.filter(
      (l) => l.media_kind === targetDomain && l.kind.type === 'local_mount',
    )
  }
  if (onlineRes.status === 'fulfilled') {
    onlineSources.value = onlineRes.value
  }
  setSwr(cacheKey, {
    localRepositories: localRepositories.value,
    onlineSources: onlineSources.value,
  })
  if (appClientStore.isStandaloneApp && appClientStore.repositories.length === 0) {
    await appClientStore.refreshRepositories().catch(() => {})
  }
}

async function searchLocal(d: MediaKind, kw: string): Promise<UnifiedCardItem[]> {
  if (d === 'book') {
    const res = await bookApi.searchBooks({ keyword: kw, page: 1, page_size: 24 })
    return res.items.map((book) => ({
      key: `local-book-${book.id}`,
      title: book.metadata.title,
      subtitle: book.metadata.authors.join(', ') || undefined,
      cover: book.has_cover ? bookApi.coverUrl(book.id, book.updated_at) : null,
      badge: book.format.toUpperCase(),
      to: itemRoute({ scope: 'local', domain: 'book', id: book.id }),
    }))
  }
  if (d === 'comic') {
    const list = await comicApi.listSeries({ search: kw })
    return list.slice(0, 24).map((s) => ({
      key: `local-comic-${s.id}`,
      title: s.title,
      subtitle: s.writers[0] || undefined,
      cover: s.cover_url ? withAuthToken(s.cover_url) : null,
      badge: s.chapter_count > 0 ? `${s.chapter_count}` : undefined,
      to: itemRoute({ scope: 'local', domain: 'comic', id: s.id }),
    }))
  }
  if (d === 'video') {
    const [shows, movies] = await Promise.all([
      videoApi.listShows({ search: kw }),
      videoApi.listVideos({ search: kw, kind: 'standalone' }),
    ])
    const showCards: UnifiedCardItem[] = shows.slice(0, 18).map((s) => ({
      key: `local-show-${s.id}`,
      title: s.title,
      subtitle: [s.year, s.studio].filter(Boolean).join(' · ') || undefined,
      cover: buildVideoPosterUrl(s.poster_key, 360),
      badge: s.episode_count > 0 ? `${s.watched_episode_count}/${s.episode_count}` : undefined,
      to: itemRoute({ scope: 'local', domain: 'video', id: s.id }),
    }))
    const movieCards: UnifiedCardItem[] = movies.slice(0, 12).map((v) => ({
      key: `local-video-${v.id}`,
      title: v.title,
      subtitle: [v.year, v.resolution].filter(Boolean).join(' · ') || undefined,
      cover: buildVideoPosterUrl(v.poster_key, 360),
      badge: v.container.toUpperCase(),
      to: playRoute({ scope: 'local', domain: 'video', id: v.id }),
    }))
    return [...showCards, ...movieCards]
  }
  // music
  const res = await musicApi.queryTracks({ search: kw, page: 1, page_size: 24 })
  const tracks: TrackDto[] = res.items
  return tracks.map((tr, idx) => ({
    key: `local-track-${tr.id}`,
    kind: 'track',
    title: tr.title,
    subtitle: [tr.artist_name, tr.album_title].filter(Boolean).join(' · ') || undefined,
    cover: buildMusicCoverUrl(tr.cover_key, 128),
    badge: tr.format?.toUpperCase(),
    onClick: () => playerStore.playQueue(tracks, idx),
  }))
}

async function searchPool(d: MediaKind, kw: string): Promise<UnifiedCardItem[]> {
  const plugin = getDomainPlugin(d)
  const targetLibIds =
    prefs.value.poolLibraryIds.length > 0
      ? prefs.value.poolLibraryIds
      : [undefined]

  const responses = await Promise.all(
    targetLibIds.map((libId) =>
      plugin.pool.fetchPool({ query: kw, libraryId: libId, page: 1, pageSize: 20 }, t),
    ),
  )

  const seen = new Set<string>()
  const out: UnifiedCardItem[] = []

  const pushPoster = (p: PoolPosterCardVM) => {
    if (seen.has(p.id)) return
    seen.add(p.id)
    out.push({
      key: `pool-${d}-${p.id}`,
      title: p.title,
      subtitle: p.subtitle || undefined,
      cover: p.coverUrl,
      badge: p.badgeText,
      poolItemId: p.id,
      bound: p.bound,
      to:
        d === 'video' && p.openKind === 'movie'
          ? playRoute({ scope: 'local', domain: 'video', id: p.id })
          : itemRoute({ scope: 'local', domain: d, id: p.id }),
    })
  }

  const pushTrack = (tr: PoolTrackItemVM) => {
    if (seen.has(tr.id)) return
    seen.add(tr.id)
    out.push({
      key: `pool-music-${tr.id}`,
      kind: 'track',
      title: tr.title,
      subtitle: tr.subtitle || undefined,
      cover: tr.coverUrl,
      badge: tr.formatLabel || undefined,
      poolItemId: tr.id,
      bound: tr.bound,
    })
  }

  for (const res of responses) {
    if (res.kind === 'posters') {
      res.items.forEach(pushPoster)
    } else if (res.kind === 'video-sections') {
      res.shows.forEach(pushPoster)
      res.movies.forEach(pushPoster)
    } else if (res.kind === 'tracks') {
      res.items.forEach(pushTrack)
    }
  }
  return out
}

async function searchOnline(
  d: MediaKind,
  kw: string,
  signal: AbortSignal,
): Promise<{ items: UnifiedCardItem[]; errors: string[] }> {
  const sourceIds =
    prefs.value.onlineSourceIds.length > 0 ? prefs.value.onlineSourceIds : undefined

  if (d === 'book') {
    const res = await onlineBookApi.search(kw, sourceIds, 1, { signal })
    const items: UnifiedCardItem[] = res.items.map((it, idx) => ({
      key: `online-book-${it.source_id}-${it.book.book_url}-${idx}`,
      title: it.book.name,
      subtitle: [it.book.author, it.book.last_chapter].filter(Boolean).join(' · ') || undefined,
      cover: it.book.cover_url || null,
      badge: it.source_name,
      to: itemRoute({
        scope: 'online',
        domain: 'book',
        sourceId: it.source_id,
        ref: it.book.book_url,
        hints: {
          title: it.book.name,
          author: it.book.author || undefined,
          cover: it.book.cover_url || undefined,
        },
      }),
    }))
    return {
      items,
      errors: res.errors.map((e) => `${e.source_name}: ${e.error}`),
    }
  }

  if (d === 'comic') {
    const res = await onlineComicApi.search(kw, sourceIds, 1, { signal })
    const items: UnifiedCardItem[] = res.results.map((it, idx) => {
      const cover = resolveOnlineComicCoverUrl(it.proxy_cover_url, it.cover_url, it.source_id) || null
      return {
        key: `online-comic-${it.source_id}-${it.comic_url}-${idx}`,
        title: it.title,
        subtitle: [it.author, it.last_chapter].filter(Boolean).join(' · ') || undefined,
        cover,
        badge: it.source_name,
        onClick: () => {
          saveOnlineComicContext({
            sourceId: it.source_id,
            sourceName: it.source_name,
            comicUrl: it.comic_url,
            title: it.title,
            author: it.author,
            coverUrl: cover,
            intro: null,
          })
          void router.push(
            itemRoute({
              scope: 'online',
              domain: 'comic',
              sourceId: it.source_id,
              ref: it.comic_url,
              hints: { title: it.title, cover: cover || undefined },
            }),
          )
        },
      }
    })
    return {
      items,
      errors: res.errors.map((e) => `${e.source_name}: ${e.error}`),
    }
  }

  if (d === 'video') {
    const res = await onlineVideoApi.search(kw, sourceIds, 1, { signal })
    const items: UnifiedCardItem[] = res.results.map((it, idx) => {
      const cover =
        resolveOnlineVideoPosterUrl(it.proxy_cover_url, it.cover_url, it.source_id) || null
      return {
        key: `online-video-${it.source_id}-${it.detail_url || it.vod_id}-${idx}`,
        title: it.title,
        subtitle: [it.remarks, it.year, it.area].filter(Boolean).join(' · ') || undefined,
        cover,
        badge: it.source_name,
        to: buildOnlineVideoDetailRoute({
          sourceId: it.source_id,
          sourceName: it.source_name,
          detailUrl: it.detail_url,
          videoId: it.vod_id,
          title: it.title,
          cover: cover || it.cover_url,
          remarks: it.remarks,
          year: it.year,
          area: it.area,
        }),
      }
    })
    return {
      items,
      errors: res.errors.map((e) => `${e.source_name}: ${e.error}`),
    }
  }

  // music
  const res = await onlineMusicApi.search(kw, sourceIds, 1, 24, { signal })
  const tracks: OnlineMusicTrackDto[] = res.results
  const items: UnifiedCardItem[] = tracks.map((tr, idx) => ({
    key: `online-music-${tr.source_id}-${tr.track_id}-${idx}`,
    kind: 'track',
    title: tr.title,
    subtitle: [tr.artist, tr.album].filter(Boolean).join(' · ') || undefined,
    cover: resolveOnlineMusicCoverUrl(tr.proxy_cover_url, tr.cover_url, tr.source_id) || null,
    badge: tr.source_name,
    onClick: () => playerStore.playOnlineTracks(tracks, idx),
  }))
  return {
    items,
    errors: res.errors.map((e) => `${e.source_name}: ${e.message}`),
  }
}

async function handleBindPoolItem(item: UnifiedCardItem): Promise<void> {
  if (!item.poolItemId || item.bound || bindingPoolIds.value.has(item.poolItemId)) return
  const id = item.poolItemId
  const next = new Set(bindingPoolIds.value)
  next.add(id)
  bindingPoolIds.value = next
  try {
    const plugin = getDomainPlugin(domain.value)
    const res = await plugin.pool.bindItems({ item_ids: [id] })
    poolItems.value = poolItems.value.map((p) =>
      p.poolItemId === id ? { ...p, bound: true } : p,
    )
    invalidateSwr(`${domain.value}:`)
    invalidateSwr(`unified-search:${domain.value}:`)
    snackbar.show(t('pool.boundToast', { count: res.bound_count || 1 }))
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    const cleaned = new Set(bindingPoolIds.value)
    cleaned.delete(id)
    bindingPoolIds.value = cleaned
  }
}

function buildSearchCacheKey(d: MediaKind, kw: string): string {
  return `unified-search:${d}:${kw}:${JSON.stringify(prefs.value)}`
}

async function executeSearch(kw: string): Promise<void> {
  const trimmed = kw.trim()
  if (!trimmed) return

  activeAbort?.abort()
  const controller = new AbortController()
  activeAbort = controller
  const seq = ++searchSeq
  const d = domain.value

  const cacheKey = buildSearchCacheKey(d, trimmed)
  const cached = getSwr<SearchResultsCache>(cacheKey)
  if (cached) {
    localItems.value = cached.localItems
    poolItems.value = cached.poolItems
    onlineItems.value = cached.onlineItems
    onlineErrors.value = cached.onlineErrors
  }

  localError.value = null
  poolError.value = null
  onlineError.value = null

  const runLocal = prefs.value.local
  const runPool = prefs.value.pool && hasPoolSources.value
  const runOnline = prefs.value.online && hasOnlineSources.value

  localLoading.value = runLocal && !cached
  poolLoading.value = runPool && !cached
  onlineLoading.value = runOnline && !cached

  if (!runLocal) localItems.value = []
  if (!runPool) poolItems.value = []
  if (!runOnline) {
    onlineItems.value = []
    onlineErrors.value = []
  }

  const tasks: Array<Promise<void>> = []

  if (runLocal) {
    tasks.push(
      searchLocal(d, trimmed)
        .then((items) => {
          if (seq !== searchSeq) return
          localItems.value = items
        })
        .catch((err) => {
          if (seq !== searchSeq) return
          localError.value = err instanceof Error ? err.message : String(err)
        })
        .finally(() => {
          if (seq === searchSeq) localLoading.value = false
        }),
    )
  }

  if (runPool) {
    tasks.push(
      searchPool(d, trimmed)
        .then((items) => {
          if (seq !== searchSeq) return
          poolItems.value = items
        })
        .catch((err) => {
          if (seq !== searchSeq) return
          poolError.value = err instanceof Error ? err.message : String(err)
        })
        .finally(() => {
          if (seq === searchSeq) poolLoading.value = false
        }),
    )
  }

  if (runOnline) {
    tasks.push(
      searchOnline(d, trimmed, controller.signal)
        .then(({ items, errors }) => {
          if (seq !== searchSeq) return
          onlineItems.value = items
          onlineErrors.value = errors
        })
        .catch((err) => {
          if (seq !== searchSeq || controller.signal.aborted) return
          onlineError.value = err instanceof Error ? err.message : String(err)
        })
        .finally(() => {
          if (seq === searchSeq) onlineLoading.value = false
        }),
    )
  }

  await Promise.allSettled(tasks)
  if (seq === searchSeq) {
    setSwr<SearchResultsCache>(cacheKey, {
      localItems: localItems.value,
      poolItems: poolItems.value,
      onlineItems: onlineItems.value,
      onlineErrors: onlineErrors.value,
    })
  }
}

function handleSubmit(): void {
  const q = searchInput.value.trim()
  committedQuery.value = q
  void router.replace({
    path: `/${domain.value}/search`,
    query: q ? { q } : {},
  })
  if (q) {
    void executeSearch(q)
  } else {
    localItems.value = []
    poolItems.value = []
    onlineItems.value = []
    onlineErrors.value = []
  }
}

function handleClear(): void {
  searchInput.value = ''
  committedQuery.value = ''
  activeAbort?.abort()
  localItems.value = []
  poolItems.value = []
  onlineItems.value = []
  onlineErrors.value = []
  void router.replace({ path: `/${domain.value}/search`, query: {} })
  void nextTick(() => searchInputRef.value?.focus())
}

function handleBack(): void {
  if (window.history.length > 1) {
    router.back()
  } else {
    void router.push(`/${domain.value}/library`)
  }
}

function openCard(item: UnifiedCardItem): void {
  if (item.onClick) {
    item.onClick()
  } else if (item.to) {
    void router.push(item.to)
  }
}

watch(
  domain,
  async (nextDomain) => {
    activeAbort?.abort()
    searchSeq += 1
    prefs.value = loadPrefs(nextDomain)
    showLibraryPicker.value = false
    showPluginPicker.value = false
    localLoading.value = false
    poolLoading.value = false
    onlineLoading.value = false
    localError.value = null
    poolError.value = null
    onlineError.value = null
    localItems.value = []
    poolItems.value = []
    onlineItems.value = []
    onlineErrors.value = []
    await loadDomainSources(nextDomain)
    const rawQ = typeof route.query.q === 'string' ? route.query.q.trim() : ''
    searchInput.value = rawQ
    committedQuery.value = rawQ
    if (rawQ) {
      void executeSearch(rawQ)
    }
  },
  { immediate: true },
)

onMounted(() => {
  if (!searchInput.value) {
    void nextTick(() => searchInputRef.value?.focus())
  }
})

onBeforeUnmount(() => {
  activeAbort?.abort()
})
</script>

<template>
  <div class="px-4 pt-3 pb-8 sm:px-6 sm:pt-4 sm:pb-10 lg:px-8">
    <div class="mx-auto w-full max-w-6xl space-y-4">
      <!-- 1. Unified Search Header Bar -->
      <div class="flex items-center gap-2">
        <Button
          variant="ghost"
          size="icon-sm"
          class="size-9 shrink-0 rounded-full"
          :aria-label="t('common.back')"
          @click="handleBack"
        >
          <LuArrowLeft class="size-4.5" aria-hidden="true" />
        </Button>

        <form class="relative flex min-w-0 flex-1 items-center gap-2" @submit.prevent="handleSubmit">
          <div class="relative min-w-0 flex-1">
            <LuSearch
              class="pointer-events-none absolute top-1/2 left-3.5 size-4 -translate-y-1/2 text-muted-foreground"
              aria-hidden="true"
            />
            <Input
              ref="searchInputRef"
              v-model="searchInput"
              type="search"
              :placeholder="t('unifiedSearch.placeholder')"
              class="h-10 rounded-full bg-card pl-10 pr-9 text-sm ring-1 ring-border/60 focus-visible:ring-primary/60"
            />
            <button
              v-if="searchInput"
              type="button"
              class="absolute top-1/2 right-2.5 flex size-6 -translate-y-1/2 cursor-pointer items-center justify-center rounded-full text-muted-foreground hover:bg-muted hover:text-foreground"
              :aria-label="t('common.clear')"
              @click="handleClear"
            >
              <LuX class="size-3.5" aria-hidden="true" />
            </button>
          </div>
          <Button
            type="submit"
            size="sm"
            class="h-10 shrink-0 rounded-full px-4 text-sm"
            :disabled="!searchInput.trim() || activeScopeCount === 0"
          >
            {{ t('unifiedSearch.searchBtn') }}
          </Button>
        </form>
      </div>

      <!-- 2. Interactive Source Filter Chips (ALL Checked by Default!) -->
      <div class="space-y-2">
        <div class="no-scrollbar -mx-4 flex items-center gap-1.5 overflow-x-auto px-4 sm:mx-0 sm:px-0">
          <!-- Local Personal Library -->
          <button
            type="button"
            class="inline-flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-full px-3 text-xs font-medium transition-colors"
            :class="
              prefs.local
                ? 'bg-primary text-primary-foreground shadow-2xs'
                : 'bg-muted/70 text-muted-foreground hover:bg-muted hover:text-foreground'
            "
            @click="toggleScope('local')"
          >
            <LuCheck v-if="prefs.local" class="size-3.5 shrink-0 stroke-[2.5]" aria-hidden="true" />
            <LuLibrary v-else class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{{ t('unifiedSearch.scopeLocal') }}</span>
            <span v-if="committedQuery && prefs.local" class="tabular-nums opacity-85">
              ({{ localItems.length }})
            </span>
          </button>

          <!-- Shared Pool Libraries -->
          <button
            v-if="hasPoolSources"
            type="button"
            class="inline-flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-full px-3 text-xs font-medium transition-colors"
            :class="
              prefs.pool
                ? 'bg-primary text-primary-foreground shadow-2xs'
                : 'bg-muted/70 text-muted-foreground hover:bg-muted hover:text-foreground'
            "
            @click="toggleScope('pool')"
          >
            <LuCheck v-if="prefs.pool" class="size-3.5 shrink-0 stroke-[2.5]" aria-hidden="true" />
            <LuDatabase v-else class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{{ t('unifiedSearch.scopePool') }}</span>
            <span v-if="committedQuery && prefs.pool" class="tabular-nums opacity-85">
              ({{ poolItems.length }})
            </span>
          </button>

          <!-- Remote Protocol Sources (Standalone App) -->
          <button
            v-if="hasRemoteRepositories"
            type="button"
            class="inline-flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-full px-3 text-xs font-medium transition-colors"
            :class="
              prefs.remote
                ? 'bg-primary text-primary-foreground shadow-2xs'
                : 'bg-muted/70 text-muted-foreground hover:bg-muted hover:text-foreground'
            "
            @click="toggleScope('remote')"
          >
            <LuCheck v-if="prefs.remote" class="size-3.5 shrink-0 stroke-[2.5]" aria-hidden="true" />
            <LuCloud v-else class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{{ t('unifiedSearch.scopeRemote') }}</span>
          </button>

          <!-- Enabled Online Plugins -->
          <button
            v-if="hasOnlineSources"
            type="button"
            class="inline-flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-full px-3 text-xs font-medium transition-colors"
            :class="
              prefs.online
                ? 'bg-primary text-primary-foreground shadow-2xs'
                : 'bg-muted/70 text-muted-foreground hover:bg-muted hover:text-foreground'
            "
            @click="toggleScope('online')"
          >
            <LuCheck v-if="prefs.online" class="size-3.5 shrink-0 stroke-[2.5]" aria-hidden="true" />
            <LuGlobe v-else class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{{ t('unifiedSearch.scopeOnline') }}</span>
            <span v-if="committedQuery && prefs.online" class="tabular-nums opacity-85">
              ({{ onlineItems.length }})
            </span>
          </button>

          <!-- Granular Picker Toggles -->
          <button
            v-if="localRepositories.length > 1"
            type="button"
            class="inline-flex h-8 shrink-0 cursor-pointer items-center gap-1 rounded-full bg-card px-2.5 text-xs font-medium text-muted-foreground ring-1 ring-border/60 transition-colors hover:text-foreground"
            @click="showLibraryPicker = !showLibraryPicker"
          >
            <span>{{ t('unifiedSearch.filterLibrariesToggle') }}</span>
            <LuChevronDown
              class="size-3.5 transition-transform"
              :class="showLibraryPicker ? 'rotate-180' : ''"
              aria-hidden="true"
            />
          </button>

          <button
            v-if="enabledOnlineSources.length > 1"
            type="button"
            class="inline-flex h-8 shrink-0 cursor-pointer items-center gap-1 rounded-full bg-card px-2.5 text-xs font-medium text-muted-foreground ring-1 ring-border/60 transition-colors hover:text-foreground"
            @click="showPluginPicker = !showPluginPicker"
          >
            <span>{{ t('unifiedSearch.filterPluginsToggle') }}</span>
            <LuChevronDown
              class="size-3.5 transition-transform"
              :class="showPluginPicker ? 'rotate-180' : ''"
              aria-hidden="true"
            />
          </button>
        </div>

        <!-- Expandable Per-Library Filter Pills -->
        <div
          v-if="showLibraryPicker && localRepositories.length > 1"
          class="flex flex-wrap items-center gap-1.5 rounded-xl bg-muted/40 p-2.5"
        >
          <button
            type="button"
            class="h-7 cursor-pointer rounded-full px-2.5 text-xs font-medium transition-colors"
            :class="
              prefs.poolLibraryIds.length === 0
                ? 'bg-primary/15 text-primary'
                : 'bg-background text-muted-foreground hover:text-foreground'
            "
            @click="updatePrefs({ pool: true, poolLibraryIds: [] })"
          >
            {{ t('unifiedSearch.allLibraries') }}
          </button>
          <button
            v-for="lib in localRepositories"
            :key="lib.id"
            type="button"
            class="h-7 cursor-pointer rounded-full px-2.5 text-xs font-medium transition-colors"
            :class="
              isPoolLibrarySelected(lib.id)
                ? 'bg-primary/15 text-primary'
                : 'bg-background text-muted-foreground hover:text-foreground'
            "
            @click="togglePoolLibrary(lib.id)"
          >
            {{ resolveLocalizedName(lib.name, lib.localized_names, String(locale)) }}
          </button>
        </div>

        <!-- Expandable Per-Plugin Filter Pills -->
        <div
          v-if="showPluginPicker && enabledOnlineSources.length > 1"
          class="flex flex-wrap items-center gap-1.5 rounded-xl bg-muted/40 p-2.5"
        >
          <button
            type="button"
            class="h-7 cursor-pointer rounded-full px-2.5 text-xs font-medium transition-colors"
            :class="
              prefs.onlineSourceIds.length === 0
                ? 'bg-primary/15 text-primary'
                : 'bg-background text-muted-foreground hover:text-foreground'
            "
            @click="updatePrefs({ online: true, onlineSourceIds: [] })"
          >
            {{ t('unifiedSearch.allPlugins') }}
          </button>
          <button
            v-for="src in enabledOnlineSources"
            :key="src.id"
            type="button"
            class="h-7 cursor-pointer rounded-full px-2.5 text-xs font-medium transition-colors"
            :class="
              isOnlinePluginSelected(src.id)
                ? 'bg-primary/15 text-primary'
                : 'bg-background text-muted-foreground hover:text-foreground'
            "
            @click="toggleOnlinePlugin(src.id)"
          >
            {{ src.name }}
          </button>
        </div>
      </div>

      <!-- 3. Prompt State (Before Searching) -->
      <section
        v-if="!committedQuery"
        class="flex flex-col items-center justify-center gap-2.5 rounded-2xl bg-card px-6 py-12 text-center ring-1 ring-border/45"
      >
        <div class="flex size-11 items-center justify-center rounded-2xl bg-primary/10 text-primary">
          <LuSearch class="size-5" aria-hidden="true" />
        </div>
        <h2 class="text-sm font-semibold text-foreground">{{ t('unifiedSearch.promptTitle') }}</h2>
        <p class="max-w-md text-xs leading-relaxed text-muted-foreground">
          {{ t('unifiedSearch.promptHint') }}
        </p>
      </section>

      <!-- No Scopes Selected Warning -->
      <section
        v-else-if="activeScopeCount === 0"
        class="flex flex-col items-center justify-center gap-3 rounded-2xl bg-card px-6 py-10 text-center ring-1 ring-border/45"
      >
        <p class="text-sm text-muted-foreground">{{ t('unifiedSearch.noScopesSelected') }}</p>
        <Button size="sm" variant="secondary" class="rounded-full" @click="selectAllScopes">
          {{ t('unifiedSearch.selectAllSources') }}
        </Button>
      </section>

      <!-- 4. Parallel Cross-Source Search Results -->
      <div v-else class="space-y-6">
        <!-- Empty Overall Banner -->
        <section
          v-if="!isSearchingAny && totalResultCount === 0 && !localError && !poolError && !onlineError"
          class="flex flex-col items-center justify-center gap-2 rounded-2xl bg-card px-6 py-10 text-center ring-1 ring-border/45"
        >
          <p class="text-sm font-semibold text-foreground">{{ t('unifiedSearch.emptyAllTitle') }}</p>
          <p class="text-xs text-muted-foreground">{{ t('unifiedSearch.emptyAllHint') }}</p>
        </section>

        <!-- SECTION A: Personal Library (Local) -->
        <section v-if="prefs.local" class="space-y-2.5">
          <div class="flex items-center justify-between gap-2 px-0.5">
            <div class="flex items-center gap-2">
              <LuLibrary class="size-4 text-primary" aria-hidden="true" />
              <h2 class="text-sm font-semibold text-foreground">
                {{ t('unifiedSearch.scopeLocal') }}
              </h2>
              <span class="rounded-full bg-muted px-2 py-0.5 text-[11px] font-medium tabular-nums text-muted-foreground">
                {{ localItems.length }}
              </span>
              <LuLoader2 v-if="localLoading" class="size-3.5 animate-spin text-primary" aria-hidden="true" />
            </div>
          </div>

          <div v-if="localLoading && localItems.length === 0">
            <div v-if="isSquareDomain" class="space-y-2">
              <Skeleton v-for="i in 5" :key="`sk-loc-${i}`" class="h-14 w-full rounded-xl" />
            </div>
            <div v-else class="grid grid-cols-3 gap-2.5 sm:grid-cols-5 md:grid-cols-6">
              <Skeleton v-for="i in 6" :key="`sk-loc-${i}`" class="aspect-[2/3] w-full rounded-lg" />
            </div>
          </div>
          <p v-else-if="localError" class="rounded-xl bg-destructive/10 px-3.5 py-2.5 text-xs text-destructive">
            {{ localError }}
          </p>
          <p v-else-if="localItems.length === 0" class="px-1 text-xs text-muted-foreground">
            {{ t('unifiedSearch.sectionEmpty') }}
          </p>

          <!-- Music Track Rows -->
          <div
            v-else-if="isSquareDomain"
            class="divide-y divide-border/35 overflow-hidden rounded-xl bg-card ring-1 ring-border/45"
          >
            <button
              v-for="item in localItems"
              :key="item.key"
              type="button"
              class="group flex w-full cursor-pointer items-center gap-3 px-3 py-2 text-left transition-colors hover:bg-muted/60"
              @click="openCard(item)"
            >
              <div class="size-10 shrink-0 overflow-hidden rounded-md bg-muted ring-1 ring-black/10">
                <MediaCoverImage
                  :src="item.cover"
                  :alt="item.title"
                  aspect-class="h-full w-full"
                  rounded="rounded-md"
                  cover-style="plain"
                  :fallback-icon="LuDisc3"
                  fallback-icon-class="size-4 text-muted-foreground/50"
                />
              </div>
              <div class="min-w-0 flex-1">
                <p class="truncate text-sm font-medium text-foreground group-hover:text-primary">
                  {{ item.title }}
                </p>
                <p v-if="item.subtitle" class="truncate text-xs text-muted-foreground">
                  {{ item.subtitle }}
                </p>
              </div>
              <span v-if="item.badge" class="shrink-0 rounded bg-muted px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground">
                {{ item.badge }}
              </span>
              <LuPlay class="size-4 shrink-0 text-primary" aria-hidden="true" />
            </button>
          </div>

          <!-- Poster Cards Grid (Book / Comic / Video) -->
          <div
            v-else
            class="grid grid-cols-3 gap-2.5 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6"
          >
            <button
              v-for="item in localItems"
              :key="item.key"
              type="button"
              class="group flex cursor-pointer flex-col gap-1.5 text-left outline-none"
              @click="openCard(item)"
            >
              <div class="relative aspect-[2/3] w-full overflow-hidden rounded-lg bg-muted shadow-xs ring-1 ring-black/10">
                <MediaCoverImage
                  :src="item.cover"
                  :alt="item.title"
                  aspect-class="aspect-[2/3]"
                  rounded="rounded-lg"
                  cover-style="plain"
                  :fallback-icon="domainFallbackIcon"
                  class="transition-transform duration-300 group-hover:scale-[1.03]"
                />
                <span
                  v-if="item.badge"
                  class="pointer-events-none absolute top-1 left-1 rounded bg-black/65 px-1.5 py-0.5 text-[9.5px] font-semibold leading-none text-white backdrop-blur-xs"
                >
                  {{ item.badge }}
                </span>
              </div>
              <p class="line-clamp-2 text-xs font-medium leading-tight text-foreground group-hover:text-primary">
                {{ item.title }}
              </p>
              <p v-if="item.subtitle" class="truncate text-[10.5px] text-muted-foreground">
                {{ item.subtitle }}
              </p>
            </button>
          </div>
        </section>

        <!-- SECTION B: Shared Pool Libraries (With 1-Click Bind!) -->
        <section v-if="prefs.pool && hasPoolSources" class="space-y-2.5">
          <div class="flex items-center justify-between gap-2 px-0.5">
            <div class="flex items-center gap-2">
              <LuDatabase class="size-4 text-primary" aria-hidden="true" />
              <h2 class="text-sm font-semibold text-foreground">
                {{ t('unifiedSearch.scopePool') }}
              </h2>
              <span class="rounded-full bg-muted px-2 py-0.5 text-[11px] font-medium tabular-nums text-muted-foreground">
                {{ poolItems.length }}
              </span>
              <LuLoader2 v-if="poolLoading" class="size-3.5 animate-spin text-primary" aria-hidden="true" />
            </div>
          </div>

          <div v-if="poolLoading && poolItems.length === 0">
            <div v-if="isSquareDomain" class="space-y-2">
              <Skeleton v-for="i in 5" :key="`sk-pool-${i}`" class="h-14 w-full rounded-xl" />
            </div>
            <div v-else class="grid grid-cols-3 gap-2.5 sm:grid-cols-5 md:grid-cols-6">
              <Skeleton v-for="i in 6" :key="`sk-pool-${i}`" class="aspect-[2/3] w-full rounded-lg" />
            </div>
          </div>
          <p v-else-if="poolError" class="rounded-xl bg-destructive/10 px-3.5 py-2.5 text-xs text-destructive">
            {{ poolError }}
          </p>
          <p v-else-if="poolItems.length === 0" class="px-1 text-xs text-muted-foreground">
            {{ t('unifiedSearch.sectionEmpty') }}
          </p>

          <div
            v-else-if="isSquareDomain"
            class="divide-y divide-border/35 overflow-hidden rounded-xl bg-card ring-1 ring-border/45"
          >
            <div
              v-for="item in poolItems"
              :key="item.key"
              class="flex items-center gap-3 px-3 py-2"
            >
              <div class="size-10 shrink-0 overflow-hidden rounded-md bg-muted ring-1 ring-black/10">
                <MediaCoverImage
                  :src="item.cover"
                  :alt="item.title"
                  aspect-class="h-full w-full"
                  rounded="rounded-md"
                  cover-style="plain"
                  :fallback-icon="LuDisc3"
                  fallback-icon-class="size-4 text-muted-foreground/50"
                />
              </div>
              <div class="min-w-0 flex-1">
                <p class="truncate text-sm font-medium text-foreground">{{ item.title }}</p>
                <p v-if="item.subtitle" class="truncate text-xs text-muted-foreground">{{ item.subtitle }}</p>
              </div>
              <Button
                size="xs"
                :variant="item.bound ? 'ghost' : 'secondary'"
                class="h-7 shrink-0 rounded-full px-2.5 text-xs"
                :disabled="item.bound || (item.poolItemId ? bindingPoolIds.has(item.poolItemId) : false)"
                @click="handleBindPoolItem(item)"
              >
                <LuCheck v-if="item.bound" class="size-3.5 text-emerald-500" aria-hidden="true" />
                <LuPlus v-else class="size-3.5" aria-hidden="true" />
                <span>{{ item.bound ? t('unifiedSearch.boundBadge') : t('unifiedSearch.bindBtn') }}</span>
              </Button>
            </div>
          </div>

          <div
            v-else
            class="grid grid-cols-3 gap-2.5 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6"
          >
            <article v-for="item in poolItems" :key="item.key" class="group flex flex-col gap-1.5">
              <div class="relative aspect-[2/3] w-full overflow-hidden rounded-lg bg-muted shadow-xs ring-1 ring-black/10">
                <button type="button" class="block h-full w-full cursor-pointer text-left" @click="openCard(item)">
                  <MediaCoverImage
                    :src="item.cover"
                    :alt="item.title"
                    aspect-class="aspect-[2/3]"
                    rounded="rounded-lg"
                    cover-style="plain"
                    :fallback-icon="domainFallbackIcon"
                    class="transition-transform duration-300 group-hover:scale-[1.03]"
                  />
                </button>
                <button
                  type="button"
                  class="absolute right-1.5 bottom-1.5 inline-flex h-6.5 cursor-pointer items-center gap-1 rounded-full px-2 text-[10.5px] font-semibold shadow-sm backdrop-blur-xs transition-colors"
                  :class="
                    item.bound
                      ? 'bg-emerald-600/90 text-white'
                      : 'bg-primary/90 text-primary-foreground hover:bg-primary'
                  "
                  :disabled="item.bound || (item.poolItemId ? bindingPoolIds.has(item.poolItemId) : false)"
                  @click.stop="handleBindPoolItem(item)"
                >
                  <LuCheck v-if="item.bound" class="size-3" aria-hidden="true" />
                  <LuPlus v-else class="size-3" aria-hidden="true" />
                  <span>{{ item.bound ? t('unifiedSearch.boundBadge') : t('unifiedSearch.bindBtn') }}</span>
                </button>
              </div>
              <button type="button" class="min-w-0 cursor-pointer text-left outline-none" @click="openCard(item)">
                <p class="line-clamp-2 text-xs font-medium leading-tight text-foreground group-hover:text-primary">
                  {{ item.title }}
                </p>
                <p v-if="item.subtitle" class="mt-0.5 truncate text-[10.5px] text-muted-foreground">
                  {{ item.subtitle }}
                </p>
              </button>
            </article>
          </div>
        </section>

        <!-- SECTION C: Remote Protocol Sources (Standalone App) -->
        <section v-if="prefs.remote && hasRemoteRepositories" class="space-y-2.5">
          <div class="flex items-center gap-2 px-0.5">
            <LuCloud class="size-4 text-primary" aria-hidden="true" />
            <h2 class="text-sm font-semibold text-foreground">
              {{ t('unifiedSearch.scopeRemote') }}
            </h2>
          </div>
          <div class="divide-y divide-border/35 overflow-hidden rounded-xl bg-card ring-1 ring-border/45">
            <button
              v-for="repo in remoteRepositories"
              :key="repo.id"
              type="button"
              class="group flex w-full cursor-pointer items-center gap-3 px-3.5 py-2.5 text-left transition-colors hover:bg-muted/60"
              @click="
                router.push({
                  path: `/${domain}/explore`,
                  query: { scope: 'remote', source: repo.id, q: committedQuery },
                })
              "
            >
              <span class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary">
                <LuCloud class="size-4" aria-hidden="true" />
              </span>
              <div class="min-w-0 flex-1">
                <p class="truncate text-sm font-medium text-foreground group-hover:text-primary">
                  {{
                    t('unifiedSearch.openRemoteSearch', {
                      name:
                        resolveLocalizedName(repo.name, repo.localized_names, String(locale)) ||
                        repo.url,
                    })
                  }}
                </p>
                <p class="font-mono text-[10.5px] uppercase text-muted-foreground">
                  {{ repo.protocol }}
                </p>
              </div>
              <LuChevronRight class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
            </button>
          </div>
        </section>

        <!-- SECTION D: Enabled Online Plugins -->
        <section v-if="prefs.online && hasOnlineSources" class="space-y-2.5">
          <div class="flex items-center justify-between gap-2 px-0.5">
            <div class="flex items-center gap-2">
              <LuGlobe class="size-4 text-primary" aria-hidden="true" />
              <h2 class="text-sm font-semibold text-foreground">
                {{ t('unifiedSearch.scopeOnline') }}
              </h2>
              <span class="rounded-full bg-muted px-2 py-0.5 text-[11px] font-medium tabular-nums text-muted-foreground">
                {{ onlineItems.length }}
              </span>
              <LuLoader2 v-if="onlineLoading" class="size-3.5 animate-spin text-primary" aria-hidden="true" />
            </div>
            <span
              v-if="onlineErrors.length > 0"
              class="text-[11px] text-amber-600 dark:text-amber-400"
              :title="onlineErrors.join('\n')"
            >
              {{ t('unifiedSearch.pluginErrorsSummary', { count: onlineErrors.length }) }}
            </span>
          </div>

          <div v-if="onlineLoading && onlineItems.length === 0">
            <div v-if="isSquareDomain" class="space-y-2">
              <Skeleton v-for="i in 5" :key="`sk-on-${i}`" class="h-14 w-full rounded-xl" />
            </div>
            <div v-else class="grid grid-cols-3 gap-2.5 sm:grid-cols-5 md:grid-cols-6">
              <Skeleton v-for="i in 6" :key="`sk-on-${i}`" class="aspect-[2/3] w-full rounded-lg" />
            </div>
          </div>
          <p v-else-if="onlineError" class="rounded-xl bg-destructive/10 px-3.5 py-2.5 text-xs text-destructive">
            {{ onlineError }}
          </p>
          <p v-else-if="onlineItems.length === 0" class="px-1 text-xs text-muted-foreground">
            {{ t('unifiedSearch.sectionEmpty') }}
          </p>

          <div
            v-else-if="isSquareDomain"
            class="divide-y divide-border/35 overflow-hidden rounded-xl bg-card ring-1 ring-border/45"
          >
            <button
              v-for="item in onlineItems"
              :key="item.key"
              type="button"
              class="group flex w-full cursor-pointer items-center gap-3 px-3 py-2 text-left transition-colors hover:bg-muted/60"
              @click="openCard(item)"
            >
              <div class="size-10 shrink-0 overflow-hidden rounded-md bg-muted ring-1 ring-black/10">
                <MediaCoverImage
                  :src="item.cover"
                  :alt="item.title"
                  aspect-class="h-full w-full"
                  rounded="rounded-md"
                  cover-style="plain"
                  :fallback-icon="LuSparkles"
                  fallback-icon-class="size-4 text-muted-foreground/50"
                />
              </div>
              <div class="min-w-0 flex-1">
                <p class="truncate text-sm font-medium text-foreground group-hover:text-primary">
                  {{ item.title }}
                </p>
                <p v-if="item.subtitle" class="truncate text-xs text-muted-foreground">
                  {{ item.subtitle }}
                </p>
              </div>
              <span v-if="item.badge" class="shrink-0 rounded-full bg-primary/10 px-2 py-0.5 text-[10.5px] font-medium text-primary">
                {{ item.badge }}
              </span>
              <LuPlay class="size-4 shrink-0 text-primary" aria-hidden="true" />
            </button>
          </div>

          <div
            v-else
            class="grid grid-cols-3 gap-2.5 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6"
          >
            <button
              v-for="item in onlineItems"
              :key="item.key"
              type="button"
              class="group flex cursor-pointer flex-col gap-1.5 text-left outline-none"
              @click="openCard(item)"
            >
              <div class="relative aspect-[2/3] w-full overflow-hidden rounded-lg bg-muted shadow-xs ring-1 ring-black/10">
                <MediaCoverImage
                  :src="item.cover"
                  :alt="item.title"
                  aspect-class="aspect-[2/3]"
                  rounded="rounded-lg"
                  cover-style="plain"
                  :fallback-icon="domain === 'video' ? LuTv : domainFallbackIcon"
                  class="transition-transform duration-300 group-hover:scale-[1.03]"
                />
                <span
                  v-if="item.badge"
                  class="pointer-events-none absolute top-1 left-1 max-w-[85%] truncate rounded bg-black/70 px-1.5 py-0.5 text-[9.5px] font-semibold leading-none text-white backdrop-blur-xs"
                >
                  {{ item.badge }}
                </span>
              </div>
              <p class="line-clamp-2 text-xs font-medium leading-tight text-foreground group-hover:text-primary">
                {{ item.title }}
              </p>
              <p v-if="item.subtitle" class="truncate text-[10.5px] text-muted-foreground">
                {{ item.subtitle }}
              </p>
            </button>
          </div>
        </section>
      </div>
    </div>
  </div>
</template>
