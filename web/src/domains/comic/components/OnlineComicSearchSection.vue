<script setup lang="ts">
import OnlineMediaSearchShell from '@/components/online-sources/OnlineMediaSearchShell.vue'
import {
  useOnlineSearchBrowse,
  type OnlineBrowseCategory,
} from '@/components/online-sources/useOnlineSearchBrowse'
import { useComicI18n as useI18n } from '@/domains/comic/i18n'
import {
  onlineComicApi,
  type ComicSearchResultItem,
  type ComicSourceSummaryDto,
  type OnlineComicExploreResponseDto,
} from '@/domains/comic/onlineApi'
import {
  onlineSearchItemToMediaItemVM,
  onlineSearchItemToTrackedRef,
  saveOnlineComicContext,
} from '@/domains/comic/utils/mappers'
import type { MediaItemVM } from '@/sources'

const props = withDefaults(
  defineProps<{
    keyword: string
    initialSourceId?: string | null
    showSearchInput?: boolean
    hideSourceSelector?: boolean
  }>(),
  {
    initialSourceId: null,
    showSearchInput: false,
    hideSourceSelector: false,
  },
)

const emit = defineEmits<{
  'update:keyword': [value: string]
  'update:sourceId': [value: string | null]
}>()

const { t } = useI18n()

let cachedInitialExplore: {
  sourceId: string
  res: OnlineComicExploreResponseDto
  ts: number
} | null = null

const browse = useOnlineSearchBrowse<ComicSearchResultItem, ComicSourceSummaryDto>(
  {
    domain: 'comic',
    listSources: () => onlineComicApi.listSources(),
    search: async ({ keyword, sourceIds, page, filters, signal }) => {
      const res = await onlineComicApi.search(keyword, sourceIds, page, { signal, filters })
      return {
        results: res.results ?? [],
        page: res.page || page,
        hasMore: (res.results?.length ?? 0) > 0,
        errors: res.errors ?? [],
        toasts: res.toasts ?? [],
      }
    },
    fetchHome: async (sourceId, signal) => {
      const res = await onlineComicApi.fetchHome(sourceId, { signal })
      return {
        hasHome: res.has_home,
        sections: res.sections ?? [],
      }
    },
    resolveUrl: (url, sourceId, signal) =>
      onlineComicApi.resolvePluginUrl(url, sourceId, { signal }),
    listCategories: async (sourceId, signal) => {
      const res = await onlineComicApi.explore(sourceId, null, 1, { signal })
      cachedInitialExplore = { sourceId, res, ts: Date.now() }
      const categories: OnlineBrowseCategory[] = (res.categories ?? []).map((cat, idx) => ({
        id: cat.url || `cat-${idx}-${cat.title}`,
        name: cat.title,
        url: cat.url,
      }))
      const hasExplore = categories.length > 0 || (res.items?.length ?? 0) > 0
      return { categories, hasExplore }
    },
    browse: async ({ sourceId, category, page, signal }) => {
      if (
        !category &&
        page === 1 &&
        cachedInitialExplore &&
        cachedInitialExplore.sourceId === sourceId &&
        Date.now() - cachedInitialExplore.ts < 5000
      ) {
        const res = cachedInitialExplore.res
        cachedInitialExplore = null
        return {
          results: res.items ?? [],
          page: res.page || 1,
          hasMore: (res.items?.length ?? 0) > 0,
          sourceId,
        }
      }
      cachedInitialExplore = null
      const res = await onlineComicApi.explore(sourceId, category?.url ?? null, page, { signal })
      return {
        results: res.items ?? [],
        page: res.page || page,
        hasMore: (res.items?.length ?? 0) > 0,
        sourceId,
      }
    },
    getItemKey: (item) => `${item.source_id}:${item.comic_url}`,
    toTrackedRef: onlineSearchItemToTrackedRef,
    toMediaItemVM: onlineSearchItemToMediaItemVM,
    autoExploreOnEmpty: true,
    defaultExploreFirstSource: true,
  },
  {
    keyword: () => props.keyword,
    initialSourceId: () => props.initialSourceId,
    onKeywordChange: (next) => emit('update:keyword', next),
    onSourceIdChange: (next) => emit('update:sourceId', next),
  },
)

function findRawItem(vm: MediaItemVM): ComicSearchResultItem | undefined {
  if (vm.ref.scope !== 'online') return undefined
  const { sourceId, ref } = vm.ref
  const inDisplay = browse.displayItems.value.find(
    (item) => item.source_id === sourceId && item.comic_url === ref,
  )
  if (inDisplay) return inDisplay
  for (const sec of browse.homeSections.value) {
    const found = sec.items.find(
      (item) => item.source_id === sourceId && item.comic_url === ref,
    )
    if (found) return found
  }
  return undefined
}

function resolveComicCoverAspect(vm: MediaItemVM, raw?: ComicSearchResultItem): string | null {
  if (raw?.cover_aspect) return raw.cover_aspect
  if (vm.coverAspect) return vm.coverAspect
  if (vm.ref.scope === 'online') {
    const { sourceId } = vm.ref
    const src = browse.enabledSources.value.find((s) => s.id === sourceId)
    if (src?.cover_aspect) return src.cover_aspect
  }
  return null
}

function handleSelectItem(vm: MediaItemVM): void {
  if (vm.ref.scope !== 'online') return
  const raw = findRawItem(vm)
  const activeKw = (browse.lastSearchKeyword.value || browse.keyword.value).trim()
  const activeSrc =
    browse.selectedSourceIds.value.length === 1
      ? (browse.selectedSourceIds.value[0] ?? null)
      : null

  saveOnlineComicContext({
    sourceId: vm.ref.sourceId,
    sourceName: raw?.source_name || vm.badge?.source || undefined,
    comicUrl: vm.ref.ref,
    title: raw?.title || vm.title,
    author: raw?.author || vm.ref.hints?.author,
    coverUrl: raw?.cover_url ?? vm.ref.hints?.cover ?? null,
    coverAspect: resolveComicCoverAspect(vm, raw),
    intro: raw?.intro ?? null,
    returnKeyword: activeKw || undefined,
    returnSourceId: activeSrc,
  })
}

defineExpose({
  submitSearch: (kw?: string) => browse.submitSearch(kw),
  clearSearch: () => browse.clearSearch(),
  refresh: () => browse.retryInit(),
})
</script>

<template><OnlineMediaSearchShell
    domain="comic"
    :keyword="browse.keyword.value"
    :show-search-input="showSearchInput"
    :hide-source-selector="hideSourceSelector"
    :search-placeholder="t('online.searchPlaceholder')"
    :loading-init="browse.loadingInit.value"
    :sources-load-error="browse.sourcesLoadError.value"
    :enabled-sources="browse.enabledSources.value"
    :selected-source-ids="browse.selectedSourceIds.value"
    :searching="browse.searching.value"
    :browsing="browse.browsing.value"
    :has-searched="browse.hasSearched.value"
    :last-search-keyword="browse.lastSearchKeyword.value"
    :search-errors="browse.searchErrors.value"
    :search-toasts="browse.searchToasts.value"
    :show-browse-view="browse.showBrowseView.value"
    :show-home-view="browse.showHomeView.value"
    :home-sections="browse.homeSectionVMs.value"
    :filters-schema="browse.activeFiltersSchema.value"
    :filter-values="browse.searchFilters.value"
    :active-filter-count="browse.activeFilterCount.value"
    :browse-categories="browse.browseCategories.value"
    :active-category-id="browse.activeCategoryId.value"
    :browse-error="browse.browseError.value"
    :items="browse.displayVMs.value"
    :item-states="browse.itemStates"
    item-aspect="poster"
    item-cover-style="book"
    :has-more="browse.activeHasMore.value"
    :loading-more="browse.activeLoadingMore.value"
    :settings-to="{ path: '/comic/settings/sources' }"
    :idle-hint="t('online.exploreEmpty')"
    @update:keyword="browse.setKeyword($event)"
    @search-submit="browse.submitSearch()"
    @search-clear="browse.clearSearch()"
    @toggle-source="browse.toggleSource($event)"
    @clear-sources="browse.clearSourceFilter()"
    @select-category="browse.selectCategory($event)"
    @retry-init="browse.retryInit()"
    @retry-browse="browse.retryBrowse()"
    @retry-search="browse.retrySearch()"
    @load-more="browse.loadMore()"
    @select-item="handleSelectItem"
    @update-filter="browse.setFilterValue"
    @reset-filters="browse.resetFilters()"
    @apply-filters="browse.applyFilters()"
  /></template>
