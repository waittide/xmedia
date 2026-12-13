import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { useRoute, useRouter, type LocationQueryRaw } from 'vue-router'
import { getSwr, invalidateSwr, setSwr } from '@/composables/useSwrCache'
import type { SelectOption } from '@/components/ui'
import { api } from '@/domains/video/api'
import { useVideoI18n as useI18n } from '@/domains/video/i18n'
import { useVideoStore } from '@/domains/video/store'
import type {
  ShowSummaryDto,
  VideoKindFilter,
  VideoSortBy,
  VideoSummaryDto,
} from '@/domains/video/types'
import { useSourceFilter, type SourceScope } from '@/sources'
import { useUploadStore } from '@/stores/uploads'

export type VideoLibraryView = 'items' | 'shows' | 'movies' | 'episodes' | 'genres' | 'tags'

export type VideoCatalogEntry =
  | { kind: 'show'; key: string; show: ShowSummaryDto }
  | { kind: 'movie'; key: string; video: VideoSummaryDto }

const VALID_VIEWS: readonly VideoLibraryView[] = [
  'items',
  'shows',
  'movies',
  'episodes',
  'genres',
  'tags',
]

function isValidView(raw: string): raw is VideoLibraryView {
  return (VALID_VIEWS as readonly string[]).includes(raw)
}

function isVideoSortBy(raw: string): raw is VideoSortBy {
  return raw === 'title' || raw === 'year' || raw === 'duration' || raw === 'created_at'
}

export interface UseVideoLibraryCatalogOptions {
  submitOnlineKeyword: (keyword: string) => void
  clearOnlineKeyword: () => void
  refreshOnlineSearch: () => Promise<void>
}

export function useVideoLibraryCatalog(options: UseVideoLibraryCatalogOptions) {
  const { t } = useI18n()
  const { t: globalT } = useGlobalI18n()
  const route = useRoute()
  const router = useRouter()
  const videoStore = useVideoStore()
  const uploadStore = useUploadStore()

  const sourceFilter = useSourceFilter('video')

  const filterSheetOpen = ref(false)
  const editingVideo = ref<VideoSummaryDto | null>(null)

  const videos = ref<VideoSummaryDto[]>([])
  const shows = ref<ShowSummaryDto[]>([])
  const localLoading = ref(false)
  const localError = ref<string | null>(null)
  const manualRefreshing = ref(false)

  let fetchSeq = 0
  let searchDebounceTimer: ReturnType<typeof setTimeout> | null = null

  function readQueryStr(key: string): string {
    const raw = route.query[key]
    if (typeof raw === 'string') return raw.trim()
    if (Array.isArray(raw)) {
      const first = raw.find((v): v is string => typeof v === 'string' && v.trim().length > 0)
      return first?.trim() ?? ''
    }
    return ''
  }

  const activeScope = computed<SourceScope>(() => {
    const scope = sourceFilter.filter.value.scope
    return scope === 'online' || scope === 'pool' ? scope : 'local'
  })
  const onlineSourceId = computed<string | null>(() => sourceFilter.filter.value.sourceId)

  const activeView = computed<VideoLibraryView>(() => {
    const raw = readQueryStr('view')
    return isValidView(raw) ? raw : 'items'
  })

  const selectedLibrary = computed(() => readQueryStr('library'))
  const selectedGenre = computed(() => readQueryStr('genre'))
  const selectedTag = computed(() => readQueryStr('tag'))
  const kindFilter = computed<VideoKindFilter>(() => {
    if (activeView.value === 'movies') return 'standalone'
    if (activeView.value === 'episodes') return 'episodes'
    const raw = readQueryStr('kind')
    if (raw === 'standalone' || raw === 'episodes') return raw
    return 'all'
  })

  const sortBy = computed<VideoSortBy>(() => {
    const raw = readQueryStr('sort')
    return isVideoSortBy(raw) ? raw : 'created_at'
  })
  const sortOrder = computed<'asc' | 'desc'>(() => {
    const raw = readQueryStr('order')
    if (raw === 'asc' || raw === 'desc') return raw
    return sortBy.value === 'title' ? 'asc' : 'desc'
  })
  const sortKey = computed(() => `${sortBy.value}:${sortOrder.value}`)

  const routeQueryQ = computed(() => readQueryStr('q'))
  const searchInput = ref(routeQueryQ.value)

  watch(routeQueryQ, (next) => {
    if (next !== searchInput.value) {
      searchInput.value = next
    }
  })

  function updateLibraryQuery(patch: Record<string, string | null | undefined>): void {
    const next: LocationQueryRaw = {}
    for (const [k, v] of Object.entries(route.query)) {
      if (v !== undefined && v !== null && k !== 'tab' && k !== 'collection') {
        next[k] = v
      }
    }
    for (const [k, v] of Object.entries(patch)) {
      if (v === undefined || v === null || v === '') {
        delete next[k]
      } else {
        next[k] = v
      }
    }
    if (next.scope === 'local') delete next.scope
    if (next.view === 'items') delete next.view
    if (next.kind === 'all') delete next.kind
    if (next.sort === 'created_at' && (!next.order || next.order === 'desc')) {
      delete next.sort
      delete next.order
    }
    void router.replace({ path: '/video/library', query: next })
  }

  async function handleScopeChange(nextScope: SourceScope): Promise<void> {
    if (searchDebounceTimer) {
      clearTimeout(searchDebounceTimer)
      searchDebounceTimer = null
    }
    await sourceFilter.setScope(nextScope)
  }

  function handleViewChange(nextView: VideoLibraryView): void {
    updateLibraryQuery({
      view: nextView === 'items' ? null : nextView,
      kind: null,
    })
  }

  function handleSortChange(val: string): void {
    const [rawSort = '', rawOrder = ''] = val.split(':')
    const nextSort: VideoSortBy = isVideoSortBy(rawSort) ? rawSort : 'created_at'
    const nextOrder: 'asc' | 'desc' = rawOrder === 'asc' ? 'asc' : 'desc'
    updateLibraryQuery({
      sort: nextSort === 'created_at' && nextOrder === 'desc' ? null : nextSort,
      order: nextSort === 'created_at' && nextOrder === 'desc' ? null : nextOrder,
    })
  }

  function handleResetFilters(): void {
    if (searchDebounceTimer) {
      clearTimeout(searchDebounceTimer)
      searchDebounceTimer = null
    }
    searchInput.value = ''
    updateLibraryQuery({
      q: null,
      view: null,
      library: null,
      genre: null,
      tag: null,
      kind: null,
      sort: null,
      order: null,
    })
  }

  function handleSearchUpdate(val: string): void {
    searchInput.value = val
    if (activeScope.value === 'online') {
      return
    }
    if (searchDebounceTimer) clearTimeout(searchDebounceTimer)
    searchDebounceTimer = setTimeout(() => {
      searchDebounceTimer = null
      updateLibraryQuery({ q: searchInput.value.trim() || null })
    }, 220)
  }

  function handleSearchSubmit(val: string): void {
    if (searchDebounceTimer) {
      clearTimeout(searchDebounceTimer)
      searchDebounceTimer = null
    }
    const trimmed = val.trim()
    updateLibraryQuery({ q: trimmed || null })
    if (activeScope.value === 'online') {
      options.submitOnlineKeyword(trimmed)
    }
  }

  function handleSearchClear(): void {
    if (searchDebounceTimer) {
      clearTimeout(searchDebounceTimer)
      searchDebounceTimer = null
    }
    searchInput.value = ''
    updateLibraryQuery({ q: null })
    if (activeScope.value === 'online') {
      options.clearOnlineKeyword()
    }
  }

  function handleOnlineKeywordSync(nextKw: string): void {
    const trimmed = nextKw.trim()
    if (trimmed !== routeQueryQ.value) {
      updateLibraryQuery({ q: trimmed || null })
    }
  }

  function handleOnlineSourceSync(nextSourceId: string | null): void {
    void sourceFilter.setSource(nextSourceId)
  }

  const viewChipOptions = computed<Array<{ value: VideoLibraryView; label: string }>>(() => [
    { value: 'items', label: t('catalog.allViews') },
    { value: 'shows', label: t('catalog.showsView') },
    { value: 'movies', label: t('catalog.moviesView') },
    { value: 'episodes', label: t('catalog.episodesView') },
    { value: 'genres', label: t('catalog.genresView') },
    { value: 'tags', label: t('catalog.tagsView') },
  ])

  const sortOptions = computed<SelectOption[]>(() => [
    { value: 'created_at:desc', label: t('catalog.sortCreatedDesc') },
    { value: 'title:asc', label: t('catalog.sortTitleAsc') },
    { value: 'year:desc', label: t('catalog.sortYearDesc') },
    { value: 'duration:desc', label: t('catalog.sortDurationDesc') },
  ])

  const activeLibraryName = computed(
    () => videoStore.libraries.find((l) => l.id === selectedLibrary.value)?.name ?? '',
  )

  const activeFilterCount = computed(() => {
    if (activeScope.value !== 'local') {
      return 0
    }
    let count = activeView.value !== 'items' ? 1 : 0
    if (selectedLibrary.value) count += 1
    if (selectedGenre.value) count += 1
    if (selectedTag.value) count += 1
    if (activeView.value === 'items' && kindFilter.value !== 'all') count += 1
    return count
  })

  const showLocalFilterControls = computed(
    () =>
      activeScope.value === 'local' &&
      activeView.value !== 'genres' &&
      activeView.value !== 'tags',
  )

  const showVideoSort = computed(() => showLocalFilterControls.value)

  function compareItems(
    a: { title: string; year: number | null; created_at: string; durationOrCount: number },
    b: { title: string; year: number | null; created_at: string; durationOrCount: number },
  ): number {
    const dir = sortOrder.value === 'asc' ? 1 : -1
    if (sortBy.value === 'title') {
      return a.title.localeCompare(b.title) * dir
    }
    if (sortBy.value === 'year') {
      const diff = (a.year ?? 0) - (b.year ?? 0)
      if (diff !== 0) return diff * dir
      return a.title.localeCompare(b.title)
    }
    if (sortBy.value === 'duration') {
      const diff = a.durationOrCount - b.durationOrCount
      if (diff !== 0) return diff * dir
      return a.title.localeCompare(b.title)
    }
    const diff = a.created_at.localeCompare(b.created_at)
    if (diff !== 0) return diff * dir
    return a.title.localeCompare(b.title)
  }

  const sortedShows = computed<ShowSummaryDto[]>(() => {
    const list = [...shows.value]
    list.sort((a, b) =>
      compareItems(
        { title: a.title, year: a.year, created_at: a.created_at, durationOrCount: a.episode_count },
        { title: b.title, year: b.year, created_at: b.created_at, durationOrCount: b.episode_count },
      ),
    )
    return list
  })

  const catalogEntries = computed<VideoCatalogEntry[]>(() => {
    const entries: VideoCatalogEntry[] = [
      ...shows.value.map((show): VideoCatalogEntry => ({
        kind: 'show',
        key: `show:${show.id}`,
        show,
      })),
      ...videos.value.map((video): VideoCatalogEntry => ({
        kind: 'movie',
        key: `movie:${video.id}`,
        video,
      })),
    ]
    entries.sort((a, b) => {
      const metaA =
        a.kind === 'show'
          ? {
              title: a.show.title,
              year: a.show.year,
              created_at: a.show.created_at,
              durationOrCount: a.show.episode_count,
            }
          : {
              title: a.video.title,
              year: a.video.year,
              created_at: a.video.created_at,
              durationOrCount: a.video.duration_secs,
            }
      const metaB =
        b.kind === 'show'
          ? {
              title: b.show.title,
              year: b.show.year,
              created_at: b.show.created_at,
              durationOrCount: b.show.episode_count,
            }
          : {
              title: b.video.title,
              year: b.video.year,
              created_at: b.video.created_at,
              durationOrCount: b.video.duration_secs,
            }
      return compareItems(metaA, metaB)
    })
    return entries
  })

  const filteredGenres = computed(() => {
    const q = routeQueryQ.value.toLowerCase()
    const list = [...videoStore.genres].sort((a, b) => b.count - a.count)
    return q ? list.filter((g) => g.name.toLowerCase().includes(q)) : list
  })

  const filteredTags = computed(() => {
    const q = routeQueryQ.value.toLowerCase()
    const list = [...videoStore.tags].sort((a, b) => b.count - a.count)
    return q ? list.filter((tg) => tg.name.toLowerCase().includes(q)) : list
  })

  const pageTitle = computed(() => {
    if (activeScope.value === 'pool') return globalT('pool.title')
    if (activeScope.value === 'online') return t('online.scopeOnline')
    if (activeLibraryName.value) return activeLibraryName.value
    if (selectedGenre.value) return selectedGenre.value
    if (selectedTag.value) return `#${selectedTag.value}`
    if (activeView.value === 'shows') return t('catalog.showsView')
    if (activeView.value === 'movies') return t('catalog.moviesView')
    if (activeView.value === 'episodes') return t('catalog.episodesView')
    if (activeView.value === 'genres') return t('catalog.genresView')
    if (activeView.value === 'tags') return t('catalog.tagsView')
    return t('nav.library')
  })

  const isPoolBrowseMode = computed(() => activeScope.value === 'pool')
  const isOnlineSearchMode = computed(() => activeScope.value === 'online')

  const pageCount = computed<number | null>(() => {
    if (isPoolBrowseMode.value || isOnlineSearchMode.value) return null
    if (activeView.value === 'genres') return filteredGenres.value.length
    if (activeView.value === 'tags') return filteredTags.value.length
    if (activeView.value === 'shows') return shows.value.length
    if (activeView.value === 'items') return catalogEntries.value.length
    return videos.value.length
  })

  const templateLoading = computed(() => {
    if (isPoolBrowseMode.value || isOnlineSearchMode.value) return false
    return localLoading.value
  })

  const templateError = computed<string | null>(() => {
    if (isPoolBrowseMode.value || isOnlineSearchMode.value) return null
    return localError.value
  })

  const templateEmpty = computed<boolean>(() => {
    if (
      isPoolBrowseMode.value ||
      isOnlineSearchMode.value ||
      templateLoading.value ||
      templateError.value
    ) {
      return false
    }
    if (activeView.value === 'genres') return filteredGenres.value.length === 0
    if (activeView.value === 'tags') return filteredTags.value.length === 0
    if (activeView.value === 'shows') return shows.value.length === 0
    if (activeView.value === 'items') return catalogEntries.value.length === 0
    return videos.value.length === 0
  })

  const emptyTitle = computed(() => t('common.noResults'))
  const emptyDescription = computed(() => '')

  const skeletonAspect = computed<'video' | 'poster'>(() =>
    activeView.value === 'items' || activeView.value === 'shows' ? 'poster' : 'video',
  )

  async function fetchActiveData(): Promise<void> {
    if (isPoolBrowseMode.value || isOnlineSearchMode.value) {
      localLoading.value = false
      localError.value = null
      return
    }

    const seq = ++fetchSeq
    const cacheKey = `video:catalog:${JSON.stringify({
      v: activeView.value,
      lib: selectedLibrary.value,
      gn: selectedGenre.value,
      tg: selectedTag.value,
      k: kindFilter.value,
      sb: sortBy.value,
      so: sortOrder.value,
      q: routeQueryQ.value,
    })}`

    const cached = getSwr<{ shows?: ShowSummaryDto[]; videos?: VideoSummaryDto[] }>(cacheKey)
    if (cached) {
      if (cached.shows) shows.value = cached.shows
      if (cached.videos) videos.value = cached.videos
      localLoading.value = false
    } else {
      localLoading.value = true
    }
    localError.value = null

    try {
      if (activeView.value === 'genres' || activeView.value === 'tags') {
        await videoStore.refreshSidebar(false)
        return
      }

      if (activeView.value === 'items') {
        const [showList, standaloneMovies] = await Promise.all([
          api.listShows({
            library_id: selectedLibrary.value || undefined,
            genre: selectedGenre.value || undefined,
            tag: selectedTag.value || undefined,
            search: routeQueryQ.value || undefined,
          }),
          api.listVideos({
            library_id: selectedLibrary.value || undefined,
            kind: 'standalone',
            genre: selectedGenre.value || undefined,
            tag: selectedTag.value || undefined,
            search: routeQueryQ.value || undefined,
            sort_by: sortBy.value,
            sort_desc: sortOrder.value === 'desc',
          }),
        ])
        if (seq !== fetchSeq) return
        shows.value = showList
        videos.value = standaloneMovies
        setSwr(cacheKey, { shows: showList, videos: standaloneMovies })
        return
      }

      if (activeView.value === 'shows') {
        const list = await api.listShows({
          library_id: selectedLibrary.value || undefined,
          genre: selectedGenre.value || undefined,
          tag: selectedTag.value || undefined,
          search: routeQueryQ.value || undefined,
        })
        if (seq !== fetchSeq) return
        shows.value = list
        setSwr(cacheKey, { shows: list })
        return
      }

      const list = await api.listVideos({
        library_id: selectedLibrary.value || undefined,
        kind: kindFilter.value,
        genre: selectedGenre.value || undefined,
        tag: selectedTag.value || undefined,
        search: routeQueryQ.value || undefined,
        sort_by: sortBy.value,
        sort_desc: sortOrder.value === 'desc',
      })
      if (seq !== fetchSeq) return
      videos.value = list
      setSwr(cacheKey, { videos: list })
    } catch (err) {
      if (seq !== fetchSeq) return
      localError.value = err instanceof Error ? err.message : String(err)
    } finally {
      if (seq === fetchSeq) {
        localLoading.value = false
      }
    }
  }

  async function handleRefresh(): Promise<void> {
    if (manualRefreshing.value) return
    manualRefreshing.value = true
    try {
      if (isOnlineSearchMode.value) {
        await options.refreshOnlineSearch()
        return
      }
      await Promise.allSettled([videoStore.refreshSidebar(true), fetchActiveData()])
    } finally {
      manualRefreshing.value = false
    }
  }

  function handlePoolChanged(): void {
    videoStore.bumpCatalogVersion()
    void videoStore.refreshSidebar(true)
  }

  watch(
    () => [
      activeScope.value,
      onlineSourceId.value,
      activeView.value,
      selectedLibrary.value,
      selectedGenre.value,
      selectedTag.value,
      kindFilter.value,
      sortBy.value,
      sortOrder.value,
      routeQueryQ.value,
    ],
    () => {
      void fetchActiveData()
    },
    { immediate: true },
  )

  watch(
    () => [videoStore.catalogVersion, uploadStore.versionCounter],
    () => {
      invalidateSwr('video:')
      if (!isPoolBrowseMode.value && !isOnlineSearchMode.value) {
        void fetchActiveData()
      }
    },
  )

  onMounted(() => {
    void videoStore.refreshSidebar(false)
  })

  onBeforeUnmount(() => {
    if (searchDebounceTimer) {
      clearTimeout(searchDebounceTimer)
      searchDebounceTimer = null
    }
  })

  return {
    filterSheetOpen,
    editingVideo,
    videos,
    shows: sortedShows,
    catalogEntries,
    manualRefreshing,
    activeScope,
    onlineSourceId,
    activeView,
    selectedLibrary,
    selectedGenre,
    selectedTag,
    kindFilter,
    sortKey,
    routeQueryQ,
    searchInput,
    viewChipOptions,
    sortOptions,
    activeLibraryName,
    activeFilterCount,
    showLocalFilterControls,
    showVideoSort,
    filteredGenres,
    filteredTags,
    pageTitle,
    isPoolBrowseMode,
    isOnlineSearchMode,
    pageCount,
    templateLoading,
    templateError,
    templateEmpty,
    emptyTitle,
    emptyDescription,
    skeletonAspect,
    updateLibraryQuery,
    handleScopeChange,
    handleViewChange,
    handleSortChange,
    handleResetFilters,
    handleSearchUpdate,
    handleSearchSubmit,
    handleSearchClear,
    handleOnlineKeywordSync,
    handleOnlineSourceSync,
    fetchActiveData,
    handleRefresh,
    handlePoolChanged,
  }
}
