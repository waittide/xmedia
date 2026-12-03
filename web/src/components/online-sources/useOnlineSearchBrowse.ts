import {
  computed,
  onMounted,
  onScopeDispose,
  ref,
  toValue,
  watch,
  type Ref,
} from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import {
  clearOnlineBrowseSnapshot,
  getOnlineBrowseSnapshot,
  saveOnlineBrowseSnapshot,
} from '@/composables/useBrowseSessionCache'
import {
  useOnlineItemStates,
  type MediaItemVM,
  type TrackedItemRef,
} from '@/sources'
import { useSnackbarStore } from '@/stores/snackbar'
import {
  dedupeAppendItems,
  hydrateMediaItemVMWithState,
  isAbortError,
  type OnlineBrowseCategory,
  type OnlineHomeSectionVM,
  type OnlineSearchBrowseAdapter,
  type OnlineSearchErrorItem,
  type UseOnlineSearchBrowseOptions,
  type UseOnlineSearchBrowseReturn,
} from './onlineSearchBrowseTypes'
import { navigateToResolvedPluginUrl } from './resolveUrlNavigation'
import {
  extractApiError,
  isSafeHttpUrl,
  onlineAuthRefreshTick,
  type OnlineSourceSummaryDto,
  type PluginFilterFieldDto,
  type PluginHomeSectionDto,
} from './types'

export type {
  OnlineBrowseCategory,
  OnlineBrowseResultPage,
  OnlineExploreCategoriesResult,
  OnlineHomeSectionVM,
  OnlineSearchBrowseAdapter,
  OnlineSearchErrorItem,
  OnlineSearchResultPage,
  UseOnlineSearchBrowseOptions,
  UseOnlineSearchBrowseReturn,
} from './onlineSearchBrowseTypes'

function isFilterValueActive(val: unknown): boolean {
  if (val === null || val === undefined || val === '' || val === false) return false
  if (Array.isArray(val)) return val.length > 0
  if (typeof val === 'object') {
    const rec = val as Record<string, unknown>
    if ('included' in rec || 'excluded' in rec) {
      const inc = Array.isArray(rec.included) ? rec.included.length : 0
      const exc = Array.isArray(rec.excluded) ? rec.excluded.length : 0
      return inc > 0 || exc > 0
    }
    if ('value' in rec) {
      return Boolean(rec.value !== undefined && rec.value !== null && String(rec.value) !== '')
    }
    return Object.keys(rec).length > 0
  }
  return true
}

export function useOnlineSearchBrowse<
  T,
  S extends OnlineSourceSummaryDto = OnlineSourceSummaryDto,
>(
  adapter: OnlineSearchBrowseAdapter<T, S>,
  options: UseOnlineSearchBrowseOptions = {},
): UseOnlineSearchBrowseReturn<T, S> {
  const snackbar = useSnackbarStore()
  const { t } = useI18n()
  let router: ReturnType<typeof useRouter> | null = null
  try {
    router = useRouter()
  } catch {
    router = null
  }

  const autoExploreOnEmpty =
    adapter.autoExploreOnEmpty ?? Boolean(adapter.browse || adapter.fetchHome)
  const defaultExploreFirstSource = adapter.defaultExploreFirstSource ?? true
  const debounceMs = adapter.debounceMs ?? 250
  const autoInit = adapter.autoInit ?? true

  const loadingInit = ref(false)
  const sources = ref<S[]>([]) as Ref<S[]>
  const sourcesLoadError = ref<string | null>(null)

  const keyword = ref(toValue(options.keyword) ?? '')
  const selectedSourceIds = ref<string[]>([])

  const searching = ref(false)
  const loadingMore = ref(false)
  const searchPage = ref(1)
  const hasMoreResults = ref(false)
  const hasSearched = ref(false)
  const lastSearchKeyword = ref('')
  const lastSearchSourceIds = ref<string[]>([])
  const lastSearchFilters = ref<Record<string, unknown> | null>(null)
  const searchFilters = ref<Record<string, unknown>>({})
  const searchResults = ref<T[]>([]) as Ref<T[]>
  const searchErrors = ref<OnlineSearchErrorItem[]>([])
  const searchToasts = ref<string[]>([])

  const browsing = ref(false)
  const loadingMoreBrowse = ref(false)
  const browsePage = ref(1)
  const hasMoreBrowse = ref(false)
  const browseCategories = ref<OnlineBrowseCategory[]>([])
  const activeCategoryId = ref<string | null>(null)
  const browseItems = ref<T[]>([]) as Ref<T[]>
  const homeSections = ref<PluginHomeSectionDto<T>[]>([]) as Ref<PluginHomeSectionDto<T>[]>
  const browseError = ref<string | null>(null)
  const exploreSupported = ref(Boolean(adapter.browse || adapter.fetchHome))
  const exploreActivated = ref(autoExploreOnEmpty)

  let initSeq = 0
  let searchSeq = 0
  let browseSeq = 0
  let lastBrowsedSourceId: string | null = null
  let disposed = false
  let debounceTimer: ReturnType<typeof setTimeout> | null = null
  let searchAbort: AbortController | null = null
  let browseAbort: AbortController | null = null
  let pendingKeywordEmit: string | undefined = undefined
  let pendingSourceEmit: string | null | undefined = undefined

  const enabledSources = computed(() => sources.value.filter((s) => s.enabled))

  const activeSingleSource = computed<S | null>(() => {
    if (selectedSourceIds.value.length === 1) {
      return enabledSources.value.find((s) => s.id === selectedSourceIds.value[0]) ?? null
    }
    if (selectedSourceIds.value.length === 0 && enabledSources.value.length === 1) {
      return enabledSources.value[0] ?? null
    }
    return null
  })

  const activeFiltersSchema = computed<PluginFilterFieldDto[]>(
    () => activeSingleSource.value?.filters_schema ?? [],
  )

  const normalizedActiveFilters = computed<Record<string, unknown>>(() => {
    const schema = activeFiltersSchema.value
    if (schema.length === 0) return {}
    const validKeys = new Set(schema.map((f) => f.key))
    const out: Record<string, unknown> = {}
    for (const [k, v] of Object.entries(searchFilters.value)) {
      if (validKeys.has(k) && isFilterValueActive(v)) {
        out[k] = v
      }
    }
    return out
  })

  const activeFilterCount = computed(() => Object.keys(normalizedActiveFilters.value).length)

  const activeBrowseSourceId = computed<string | null>(() => {
    if (!adapter.browse && !adapter.fetchHome) return null
    if (selectedSourceIds.value.length === 1) {
      return selectedSourceIds.value[0] ?? null
    }
    if (selectedSourceIds.value.length === 0) {
      if (defaultExploreFirstSource) {
        return enabledSources.value[0]?.id ?? null
      }
      return enabledSources.value.length === 1 ? (enabledSources.value[0]?.id ?? null) : null
    }
    return null
  })

  const showBrowseView = computed(
    () =>
      Boolean(adapter.browse || adapter.fetchHome) &&
      exploreActivated.value &&
      !hasSearched.value &&
      keyword.value.trim() === '' &&
      enabledSources.value.length > 0 &&
      activeBrowseSourceId.value !== null,
  )

  const showHomeView = computed(
    () =>
      showBrowseView.value &&
      activeCategoryId.value === null &&
      homeSections.value.length > 0,
  )

  const flattenedHomeItems = computed<T[]>(() => {
    if (!showHomeView.value) return []
    const seen = new Set<string>()
    const out: T[] = []
    for (const sec of homeSections.value) {
      for (const item of sec.items) {
        const k = adapter.getItemKey(item)
        if (!seen.has(k)) {
          seen.add(k)
          out.push(item)
        }
      }
    }
    return out
  })

  const displayItems = computed<T[]>(() => {
    if (hasSearched.value) return searchResults.value
    if (showHomeView.value) return flattenedHomeItems.value
    return browseItems.value
  })

  const trackedRefs = computed<TrackedItemRef[]>(() => {
    if (!adapter.toTrackedRef) return []
    const refs: TrackedItemRef[] = []
    for (const item of displayItems.value) {
      const tracked = adapter.toTrackedRef(item)
      if (tracked) refs.push(tracked)
    }
    return refs
  })

  const itemStates = useOnlineItemStates(trackedRefs, {
    autoLoad: false,
  })

  function mapSingleItemVM(item: T): MediaItemVM {
    const tracked = adapter.toTrackedRef ? adapter.toTrackedRef(item) : null
    const state = tracked ? itemStates.getState(tracked) : null
    return hydrateMediaItemVMWithState(adapter.toMediaItemVM!(item, state), state)
  }

  const displayVMs = computed<MediaItemVM[]>(() => {
    if (!adapter.toMediaItemVM) return []
    return displayItems.value.map(mapSingleItemVM)
  })

  const homeSectionVMs = computed<OnlineHomeSectionVM[]>(() => {
    if (!adapter.toMediaItemVM || !showHomeView.value) return []
    return homeSections.value.map((sec, idx) => ({
      id: sec.id || `sec-${idx}`,
      title: sec.title,
      subtitle: sec.subtitle ?? null,
      style: sec.style || 'scroller',
      coverAspect: sec.cover_aspect ?? null,
      moreCategoryId: sec.more_category_id ?? null,
      items: sec.items.map(mapSingleItemVM),
    }))
  })

  const isBusy = computed(
    () => searching.value || loadingMore.value || browsing.value || loadingMoreBrowse.value,
  )
  const isLoadingPrimary = computed(
    () => searching.value || (browsing.value && displayItems.value.length === 0),
  )
  const activeHasMore = computed(() =>
    hasSearched.value
      ? hasMoreResults.value
      : showHomeView.value
        ? false
        : hasMoreBrowse.value,
  )
  const activeLoadingMore = computed(() =>
    hasSearched.value ? loadingMore.value : loadingMoreBrowse.value,
  )

  function clearDebounce(): void {
    if (debounceTimer !== null) {
      clearTimeout(debounceTimer)
      debounceTimer = null
    }
  }

  function abortSearch(): void {
    if (searchAbort) {
      searchAbort.abort()
      searchAbort = null
    }
  }

  function abortBrowse(): void {
    if (browseAbort) {
      browseAbort.abort()
      browseAbort = null
    }
  }

  function notifyKeywordChange(next: string): void {
    const propVal = toValue(options.keyword)
    pendingKeywordEmit = propVal !== undefined && next !== propVal ? next : undefined
    options.onKeywordChange?.(next)
  }

  function notifySourceIdChange(next: string | null): void {
    const propVal = toValue(options.initialSourceId) ?? null
    pendingSourceEmit = next !== propVal ? next : undefined
    options.onSourceIdChange?.(next)
  }

  function resetSearchState(): void {
    searchSeq += 1
    abortSearch()
    searching.value = false
    loadingMore.value = false
    hasSearched.value = false
    lastSearchKeyword.value = ''
    lastSearchSourceIds.value = []
    lastSearchFilters.value = null
    searchPage.value = 1
    searchResults.value = []
    searchErrors.value = []
    searchToasts.value = []
    hasMoreResults.value = false
  }

  function resetBrowseState(): void {
    browseSeq += 1
    abortBrowse()
    browsing.value = false
    loadingMoreBrowse.value = false
    browsePage.value = 1
    hasMoreBrowse.value = false
    activeCategoryId.value = null
    browseCategories.value = []
    browseItems.value = []
    homeSections.value = []
    browseError.value = null
  }

  function persistSessionSnapshot(): void {
    if (!adapter.domain || loadingInit.value || sourcesLoadError.value) return
    const hasUsefulContent = hasSearched.value
      ? searchResults.value.length > 0
      : browseItems.value.length > 0 || homeSections.value.length > 0
    if (!hasUsefulContent) {
      clearOnlineBrowseSnapshot(adapter.domain)
      return
    }
    saveOnlineBrowseSnapshot(adapter.domain, {
      sources: [...sources.value],
      selectedSourceIds: [...selectedSourceIds.value],
      keyword: keyword.value,
      hasSearched: hasSearched.value,
      lastSearchKeyword: lastSearchKeyword.value,
      lastSearchSourceIds: [...lastSearchSourceIds.value],
      lastSearchFilters: lastSearchFilters.value ? { ...lastSearchFilters.value } : null,
      searchFilters: { ...searchFilters.value },
      searchPage: searchPage.value,
      hasMoreResults: hasMoreResults.value,
      searchResults: [...searchResults.value],
      searchErrors: [...searchErrors.value],
      browsePage: browsePage.value,
      hasMoreBrowse: hasMoreBrowse.value,
      browseCategories: [...browseCategories.value],
      activeCategoryId: activeCategoryId.value,
      browseItems: [...browseItems.value],
      homeSections: [...homeSections.value],
      exploreSupported: exploreSupported.value,
      exploreActivated: exploreActivated.value,
    })
  }

  function findCategory(
    categoryId: string | null,
    fallbackTitle?: string | null,
  ): OnlineBrowseCategory | null {
    if (!categoryId) return null
    const existing = browseCategories.value.find((cat) => cat.id === categoryId)
    if (existing) return existing
    const homeTitle =
      fallbackTitle ||
      homeSections.value.find((sec) => sec.more_category_id === categoryId)?.title ||
      null
    return {
      id: categoryId,
      name: homeTitle || categoryId,
      url: categoryId,
    }
  }

  async function runBrowse(
    sourceId: string,
    categoryId: string | null,
    page: number,
    mode: 'replace' | 'append',
    fetchCategories = false,
  ): Promise<void> {
    if (!adapter.browse && !adapter.fetchHome) return
    if (mode === 'append' && (browsing.value || loadingMoreBrowse.value)) return

    const targetSource = enabledSources.value.find((s) => s.id === sourceId) ?? null
    const preHomeCategoryTitle = categoryId
      ? (homeSections.value.find((sec) => sec.more_category_id === categoryId)?.title ?? null)
      : null
    const seq = ++browseSeq
    if (mode === 'replace') abortBrowse()
    const controller = new AbortController()
    browseAbort = controller

    exploreActivated.value = true
    if (mode === 'append') {
      loadingMoreBrowse.value = true
    } else {
      lastBrowsedSourceId = sourceId
      browsing.value = true
      loadingMoreBrowse.value = false
      browseError.value = null
      activeCategoryId.value = categoryId
      homeSections.value = []
      browseItems.value = []
      hasMoreBrowse.value = false
      if (fetchCategories) {
        browseCategories.value = []
        exploreSupported.value = Boolean(adapter.browse || adapter.fetchHome)
      }
    }

    try {
      // Seed categories immediately from manifest if available
      if (
        fetchCategories &&
        targetSource?.explore_categories &&
        targetSource.explore_categories.length > 0
      ) {
        browseCategories.value = targetSource.explore_categories.map((cat) => ({
          id: cat.id,
          name: cat.title,
          url: cat.id,
        }))
      }

      // 1. Try multi-section Discovery Home (`getHome`) when on default root tab (`categoryId === null`)
      if (
        mode === 'replace' &&
        page === 1 &&
        categoryId === null &&
        adapter.fetchHome &&
        targetSource?.has_home
      ) {
        const homeRes = await adapter.fetchHome(sourceId, controller.signal)
        if (disposed || seq !== browseSeq) return
        if (homeRes.hasHome && homeRes.sections.length > 0) {
          homeSections.value = homeRes.sections
          browseItems.value = []
          hasMoreBrowse.value = false
          browsePage.value = 1
          exploreSupported.value = true
          if (
            fetchCategories &&
            browseCategories.value.length === 0 &&
            adapter.listCategories
          ) {
            try {
              const catRes = await adapter.listCategories(sourceId, controller.signal)
              if (!disposed && seq === browseSeq) {
                browseCategories.value = catRes.categories ?? []
              }
            } catch {
              // keep home sections even if category list call fails
            }
          }
          return
        }
        homeSections.value = []
      }

      if (!adapter.browse) {
        browseItems.value = []
        hasMoreBrowse.value = false
        return
      }

      // Skip network call if manifest explicitly declares neither explore nor categories
      if (
        targetSource &&
        targetSource.has_explore === false &&
        (!targetSource.explore_categories || targetSource.explore_categories.length === 0) &&
        !adapter.listCategories
      ) {
        browseCategories.value = []
        browseItems.value = []
        hasMoreBrowse.value = false
        exploreSupported.value = false
        return
      }

      if (fetchCategories && adapter.listCategories) {
        browseCategories.value = []
        const catRes = await adapter.listCategories(sourceId, controller.signal)
        if (disposed || seq !== browseSeq) return
        browseCategories.value = catRes.categories ?? []
        const hasExplore = catRes.hasExplore ?? (browseCategories.value.length > 0 || true)
        exploreSupported.value = hasExplore
        if (
          browseCategories.value.length === 0 &&
          catRes.hasExplore === false &&
          categoryId === null
        ) {
          browseItems.value = []
          hasMoreBrowse.value = false
          browsePage.value = 1
          return
        }
      }

      const res = await adapter.browse({
        sourceId,
        category: findCategory(categoryId, preHomeCategoryTitle),
        page,
        signal: controller.signal,
      })
      if (disposed || seq !== browseSeq) return

      const incoming = res.results ?? []
      const currentPage = res.page ?? page
      browsePage.value = currentPage
      const hasMoreByPage =
        res.hasMore !== undefined
          ? res.hasMore
          : res.pageCount != null
            ? currentPage < res.pageCount
            : incoming.length > 0

      if (mode === 'append') {
        const { merged, appendedCount } = dedupeAppendItems(
          browseItems.value,
          incoming,
          adapter.getItemKey,
        )
        browseItems.value = merged
        hasMoreBrowse.value = appendedCount > 0 && hasMoreByPage
        if (appendedCount === 0) {
          snackbar.show({ message: t('common.noMoreResults') })
        }
      } else {
        browseItems.value = incoming
        hasMoreBrowse.value = hasMoreByPage
      }
    } catch (err) {
      if (disposed || seq !== browseSeq || isAbortError(err)) return
      browseError.value = extractApiError(err)
      if (mode === 'replace') {
        browseItems.value = []
        hasMoreBrowse.value = false
      }
    } finally {
      if (browseAbort === controller) browseAbort = null
      if (!disposed && seq === browseSeq) {
        browsing.value = false
        loadingMoreBrowse.value = false
        persistSessionSnapshot()
      }
    }
  }

  async function runSearch(page: number, mode: 'replace' | 'append'): Promise<void> {
    const kw = (
      mode === 'replace' && page === 1
        ? keyword.value
        : lastSearchKeyword.value || keyword.value
    ).trim()

    const currentFilters =
      mode === 'replace' && page === 1
        ? { ...normalizedActiveFilters.value }
        : lastSearchFilters.value
          ? { ...lastSearchFilters.value }
          : {}
    const hasFilters = Object.keys(currentFilters).length > 0

    if ((!kw && !hasFilters) || enabledSources.value.length === 0) {
      if (!kw && !hasFilters) {
        resetSearchState()
        if (autoExploreOnEmpty && activeBrowseSourceId.value) {
          await runBrowse(activeBrowseSourceId.value, activeCategoryId.value, 1, 'replace', true)
        }
      }
      return
    }

    if (mode === 'append' && (searching.value || loadingMore.value)) return

    const srcIds =
      mode === 'replace' && page === 1
        ? activeSingleSource.value && hasFilters && selectedSourceIds.value.length === 0
          ? [activeSingleSource.value.id]
          : [...selectedSourceIds.value]
        : [...lastSearchSourceIds.value]

    const seq = ++searchSeq
    if (mode === 'replace') abortSearch()
    const controller = new AbortController()
    searchAbort = controller

    // Deep-link URL interception (`resolveUrl`) on page 1 when keyword is an http(s) URL
    if (
      mode === 'replace' &&
      page === 1 &&
      kw &&
      isSafeHttpUrl(kw) &&
      adapter.resolveUrl &&
      enabledSources.value.some((s) => s.has_url_resolver)
    ) {
      searching.value = true
      try {
        const preferredSourceId = srcIds.length === 1 ? (srcIds[0] ?? null) : null
        const resolved = await adapter.resolveUrl(kw, preferredSourceId, controller.signal)
        if (disposed || seq !== searchSeq) return
        if (resolved) {
          searching.value = false
          snackbar.show({
            message: t('onlineSearch.openResolvedUrlToast', {
              name: resolved.title || resolved.source_name,
            }),
          })
          const handled = adapter.onResolvedUrl
            ? await adapter.onResolvedUrl(resolved)
            : false
          if (!handled && router) {
            await navigateToResolvedPluginUrl(router, resolved)
          }
          return
        }
      } catch (err) {
        if (disposed || seq !== searchSeq || isAbortError(err)) return
        // Fall through to regular search if URL resolution fails
      }
    }

    lastSearchKeyword.value = kw
    lastSearchSourceIds.value = srcIds
    lastSearchFilters.value = hasFilters ? currentFilters : null

    if (mode === 'append') {
      loadingMore.value = true
    } else {
      searching.value = true
      loadingMore.value = false
      hasSearched.value = true
      searchResults.value = []
      hasMoreResults.value = false
      searchErrors.value = []
      searchToasts.value = []
    }

    try {
      const res = await adapter.search({
        keyword: kw,
        sourceIds: srcIds,
        page,
        filters: hasFilters ? currentFilters : null,
        signal: controller.signal,
      })
      if (disposed || seq !== searchSeq) return

      searchPage.value = res.page ?? page
      const incoming = res.results ?? []

      if (mode === 'append') {
        const { merged, appendedCount } = dedupeAppendItems(
          searchResults.value,
          incoming,
          adapter.getItemKey,
        )
        searchResults.value = merged
        hasMoreResults.value = (res.hasMore ?? true) && appendedCount > 0
        if (appendedCount === 0) {
          snackbar.show({ message: t('common.noMoreResults') })
        }
      } else {
        searchResults.value = incoming
        hasMoreResults.value = res.hasMore ?? incoming.length > 0
      }

      searchErrors.value = res.errors ?? []
      searchToasts.value = res.toasts ?? []
    } catch (err) {
      if (disposed || seq !== searchSeq || isAbortError(err)) return
      const msg = extractApiError(err)
      if (mode === 'replace') {
        searchResults.value = []
        hasMoreResults.value = false
        searchErrors.value = [
          {
            source_id: 'search',
            source_name: t('onlineSearch.genericSources'),
            error: msg,
          },
        ]
      }
      snackbar.show({ message: msg, tone: 'error' })
    } finally {
      if (searchAbort === controller) searchAbort = null
      if (!disposed && seq === searchSeq) {
        searching.value = false
        loadingMore.value = false
        persistSessionSnapshot()
      }
    }
  }

  async function init(forceRefresh = false): Promise<void> {
    if (!forceRefresh && adapter.domain) {
      const snap = getOnlineBrowseSnapshot(adapter.domain)
      const expectedKw = (toValue(options.keyword) ?? keyword.value).trim()
      const initialId = toValue(options.initialSourceId) ?? null
      if (snap && snap.keyword.trim() === expectedKw) {
        const snapEnabled = (snap.sources as S[]).filter((s) => s.enabled)
        const sourceMatches = initialId
          ? (snap.selectedSourceIds.length === 1 && snap.selectedSourceIds[0] === initialId) ||
            (snap.selectedSourceIds.length === 0 && snapEnabled[0]?.id === initialId)
          : snap.selectedSourceIds.length <= 1
        const hasRestorableContent = snap.hasSearched
          ? snap.searchResults.length > 0
          : snap.browseItems.length > 0 || snap.homeSections.length > 0

        if (sourceMatches && hasRestorableContent) {
          const seq = ++initSeq
          sources.value = [...(snap.sources as S[])]
          selectedSourceIds.value = [...snap.selectedSourceIds]
          keyword.value = snap.keyword
          hasSearched.value = snap.hasSearched
          lastSearchKeyword.value = snap.lastSearchKeyword
          lastSearchSourceIds.value = [...snap.lastSearchSourceIds]
          lastSearchFilters.value = snap.lastSearchFilters ? { ...snap.lastSearchFilters } : null
          searchFilters.value = { ...snap.searchFilters }
          searchPage.value = snap.searchPage
          hasMoreResults.value = snap.hasMoreResults
          searchResults.value = [...(snap.searchResults as T[])]
          searchErrors.value = [...snap.searchErrors]
          browsePage.value = snap.browsePage
          hasMoreBrowse.value = snap.hasMoreBrowse
          browseCategories.value = [...snap.browseCategories]
          activeCategoryId.value = snap.activeCategoryId
          browseItems.value = [...(snap.browseItems as T[])]
          homeSections.value = [...(snap.homeSections as PluginHomeSectionDto<T>[])]
          exploreSupported.value = snap.exploreSupported
          exploreActivated.value = snap.exploreActivated
          lastBrowsedSourceId = activeBrowseSourceId.value
          sourcesLoadError.value = null
          browseError.value = null
          loadingInit.value = false

          void adapter
            .listSources()
            .then((freshList) => {
              if (disposed || seq !== initSeq) return
              const prevEnabledSig = enabledSources.value.map((s) => s.id).join(',')
              sources.value = freshList
              const nextEnabledSig = enabledSources.value.map((s) => s.id).join(',')
              if (prevEnabledSig !== nextEnabledSig) {
                clearOnlineBrowseSnapshot(adapter.domain)
                void init(true)
              } else {
                persistSessionSnapshot()
              }
            })
            .catch(() => {})
          return
        }
      }
    }

    const seq = ++initSeq
    loadingInit.value = true
    sourcesLoadError.value = null
    try {
      const list = await adapter.listSources()
      if (disposed || seq !== initSeq) return
      sources.value = list

      const initialId = toValue(options.initialSourceId)
      if (initialId && enabledSources.value.some((s) => s.id === initialId)) {
        selectedSourceIds.value = [initialId]
      } else {
        selectedSourceIds.value = selectedSourceIds.value.filter((id) =>
          enabledSources.value.some((s) => s.id === id),
        )
        if (
          selectedSourceIds.value.length === 0 &&
          defaultExploreFirstSource &&
          keyword.value.trim() === '' &&
          enabledSources.value[0]
        ) {
          selectedSourceIds.value = [enabledSources.value[0].id]
          notifySourceIdChange(enabledSources.value[0].id)
        }
      }
    } catch (err) {
      if (disposed || seq !== initSeq) return
      sources.value = []
      sourcesLoadError.value = extractApiError(err)
    } finally {
      if (!disposed && seq === initSeq) {
        loadingInit.value = false
      }
    }

    if (disposed || seq !== initSeq || enabledSources.value.length === 0) return

    if (keyword.value.trim()) {
      void runSearch(1, 'replace')
    } else if (autoExploreOnEmpty && activeBrowseSourceId.value) {
      void runBrowse(activeBrowseSourceId.value, null, 1, 'replace', true)
    }
  }

  async function retryInit(): Promise<void> {
    clearOnlineBrowseSnapshot(adapter.domain)
    await init(true)
  }

  function setKeyword(value: string, opts?: { debounce?: boolean }): void {
    keyword.value = value
    clearDebounce()
    if (!opts?.debounce) {
      notifyKeywordChange(value)
      return
    }
    debounceTimer = setTimeout(() => {
      debounceTimer = null
      if (disposed) return
      notifyKeywordChange(keyword.value)
      if (keyword.value.trim()) {
        void runSearch(1, 'replace')
      } else {
        resetSearchState()
        if (autoExploreOnEmpty && activeBrowseSourceId.value) {
          void runBrowse(activeBrowseSourceId.value, activeCategoryId.value, 1, 'replace', true)
        }
      }
    }, debounceMs)
  }

  async function submitSearch(overrideKeyword?: string): Promise<void> {
    clearDebounce()
    if (overrideKeyword !== undefined) keyword.value = overrideKeyword
    notifyKeywordChange(keyword.value)
    if (loadingInit.value) return
    await runSearch(1, 'replace')
  }

  function clearSearch(): void {
    clearDebounce()
    keyword.value = ''
    notifyKeywordChange('')
    resetSearchState()
    if (autoExploreOnEmpty && activeBrowseSourceId.value) {
      void runBrowse(activeBrowseSourceId.value, activeCategoryId.value, 1, 'replace', true)
    }
  }

  async function retrySearch(): Promise<void> {
    await runSearch(1, 'replace')
  }

  function setFilterValue(key: string, value: unknown): void {
    const next = { ...searchFilters.value }
    if (!isFilterValueActive(value)) {
      delete next[key]
    } else {
      next[key] = value
    }
    searchFilters.value = next
  }

  function resetFilters(): void {
    if (Object.keys(searchFilters.value).length === 0) return
    searchFilters.value = {}
    if (keyword.value.trim()) {
      void runSearch(1, 'replace')
    } else if (hasSearched.value) {
      resetSearchState()
      if (autoExploreOnEmpty && activeBrowseSourceId.value) {
        void runBrowse(activeBrowseSourceId.value, activeCategoryId.value, 1, 'replace', true)
      }
    }
  }

  async function applyFilters(): Promise<void> {
    await runSearch(1, 'replace')
  }

  function applySourceSelection(next: string[]): void {
    selectedSourceIds.value = next
    searchFilters.value = {}
    notifySourceIdChange(next.length === 1 ? (next[0] ?? null) : null)

    if (keyword.value.trim()) {
      if (hasSearched.value) void runSearch(1, 'replace')
      return
    }

    resetSearchState()
    activeCategoryId.value = null
    if (exploreActivated.value && activeBrowseSourceId.value) {
      void runBrowse(activeBrowseSourceId.value, null, 1, 'replace', true)
    } else {
      resetBrowseState()
    }
  }

  function toggleSource(sourceId: string): void {
    const next = selectedSourceIds.value.includes(sourceId)
      ? selectedSourceIds.value.filter((id) => id !== sourceId)
      : [...selectedSourceIds.value, sourceId]
    applySourceSelection(next)
  }

  function selectSingleSource(sourceId: string | null): void {
    applySourceSelection(sourceId ? [sourceId] : [])
  }

  function clearSourceFilter(): void {
    applySourceSelection([])
  }

  async function selectCategory(categoryId: string | null): Promise<void> {
    if (!activeBrowseSourceId.value) return
    await runBrowse(activeBrowseSourceId.value, categoryId, 1, 'replace', false)
  }

  async function triggerExplore(sourceId?: string | null): Promise<void> {
    const targetId = sourceId ?? activeBrowseSourceId.value ?? enabledSources.value[0]?.id ?? null
    if (!targetId) return
    if (
      sourceId &&
      (selectedSourceIds.value.length !== 1 || selectedSourceIds.value[0] !== sourceId)
    ) {
      selectedSourceIds.value = [sourceId]
      notifySourceIdChange(sourceId)
    }
    resetSearchState()
    await runBrowse(targetId, null, 1, 'replace', true)
  }

  async function retryBrowse(): Promise<void> {
    if (!activeBrowseSourceId.value) return
    await runBrowse(activeBrowseSourceId.value, activeCategoryId.value, 1, 'replace', true)
  }

  async function loadMore(): Promise<void> {
    if (hasSearched.value) {
      if (!hasMoreResults.value) return
      await runSearch(searchPage.value + 1, 'append')
    } else if (activeBrowseSourceId.value && hasMoreBrowse.value) {
      await runBrowse(
        activeBrowseSourceId.value,
        activeCategoryId.value,
        browsePage.value + 1,
        'append',
        false,
      )
    }
  }

  if (options.keyword !== undefined) {
    watch(
      () => toValue(options.keyword) ?? '',
      (next) => {
        if (pendingKeywordEmit !== undefined) {
          const expected = pendingKeywordEmit
          pendingKeywordEmit = undefined
          if (next === expected) return
        }
        clearDebounce()
        keyword.value = next
        if (loadingInit.value) return

        const trimmed = next.trim()
        if (trimmed) {
          if (
            (trimmed !== lastSearchKeyword.value || !hasSearched.value) &&
            enabledSources.value.length > 0
          ) {
            void runSearch(1, 'replace')
          }
          return
        }

        if (hasSearched.value || lastSearchKeyword.value) {
          resetSearchState()
          if (autoExploreOnEmpty && activeBrowseSourceId.value) {
            void runBrowse(activeBrowseSourceId.value, activeCategoryId.value, 1, 'replace', true)
          }
        }
      },
    )
  }

  if (options.initialSourceId !== undefined) {
    watch(
      () => toValue(options.initialSourceId) ?? null,
      (nextId) => {
        if (pendingSourceEmit !== undefined) {
          const expected = pendingSourceEmit
          pendingSourceEmit = undefined
          if (nextId === expected) return
        }
        if (nextId && enabledSources.value.some((s) => s.id === nextId)) {
          const alreadySelected =
            selectedSourceIds.value.length === 1 && selectedSourceIds.value[0] === nextId
          selectedSourceIds.value = [nextId]
          if (!alreadySelected) {
            searchFilters.value = {}
          }
          if (keyword.value.trim() === '' && !hasSearched.value && exploreActivated.value) {
            const alreadyShowingTarget =
              lastBrowsedSourceId === nextId &&
              activeCategoryId.value === null &&
              (browsing.value || homeSections.value.length > 0 || browseItems.value.length > 0)
            if (!alreadyShowingTarget) {
              activeCategoryId.value = null
              void runBrowse(nextId, null, 1, 'replace', true)
            }
          }
        } else if (!nextId && selectedSourceIds.value.length > 0) {
          selectedSourceIds.value = []
          searchFilters.value = {}
          if (keyword.value.trim() === '' && !hasSearched.value && exploreActivated.value) {
            activeCategoryId.value = null
            if (activeBrowseSourceId.value) {
              void runBrowse(activeBrowseSourceId.value, null, 1, 'replace', true)
            } else {
              resetBrowseState()
            }
          }
        }
      },
    )
  }

  watch(onlineAuthRefreshTick, () => {
    if (disposed) return
    clearOnlineBrowseSnapshot(adapter.domain)
    void adapter
      .listSources()
      .then((list) => {
        if (disposed) return
        sources.value = list
        if (hasSearched.value) {
          void runSearch(1, 'replace')
        } else if (showBrowseView.value && activeBrowseSourceId.value) {
          void runBrowse(
            activeBrowseSourceId.value,
            activeCategoryId.value,
            1,
            'replace',
            true,
          )
        }
      })
      .catch(() => {})
  })

  if (autoInit) {
    onMounted(() => {
      void init()
    })
  }

  onScopeDispose(() => {
    persistSessionSnapshot()
    disposed = true
    clearDebounce()
    abortSearch()
    abortBrowse()
    initSeq += 1
    searchSeq += 1
    browseSeq += 1
  })

  return {
    loadingInit,
    sources,
    enabledSources,
    sourcesLoadError,
    keyword,
    selectedSourceIds,
    activeBrowseSourceId,
    searching,
    loadingMore,
    searchPage,
    hasMoreResults,
    hasSearched,
    lastSearchKeyword,
    searchResults,
    searchErrors,
    searchToasts,
    browsing,
    loadingMoreBrowse,
    browsePage,
    hasMoreBrowse,
    browseCategories,
    activeCategoryId,
    browseItems,
    browseError,
    exploreSupported,
    showBrowseView,
    showHomeView,
    homeSections,
    homeSectionVMs,
    activeFiltersSchema,
    searchFilters,
    activeFilterCount,
    displayItems,
    displayVMs,
    itemStates,
    isBusy,
    isLoadingPrimary,
    activeHasMore,
    activeLoadingMore,
    init,
    retryInit,
    setKeyword,
    submitSearch,
    clearSearch,
    retrySearch,
    setFilterValue,
    resetFilters,
    applyFilters,
    toggleSource,
    selectSingleSource,
    clearSourceFilter,
    selectCategory,
    triggerExplore,
    retryBrowse,
    loadMore,
  }
}
