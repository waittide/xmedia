<script setup lang="ts">
import { computed, ref } from 'vue'
import { useRouter } from 'vue-router'
import { LuBookOpen, LuCheck, LuDownload, LuPlus } from 'vue-icons-plus/lu'
import OnlineMediaSearchShell from '@/components/online-sources/OnlineMediaSearchShell.vue'
import { useOnlineSearchBrowse } from '@/components/online-sources/useOnlineSearchBrowse'
import {
  DropdownMenuItem,
} from '@/components/ui'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import { useOnlineDownloadsStore } from '@/domains/book/onlineDownloads'
import {
  itemRoute,
  playRoute,
  type MediaItemVM,
  type OnlineItemSnapshot,
  type TrackedItemRef,
} from '@/sources'
import { useSnackbarStore } from '@/stores/snackbar'
import {
  buildOnlineCoverUrl,
  onlineBookApi,
  type AggregatedSearchItemDto,
  type BookSourceSummaryDto,
  type OnlineDownloadJobDto,
} from '../onlineApi'
import { useCatalogStore } from '../store'
import OnlineDownloadModal, { type OnlineDownloadTarget } from './OnlineDownloadModal.vue'
import { setOnlineBookReaderContext } from './online-reader/chapterMatch'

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
  'update:sourceId': [sourceId: string | null]
}>()

const { t } = useI18n()
const router = useRouter()
const catalogStore = useCatalogStore()
const snackbar = useSnackbarStore()
const onlineDownloadsStore = useOnlineDownloadsStore()

// Lightweight session map for newly tracked books (avoids fetching up to 10,000 books on mount)
const trackedBookIdByKey = ref<Record<string, string>>({})
const busyActionKeys = ref<Set<string>>(new Set())
const downloadTarget = ref<OnlineDownloadTarget | null>(null)
const modalTrackedJobId = ref<string | null>(null)

function setBusyKey(key: string, active: boolean): void {
  const next = new Set(busyActionKeys.value)
  if (active) next.add(key)
  else next.delete(key)
  busyActionKeys.value = next
}

function itemNaturalKey(sourceId: string, bookUrl: string): string {
  return `${sourceId}:${bookUrl}`
}

function resolveTrackedBookId(sourceId: string, bookUrl: string): string | undefined {
  const key = itemNaturalKey(sourceId, bookUrl)
  if (trackedBookIdByKey.value[key]) return trackedBookIdByKey.value[key]
  const cachedInCatalog = catalogStore.books.find(
    (b) => b.online_tracking?.source_id === sourceId && b.online_tracking?.book_url === bookUrl,
  )
  return cachedInCatalog?.id
}

let cachedInitialExplore: {
  sourceId: string
  res: Awaited<ReturnType<typeof onlineBookApi.explore>>
  ts: number
} | null = null

const searchState = useOnlineSearchBrowse<AggregatedSearchItemDto, BookSourceSummaryDto>(
  {
    domain: 'book',
    listSources: () => onlineBookApi.listSources(),
    search: async ({ keyword, sourceIds, page, filters, signal }) => {
      const res = await onlineBookApi.search(keyword, sourceIds, page, { signal, filters })
      return {
        results: res.items,
        page: res.page || page,
        hasMore: res.items.length > 0,
        errors: res.errors,
        toasts: res.toasts,
      }
    },
    listCategories: async (sourceId, signal) => {
      const res = await onlineBookApi.explore(sourceId, null, 1, { signal })
      cachedInitialExplore = { sourceId, res, ts: Date.now() }
      return {
        categories: (res.categories ?? []).map((cat) => ({
          id: cat.id,
          name: cat.title,
          url: cat.id,
        })),
        hasExplore: res.has_explore,
      }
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
          sourceId: res.source_id,
          sourceName: res.source_name,
        }
      }
      cachedInitialExplore = null
      const res = await onlineBookApi.explore(sourceId, category?.id ?? null, page, { signal })
      return {
        results: res.items ?? [],
        page: res.page || page,
        hasMore: (res.items?.length ?? 0) > 0,
        sourceId: res.source_id,
        sourceName: res.source_name,
      }
    },
    fetchHome: async (sourceId, signal) => {
      const res = await onlineBookApi.fetchHome(sourceId, { signal })
      return {
        hasHome: res.has_home,
        sections: res.sections ?? [],
      }
    },
    resolveUrl: (url, sourceId, signal) =>
      onlineBookApi.resolvePluginUrl(url, sourceId, { signal }),
    getItemKey: (item) => itemNaturalKey(item.source_id, item.book.book_url),
    toTrackedRef: (item): TrackedItemRef => ({
      scope: 'online',
      domain: 'book',
      sourceId: item.source_id,
      ref: item.book.book_url,
      hints: {
        title: item.book.name,
        cover: item.book.cover_url
          ? buildOnlineCoverUrl(item.book.cover_url, item.source_id) || undefined
          : undefined,
        author: item.book.author || undefined,
      },
    }),
    toMediaItemVM: (item, state?: OnlineItemSnapshot | null): MediaItemVM => {
      const cover = item.book.cover_url
        ? buildOnlineCoverUrl(item.book.cover_url, item.source_id) || undefined
        : undefined
      const trackedId = resolveTrackedBookId(item.source_id, item.book.book_url)
      const ref: TrackedItemRef = {
        scope: 'online',
        domain: 'book',
        sourceId: item.source_id,
        ref: item.book.book_url,
        hints: {
          title: item.book.name,
          cover,
          author: item.book.author || undefined,
        },
      }
      const subtitleParts = [
        item.book.author || t('catalog.unknownAuthor'),
        item.book.word_count || '',
      ].filter(Boolean)
      const progressPercent =
        state && state.progressRatio !== null && Number.isFinite(state.progressRatio)
          ? Math.min(100, Math.max(0, Math.round(state.progressRatio * 100)))
          : undefined

      return {
        ref,
        title: item.book.name,
        subtitle: subtitleParts.join(' · '),
        cover,
        coverAspect: item.book.cover_aspect || undefined,
        badge: {
          source: item.source_name || state?.sourceName || undefined,
          sourceKind: 'online',
          progressPercent,
          status: trackedId ? t('online.trackedBadge') : item.book.last_chapter || undefined,
          availability: state?.availability ?? 'ok',
          blocked: state?.blocked ?? false,
        },
        to: trackedId
          ? itemRoute({ scope: 'local', domain: 'book', id: trackedId })
          : itemRoute(ref),
        playTo: trackedId
          ? playRoute({ scope: 'local', domain: 'book', id: trackedId })
          : playRoute(ref),
      }
    },
    autoExploreOnEmpty: true,
    defaultExploreFirstSource: true,
  },
  {
    keyword: () => props.keyword,
    initialSourceId: () => props.initialSourceId,
    onKeywordChange: (kw) => emit('update:keyword', kw),
    onSourceIdChange: (id) => emit('update:sourceId', id),
  },
)

const itemsByKey = computed(() => {
  const map = new Map<string, AggregatedSearchItemDto>()
  for (const entry of searchState.displayItems.value) {
    map.set(itemNaturalKey(entry.source_id, entry.book.book_url), entry)
  }
  for (const sec of searchState.homeSections.value) {
    for (const entry of sec.items) {
      const key = itemNaturalKey(entry.source_id, entry.book.book_url)
      if (!map.has(key)) map.set(key, entry)
    }
  }
  return map
})

const modalTrackedJob = computed<OnlineDownloadJobDto | null>(() => {
  if (!modalTrackedJobId.value) return null
  return onlineDownloadsStore.jobs.find((j) => j.id === modalTrackedJobId.value) ?? null
})

function findRawItem(vm: MediaItemVM): AggregatedSearchItemDto | null {
  if (vm.ref.scope === 'local') return null
  return itemsByKey.value.get(itemNaturalKey(vm.ref.sourceId, vm.ref.ref)) ?? null
}

function resolveBookCoverAspect(vm: MediaItemVM, raw: AggregatedSearchItemDto | null): string | null {
  if (raw?.book.cover_aspect) return raw.book.cover_aspect
  if (vm.coverAspect) return vm.coverAspect
  if (vm.ref.scope === 'online') {
    const { sourceId } = vm.ref
    const src = searchState.enabledSources.value.find((s) => s.id === sourceId)
    if (src?.cover_aspect) return src.cover_aspect
  }
  return null
}

function handleOpenDetail(vm: MediaItemVM): void {
  if (vm.ref.scope === 'local') return
  const trackedId = resolveTrackedBookId(vm.ref.sourceId, vm.ref.ref)
  if (trackedId) {
    return
  }
  const raw = findRawItem(vm)
  const coverAspect = resolveBookCoverAspect(vm, raw)
  if (raw) {
    setOnlineBookReaderContext({
      sourceId: raw.source_id,
      sourceName: raw.source_name,
      name: raw.book.name,
      author: raw.book.author,
      bookUrl: raw.book.book_url,
      tocUrl: '',
      coverUrl: raw.book.cover_url,
      coverAspect,
      intro: raw.book.intro,
      currentChapterIndex: 0,
    })
  } else {
    setOnlineBookReaderContext({
      sourceId: vm.ref.sourceId,
      sourceName: vm.badge?.source ?? '',
      name: vm.title,
      author: vm.ref.hints?.author ?? '',
      bookUrl: vm.ref.ref,
      tocUrl: vm.ref.hints?.extra?.toc ?? '',
      coverUrl: vm.cover ?? null,
      coverAspect,
      intro: null,
      currentChapterIndex: 0,
    })
  }
}

function handleOpenReader(vm: MediaItemVM): void {
  if (vm.ref.scope === 'local') return
  const trackedId = resolveTrackedBookId(vm.ref.sourceId, vm.ref.ref)
  if (trackedId) {
    void router.push(playRoute({ scope: 'local', domain: 'book', id: trackedId }))
    return
  }
  const raw = findRawItem(vm)
  if (raw) {
    setOnlineBookReaderContext({
      sourceId: raw.source_id,
      sourceName: raw.source_name,
      name: raw.book.name,
      author: raw.book.author,
      bookUrl: raw.book.book_url,
      tocUrl: '',
      coverUrl: raw.book.cover_url,
      intro: raw.book.intro,
      currentChapterIndex: 0,
    })
  } else {
    setOnlineBookReaderContext({
      sourceId: vm.ref.sourceId,
      sourceName: vm.badge?.source ?? '',
      name: vm.title,
      author: vm.ref.hints?.author ?? '',
      bookUrl: vm.ref.ref,
      tocUrl: vm.ref.hints?.extra?.toc ?? '',
      coverUrl: vm.cover ?? null,
      intro: null,
      currentChapterIndex: 0,
    })
  }
  void router.push(playRoute(vm.ref))
}

async function handleTrackToLibrary(vm: MediaItemVM): Promise<void> {
  if (vm.ref.scope === 'local') return
  const existingId = resolveTrackedBookId(vm.ref.sourceId, vm.ref.ref)
  if (existingId) {
    void router.push(itemRoute({ scope: 'local', domain: 'book', id: existingId }))
    return
  }
  const raw = findRawItem(vm)
  if (!raw) return
  const key = itemNaturalKey(raw.source_id, raw.book.book_url)
  if (busyActionKeys.value.has(key)) return
  setBusyKey(key, true)
  try {
    const detailRes = await onlineBookApi
      .fetchBookInfo(raw.source_id, raw.book.book_url, {
        name: raw.book.name,
        author: raw.book.author,
        book_url: raw.book.book_url,
        toc_url: '',
        cover_url: raw.book.cover_url,
        intro: raw.book.intro,
      })
      .catch(() => null)
    const created = await onlineBookApi.trackOnlineBook({
      source_id: raw.source_id,
      name: detailRes?.detail.name || raw.book.name,
      author: detailRes?.detail.author || raw.book.author,
      book_url: raw.book.book_url,
      toc_url: detailRes?.detail.toc_url || '',
      cover_url: detailRes?.detail.cover_url ?? raw.book.cover_url,
      intro: detailRes?.detail.intro ?? raw.book.intro,
      kind: detailRes?.detail.kind ?? raw.book.kind,
      last_chapter: detailRes?.detail.last_chapter ?? raw.book.last_chapter,
    })
    trackedBookIdByKey.value = { ...trackedBookIdByKey.value, [key]: created.id }
    void catalogStore.refreshSidebarData()
    snackbar.show({
      message: t('online.trackedSuccess', { title: created.metadata.title }),
      actionLabel: t('online.viewBook'),
      onAction: () => {
        void router.push(itemRoute({ scope: 'local', domain: 'book', id: created.id }))
      },
    })
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    setBusyKey(key, false)
  }
}

async function handleOpenDownload(vm: MediaItemVM): Promise<void> {
  if (vm.ref.scope === 'local') return
  const raw = findRawItem(vm)
  if (!raw) return
  const key = `dl:${itemNaturalKey(raw.source_id, raw.book.book_url)}`
  if (busyActionKeys.value.has(key)) return
  setBusyKey(key, true)
  try {
    const detailRes = await onlineBookApi.fetchBookInfo(raw.source_id, raw.book.book_url, {
      name: raw.book.name,
      author: raw.book.author,
      book_url: raw.book.book_url,
      toc_url: '',
      cover_url: raw.book.cover_url,
      intro: raw.book.intro,
    })
    downloadTarget.value = {
      bookId: resolveTrackedBookId(raw.source_id, raw.book.book_url),
      sourceId: raw.source_id,
      sourceName: raw.source_name,
      bookName: detailRes.detail.name || raw.book.name,
      author: detailRes.detail.author || raw.book.author,
      bookUrl: raw.book.book_url,
      tocUrl: detailRes.detail.toc_url,
      coverUrl: detailRes.detail.cover_url ?? raw.book.cover_url,
      intro: detailRes.detail.intro ?? raw.book.intro,
    }
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    setBusyKey(key, false)
  }
}

function handleJobUpdated(job: OnlineDownloadJobDto): void {
  modalTrackedJobId.value = job.id
  onlineDownloadsStore.trackJob(job)
}

function closeDownloadModal(): void {
  downloadTarget.value = null
  modalTrackedJobId.value = null
}

function submitSearch(kw?: string): Promise<void> {
  return searchState.submitSearch(kw)
}

function clearSearch(): void {
  searchState.clearSearch()
}

defineExpose({
  submitSearch,
  clearSearch,
  refresh: () => searchState.retryInit(),
  refreshSources: () => searchState.retryInit(),
})
</script>

<template><div>
    <OnlineMediaSearchShell
      domain="book"
      :keyword="searchState.keyword.value"
      :show-search-input="showSearchInput"
      :hide-source-selector="hideSourceSelector"
      :search-placeholder="t('online.searchPlaceholder')"
      :loading-init="searchState.loadingInit.value"
      :sources-load-error="searchState.sourcesLoadError.value"
      :enabled-sources="searchState.enabledSources.value"
      :selected-source-ids="searchState.selectedSourceIds.value"
      :searching="searchState.searching.value"
      :browsing="searchState.browsing.value"
      :has-searched="searchState.hasSearched.value"
      :last-search-keyword="searchState.lastSearchKeyword.value"
      :search-errors="searchState.searchErrors.value"
      :search-toasts="searchState.searchToasts.value"
      :show-browse-view="searchState.showBrowseView.value"
      :show-home-view="searchState.showHomeView.value"
      :home-sections="searchState.homeSectionVMs.value"
      :filters-schema="searchState.activeFiltersSchema.value"
      :filter-values="searchState.searchFilters.value"
      :active-filter-count="searchState.activeFilterCount.value"
      :browse-categories="searchState.browseCategories.value"
      :active-category-id="searchState.activeCategoryId.value"
      :browse-error="searchState.browseError.value"
      :items="searchState.displayVMs.value"
      item-aspect="poster"
      item-cover-style="book"
      :item-states="searchState.itemStates"
      :has-more="searchState.activeHasMore.value"
      :loading-more="searchState.activeLoadingMore.value"
      :idle-hint="t('online.idleHint')"
      @update:keyword="searchState.setKeyword($event)"
      @search-submit="searchState.submitSearch()"
      @search-clear="searchState.clearSearch()"
      @toggle-source="searchState.toggleSource($event)"
      @clear-sources="searchState.clearSourceFilter()"
      @select-category="searchState.selectCategory($event)"
      @retry-init="searchState.retryInit()"
      @retry-browse="searchState.retryBrowse()"
      @retry-search="searchState.retrySearch()"
      @load-more="searchState.loadMore()"
      @select-item="handleOpenDetail"
      @update-filter="searchState.setFilterValue"
      @reset-filters="searchState.resetFilters()"
      @apply-filters="searchState.applyFilters()"
    >
      <template #card-menu="{ item }">
        <DropdownMenuItem @select="handleOpenReader(item)"><component :is="LuBookOpen" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('online.readNow') }}</span></DropdownMenuItem><DropdownMenuItem @select="handleTrackToLibrary(item)"><component :is="
            item.ref.scope !== 'local' && resolveTrackedBookId(item.ref.sourceId, item.ref.ref)
              ? LuCheck
              : LuPlus
          " class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ 
            item.ref.scope !== 'local' && resolveTrackedBookId(item.ref.sourceId, item.ref.ref)
              ? t('online.inLibrary')
              : t('online.addToLibrary')
           }}</span></DropdownMenuItem><DropdownMenuItem @select="handleOpenDownload(item)"><component :is="LuDownload" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('online.downloadPack') }}</span></DropdownMenuItem>
      </template>
    </OnlineMediaSearchShell><OnlineDownloadModal
      :open="downloadTarget !== null"
      :target="downloadTarget"
      :external-job="modalTrackedJob"
      @close="closeDownloadModal"
      @job-updated="handleJobUpdated"
    />
  </div></template>
