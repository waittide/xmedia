import { computed, onMounted, ref, watch } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { useRoute, useRouter, type LocationQueryRaw } from 'vue-router'
import { getSwr, invalidateSwr, setSwr } from '@/composables/useSwrCache'
import { api } from '@/domains/comic/api'
import { useComicI18n as useI18n } from '@/domains/comic/i18n'
import { useSidebarStore } from '@/domains/comic/store'
import type {
  SeriesStatus,
  SeriesSummaryDto,
  TaxonomyCountDto,
} from '@/domains/comic/types'
import { seriesToMediaItemVM } from '@/domains/comic/utils/mappers'
import {
  useSourceFilter,
  type MediaItemVM,
  type SourceScope,
} from '@/sources'
import { useAppClientStore } from '@/stores/appServers'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import { useUploadStore } from '@/stores/uploads'

export type ComicBrowseView = 'items' | 'genres' | 'writers' | 'pencillers' | 'tags'
export type ComicSortKey = 'updated_at' | 'created_at' | 'title' | 'chapter_count'
export type ComicSortOrder = 'desc' | 'asc'
export type ComicReadFilter = '' | 'unread' | 'in_progress' | 'completed'

const VALID_VIEWS: readonly ComicBrowseView[] = ['items', 'genres', 'writers', 'pencillers', 'tags']
const VALID_SORTS: readonly ComicSortKey[] = ['updated_at', 'created_at', 'title', 'chapter_count']

export interface UseComicLibraryCatalogOptions {
  submitOnlineSearch: (query: string) => void
  clearOnlineSearch: () => void
  refreshOnlineSearch: () => Promise<void>
}

export function useComicLibraryCatalog(options: UseComicLibraryCatalogOptions) {
  const { t } = useI18n()
  const { t: globalT } = useGlobalI18n()
  const route = useRoute()
  const router = useRouter()
  const appClientStore = useAppClientStore()
  const upload = useUploadStore()
  const sidebarStore = useSidebarStore()
  const snackbarStore = useSnackbarStore()
  const dialogStore = useDialogStore()

  const sourceFilter = useSourceFilter('comic')
  const filterSheetOpen = ref(false)

  function readQueryStr(key: string): string {
    const raw = route.query[key]
    if (typeof raw === 'string' && raw.trim()) return raw.trim()
    if (Array.isArray(raw)) {
      const hit = raw.find((v): v is string => typeof v === 'string' && v.trim().length > 0)
      if (hit) return hit.trim()
    }
    return ''
  }

  const scope = computed<SourceScope>(() => sourceFilter.filter.value.scope)
  const activeSourceId = computed<string | null>(() => sourceFilter.filter.value.sourceId)

  const showRemoteScope = computed(
    () =>
      appClientStore.isStandaloneApp &&
      (sourceFilter.hasRemoteRepositories.value ||
        appClientStore.opdsRepositories.length > 0 ||
        scope.value === 'remote'),
  )

  const activeView = computed<ComicBrowseView>(() => {
    if (scope.value !== 'local') return 'items'
    const raw = readQueryStr('view')
    if (raw && (VALID_VIEWS as readonly string[]).includes(raw)) {
      return raw as ComicBrowseView
    }
    return 'items'
  })

  const queryFromRoute = computed(() => readQueryStr('q'))
  const searchInput = ref(queryFromRoute.value)

  const libraryId = computed(() => readQueryStr('library'))
  const shelfId = computed(() => readQueryStr('shelf'))
  const favoritesOnly = computed(() => readQueryStr('favorites') === '1')
  const writerFilter = computed(() => readQueryStr('writer'))
  const pencillerFilter = computed(() => readQueryStr('penciller'))
  const genreFilter = computed(() => readQueryStr('genre'))
  const tagFilter = computed(() => readQueryStr('tag'))

  const statusFilter = computed<SeriesStatus | ''>(() => {
    const raw = readQueryStr('status')
    if (raw === 'ongoing' || raw === 'completed' || raw === 'hiatus') return raw
    return ''
  })

  const readStatusFilter = computed<ComicReadFilter>(() => {
    const raw = readQueryStr('read_status')
    if (raw === 'unread' || raw === 'in_progress' || raw === 'completed') return raw
    return ''
  })

  const sortBy = computed<ComicSortKey>(() => {
    const raw = readQueryStr('sort')
    if (raw && (VALID_SORTS as readonly string[]).includes(raw)) {
      return raw as ComicSortKey
    }
    return 'updated_at'
  })

  const sortOrder = computed<ComicSortOrder>(() => {
    const raw = readQueryStr('order')
    return raw === 'asc' ? 'asc' : 'desc'
  })

  const isLocalItemsView = computed(
    () => scope.value === 'local' && activeView.value === 'items',
  )
  const isTaxonomyView = computed(
    () => scope.value === 'local' && activeView.value !== 'items',
  )
  const isPoolBrowseView = computed(() => scope.value === 'pool')
  const isOnlineBrowseView = computed(() => scope.value === 'online')
  const isRemoteBrowseView = computed(() => scope.value === 'remote')

  const seriesList = ref<SeriesSummaryDto[]>([])
  const localLoading = ref(false)
  const manualRefreshing = ref(false)
  const localError = ref<string | null>(null)
  let fetchSeq = 0

  const selectedRemoteSourceId = computed(() => {
    const fromUrl = activeSourceId.value
    if (fromUrl && appClientStore.opdsRepositories.some((s) => s.id === fromUrl)) {
      return fromUrl
    }
    return appClientStore.opdsRepositories[0]?.id ?? ''
  })

  const viewOptions = computed<Array<{ value: ComicBrowseView; label: string }>>(() => [
    { value: 'items', label: t('library.viewItems') },
    { value: 'genres', label: t('library.viewGenres') },
    { value: 'writers', label: t('library.viewWriters') },
    { value: 'pencillers', label: t('library.viewPencillers') },
    { value: 'tags', label: t('library.viewTags') },
  ])

  const activeFilterCount = computed(() => {
    if (scope.value !== 'local') return 0
    let count = activeView.value !== 'items' ? 1 : 0
    if (libraryId.value) count += 1
    if (statusFilter.value) count += 1
    if (readStatusFilter.value) count += 1
    if (writerFilter.value) count += 1
    if (pencillerFilter.value) count += 1
    if (genreFilter.value) count += 1
    if (tagFilter.value) count += 1
    if (sortBy.value !== 'updated_at' || sortOrder.value !== 'desc') count += 1
    return count
  })

  const activeFilterChips = computed<Array<{ key: string; label: string }>>(() => {
    const chips: Array<{ key: string; label: string }> = []
    if (libraryId.value) {
      const libName =
        sidebarStore.libraries.find((l) => l.id === libraryId.value)?.name || libraryId.value
      chips.push({ key: 'library', label: `${t('series.filterLibrary')}: ${libName}` })
    }
    if (statusFilter.value) {
      const label =
        statusFilter.value === 'completed'
          ? t('series.statusCompleted')
          : statusFilter.value === 'hiatus'
            ? t('series.statusHiatus')
            : t('series.statusOngoing')
      chips.push({ key: 'status', label })
    }
    if (readStatusFilter.value) {
      const label =
        readStatusFilter.value === 'completed'
          ? t('series.readCompleted')
          : readStatusFilter.value === 'in_progress'
            ? t('series.readInProgress')
            : t('series.readUnread')
      chips.push({ key: 'read_status', label })
    }
    if (writerFilter.value) {
      chips.push({ key: 'writer', label: `${t('series.writers')}: ${writerFilter.value}` })
    }
    if (pencillerFilter.value) {
      chips.push({ key: 'penciller', label: `${t('series.pencillers')}: ${pencillerFilter.value}` })
    }
    if (genreFilter.value) {
      chips.push({ key: 'genre', label: `${t('series.genres')}: ${genreFilter.value}` })
    }
    if (tagFilter.value) {
      chips.push({ key: 'tag', label: `#${tagFilter.value}` })
    }
    return chips
  })

  const localSeriesVMs = computed<MediaItemVM[]>(() =>
    seriesList.value.map((series) =>
      seriesToMediaItemVM(series, {
        chaptersCountLabel: t('home.chaptersCount', { count: series.chapter_count }),
        statusLabel:
          series.status === 'completed'
            ? t('series.statusCompleted')
            : series.status === 'hiatus'
              ? t('series.statusHiatus')
              : t('series.statusOngoing'),
      }),
    ),
  )

  const taxonomyItems = computed<TaxonomyCountDto[]>(() => {
    let raw: TaxonomyCountDto[] = []
    if (activeView.value === 'genres') raw = sidebarStore.genres
    else if (activeView.value === 'writers') raw = sidebarStore.writers
    else if (activeView.value === 'pencillers') raw = sidebarStore.pencillers
    else if (activeView.value === 'tags') raw = sidebarStore.tags

    const q = queryFromRoute.value.toLowerCase()
    const filtered = q ? raw.filter((item) => item.name.toLowerCase().includes(q)) : raw
    return [...filtered].sort((a, b) => b.count - a.count || a.name.localeCompare(b.name))
  })

  const headerTitle = computed(() => t('library.title'))

  const headerCount = computed<number | null>(() => {
    if (isPoolBrowseView.value || isOnlineBrowseView.value || isRemoteBrowseView.value) return null
    if (isTaxonomyView.value) return taxonomyItems.value.length
    return seriesList.value.length
  })

  const templateLoading = computed(() => {
    if (isPoolBrowseView.value || isOnlineBrowseView.value || isRemoteBrowseView.value) return false
    if (isTaxonomyView.value) return sidebarStore.loading
    return localLoading.value
  })

  const templateError = computed(() => {
    if (isPoolBrowseView.value || isOnlineBrowseView.value || isRemoteBrowseView.value) return null
    if (isLocalItemsView.value) return localError.value
    return null
  })

  const templateEmpty = computed(() => {
    if (isPoolBrowseView.value || isOnlineBrowseView.value || isRemoteBrowseView.value) return false
    if (isTaxonomyView.value) return taxonomyItems.value.length === 0
    return seriesList.value.length === 0
  })

  const templateEmptyTitle = computed(() => {
    if (isTaxonomyView.value) return t('library.emptyTaxonomy')
    return t('series.emptyFiltered')
  })

  function updateQuery(patch: Record<string, string | null | undefined>): void {
    const next: LocationQueryRaw = {}
    for (const [k, v] of Object.entries(route.query)) {
      if (v !== undefined && v !== null && k !== 'tab' && k !== 'collection') {
        next[k] = v
      }
    }
    for (const [k, v] of Object.entries(patch)) {
      if (v === null || v === undefined || v === '') {
        delete next[k]
      } else {
        next[k] = v
      }
    }
    void router.replace({ path: '/comic/library', query: next })
  }

  async function handleScopeChange(nextScope: SourceScope): Promise<void> {
    await sourceFilter.setScope(nextScope)
  }

  function handleViewChange(nextView: ComicBrowseView): void {
    updateQuery({
      view: nextView === 'items' ? null : nextView,
      page: null,
    })
  }

  function selectTaxonomyValue(name: string): void {
    const patch: Record<string, string | null> = { view: null, page: null }
    if (activeView.value === 'genres') patch.genre = name
    else if (activeView.value === 'writers') patch.writer = name
    else if (activeView.value === 'pencillers') patch.penciller = name
    else if (activeView.value === 'tags') patch.tag = name
    updateQuery(patch)
  }

  function handleSearchSubmit(nextQuery: string): void {
    const trimmed = nextQuery.trim()
    updateQuery({ q: trimmed || null, page: null })
    if (isOnlineBrowseView.value) {
      options.submitOnlineSearch(trimmed)
    }
  }

  function handleSearchClear(): void {
    searchInput.value = ''
    updateQuery({ q: null, page: null })
    if (isOnlineBrowseView.value) {
      options.clearOnlineSearch()
    }
  }

  function handleOnlineKeywordSync(nextKw: string): void {
    searchInput.value = nextKw
    updateQuery({ q: nextKw.trim() || null })
  }

  function handleOnlineSourceSync(nextSourceId: string | null): void {
    void sourceFilter.setSource(nextSourceId)
  }

  function removeFilterChip(key: string): void {
    updateQuery({ [key]: null, page: null })
  }

  function resetLocalFilters(): void {
    updateQuery({
      view: null,
      library: null,
      shelf: null,
      favorites: null,
      writer: null,
      penciller: null,
      genre: null,
      tag: null,
      status: null,
      read_status: null,
      sort: null,
      order: null,
      page: null,
    })
  }

  async function fetchLocalSeries(): Promise<void> {
    if (!isLocalItemsView.value) {
      localLoading.value = false
      return
    }
    const seq = ++fetchSeq
    const cacheKey = `comic:list:${JSON.stringify({
      q: queryFromRoute.value,
      lib: libraryId.value,
      sh: shelfId.value,
      fav: favoritesOnly.value,
      st: statusFilter.value,
      rs: readStatusFilter.value,
      wr: writerFilter.value,
      pn: pencillerFilter.value,
      tg: tagFilter.value,
      gn: genreFilter.value,
      sb: sortBy.value,
      sd: sortOrder.value,
    })}`
    const cached = getSwr<SeriesSummaryDto[]>(cacheKey)
    if (cached) {
      seriesList.value = cached
      localLoading.value = false
    } else {
      localLoading.value = true
    }
    localError.value = null
    try {
      const list = await api.listSeries({
        search: queryFromRoute.value || undefined,
        library_id: libraryId.value || undefined,
        shelf_id: shelfId.value || undefined,
        favorites_only: favoritesOnly.value || undefined,
        status: statusFilter.value || undefined,
        read_status: readStatusFilter.value || undefined,
        writer: writerFilter.value || undefined,
        penciller: pencillerFilter.value || undefined,
        tag: tagFilter.value || undefined,
        genre: genreFilter.value || undefined,
        sort_by: sortBy.value,
        sort_dir: sortOrder.value,
      })
      if (seq !== fetchSeq) return
      seriesList.value = list
      setSwr(cacheKey, list)
    } catch (err) {
      if (seq !== fetchSeq) return
      localError.value = err instanceof Error ? err.message : String(err)
    } finally {
      if (seq === fetchSeq) {
        localLoading.value = false
      }
    }
  }

  async function refreshActiveView(): Promise<void> {
    if (manualRefreshing.value) return
    manualRefreshing.value = true
    try {
      if (isOnlineBrowseView.value) {
        await options.refreshOnlineSearch()
        return
      }
      await Promise.allSettled([sidebarStore.refresh(), fetchLocalSeries()])
    } finally {
      manualRefreshing.value = false
    }
  }

  async function handleUnbindLocalSeries(series: SeriesSummaryDto): Promise<void> {
    const ok = await dialogStore.confirm({
      title: globalT('pool.unbindConfirmTitle'),
      message: series.online_tracking
        ? globalT('pool.unbindOnlineConfirmMessage', { title: series.title })
        : globalT('pool.unbindConfirmMessage', { title: series.title }),
      danger: true,
      confirmText: globalT('pool.unbindBtn'),
    })
    if (!ok) return
    try {
      await api.unbindItem(series.id)
      snackbarStore.show(globalT('pool.unboundToast'))
      upload.notifyCatalogChanged()
      await Promise.allSettled([sidebarStore.refresh(), fetchLocalSeries()])
    } catch (err) {
      snackbarStore.show({
        message: err instanceof Error ? err.message : String(err),
        tone: 'error',
      })
    }
  }

  function handlePoolChanged(): void {
    upload.notifyCatalogChanged()
    void sidebarStore.refresh()
  }

  function onRemoteSourceSelect(nextId: string): void {
    void sourceFilter.setSource(nextId || null)
  }

  function goRemoteSettings(): void {
    void router.push('/comic/settings/repositories')
  }

  watch(queryFromRoute, (next) => {
    if (next !== searchInput.value) {
      searchInput.value = next
    }
  })

  watch(
    () => upload.catalogVersion,
    () => {
      invalidateSwr('comic:')
    },
  )

  watch(
    [
      isLocalItemsView,
      queryFromRoute,
      libraryId,
      shelfId,
      favoritesOnly,
      statusFilter,
      readStatusFilter,
      writerFilter,
      pencillerFilter,
      genreFilter,
      tagFilter,
      sortBy,
      sortOrder,
      () => upload.catalogVersion,
    ],
    () => {
      if (isLocalItemsView.value) {
        void fetchLocalSeries()
      }
    },
    { immediate: true },
  )

  onMounted(() => {
    if (sidebarStore.libraries.length === 0 || sidebarStore.shelves.length === 0) {
      void sidebarStore.refresh().catch(() => {})
    }
  })

  return {
    scope,
    activeSourceId,
    showRemoteScope,
    activeView,
    queryFromRoute,
    searchInput,
    libraryId,
    shelfId,
    favoritesOnly,
    statusFilter,
    readStatusFilter,
    sortBy,
    sortOrder,
    isLocalItemsView,
    isTaxonomyView,
    isPoolBrowseView,
    isOnlineBrowseView,
    isRemoteBrowseView,
    seriesList,
    manualRefreshing,
    selectedRemoteSourceId,
    filterSheetOpen,
    viewOptions,
    activeFilterCount,
    activeFilterChips,
    localSeriesVMs,
    taxonomyItems,
    headerTitle,
    headerCount,
    templateLoading,
    templateError,
    templateEmpty,
    templateEmptyTitle,
    updateQuery,
    handleScopeChange,
    handleViewChange,
    selectTaxonomyValue,
    handleSearchSubmit,
    handleSearchClear,
    handleOnlineKeywordSync,
    handleOnlineSourceSync,
    removeFilterChip,
    resetLocalFilters,
    refreshActiveView,
    handleUnbindLocalSeries,
    handlePoolChanged,
    onRemoteSourceSelect,
    goRemoteSettings,
  }
}
