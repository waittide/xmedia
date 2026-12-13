import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { invalidateSwr } from '@/composables/useSwrCache'
import type { SegmentedOption } from '@/components/ui'
import {
  useBookCatalogQuerySync,
  type BookBrowseView,
} from '@/domains/book/components/catalog/useBookCatalogQuerySync'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import { useCatalogStore } from '@/domains/book/store'
import type { BookFormat, BookSortField } from '@/domains/book/types'
import { useSourceFilter, type SourceScope } from '@/sources'
import { useAppClientStore } from '@/stores/appServers'
import { useUploadStore } from '@/stores/uploads'

export interface UseBookLibraryCatalogOptions {
  submitOnlineSearch: (query: string) => void
  clearOnlineSearch: () => void
}

export function useBookLibraryCatalog(options: UseBookLibraryCatalogOptions) {
  const { t } = useI18n()
  const route = useRoute()
  const router = useRouter()
  const appClientStore = useAppClientStore()
  const catalogStore = useCatalogStore()
  const uploadStore = useUploadStore()

  const sourceFilter = useSourceFilter('book')
  const activeScope = computed<SourceScope>(() => sourceFilter.filter.value.scope)
  const onlineSourceId = computed(() =>
    activeScope.value === 'online' ? sourceFilter.filter.value.sourceId : null,
  )

  const activeView = ref<BookBrowseView>('items')
  const searchInput = ref('')
  const filterSheetOpen = ref(false)
  const manualRefreshing = ref(false)
  const localError = ref<string | null>(null)

  const isLocalScope = computed(() => activeScope.value === 'local')
  const isPoolScope = computed(() => activeScope.value === 'pool')
  const isOnlineScope = computed(() => activeScope.value === 'online')
  const isRemoteScope = computed(() => activeScope.value === 'remote')

  const { isSyncing, syncRouteQuery, applyRouteQuery } = useBookCatalogQuerySync({
    activeScope,
    getSourceId: () => sourceFilter.filter.value.sourceId,
    activeView,
    searchInput,
  })

  const selectedRemoteSourceId = computed(() => {
    const fromQuery =
      activeScope.value === 'remote' ? sourceFilter.filter.value.sourceId : null
    if (fromQuery && appClientStore.opdsRepositories.some((s) => s.id === fromQuery)) {
      return fromQuery
    }
    return appClientStore.opdsRepositories[0]?.id ?? ''
  })

  async function loadActiveLocalData(): Promise<void> {
    if (!isLocalScope.value) return
    localError.value = null
    try {
      if (activeView.value === 'authors' || activeView.value === 'tags') {
        await catalogStore.refreshSidebarData()
        return
      }
      await catalogStore.fetchBooks()
    } catch (err) {
      localError.value = err instanceof Error ? err.message : String(err)
    }
  }

  onMounted(() => {
    applyRouteQuery()
    void catalogStore.refreshSidebarData().catch(() => {})
    if (isLocalScope.value) {
      void loadActiveLocalData()
    }
  })

  watch(
    () => route.query,
    () => {
      if (isSyncing()) return
      applyRouteQuery()
      if (isLocalScope.value) {
        void loadActiveLocalData()
      }
    },
  )

  watch(
    () => [uploadStore.versionCounter, catalogStore.scanRefreshVersion],
    () => {
      invalidateSwr('book:')
      if (isLocalScope.value) {
        void loadActiveLocalData()
      }
    },
  )

  const viewModeOptions = computed<SegmentedOption<BookBrowseView>[]>(() => [
    { value: 'items', label: t('catalog.viewItems') },
    { value: 'authors', label: t('catalog.viewAuthors') },
    { value: 'tags', label: t('catalog.viewTags') },
  ])

  const sortOptions = computed(() => [
    { value: 'created_at', label: t('catalog.sortCreatedAt') },
    { value: 'updated_at', label: t('catalog.sortUpdatedAt') },
    { value: 'title', label: t('catalog.sortTitle') },
    { value: 'file_size', label: t('catalog.sortFileSize') },
  ])

  const isShowingBooksGrid = computed(
    () => isLocalScope.value && activeView.value === 'items',
  )

  const activeFilterCount = computed(() => {
    if (!isLocalScope.value) return 0
    if (activeView.value !== 'items') return 1
    return (
      catalogStore.filterFormats.length +
      catalogStore.filterLibraryIds.length +
      catalogStore.filterAuthors.length +
      catalogStore.filterTags.length +
      (catalogStore.includeMissing ? 1 : 0) +
      (catalogStore.sortBy !== 'created_at' || catalogStore.sortOrder !== 'desc' ? 1 : 0)
    )
  })

  const totalPages = computed(() =>
    Math.max(1, Math.ceil(catalogStore.total / catalogStore.pageSize)),
  )

  const filteredAuthors = computed(() => {
    const q = searchInput.value.trim().toLowerCase()
    if (!q) return catalogStore.authors
    return catalogStore.authors.filter((a) => a.name.toLowerCase().includes(q))
  })

  const filteredTags = computed(() => {
    const q = searchInput.value.trim().toLowerCase()
    if (!q) return catalogStore.tags
    return catalogStore.tags.filter((tg) => tg.name.toLowerCase().includes(q))
  })

  const headerCount = computed<number | null>(() => {
    if (!isLocalScope.value) return null
    if (activeView.value === 'authors') return filteredAuthors.value.length
    if (activeView.value === 'tags') return filteredTags.value.length
    return catalogStore.total
  })

  const templateLoading = computed(() => {
    if (!isLocalScope.value) return false
    if (isShowingBooksGrid.value) return catalogStore.loading
    return false
  })

  const templateError = computed<string | null>(() => {
    if (!isLocalScope.value) return null
    return localError.value
  })

  const templateEmpty = computed(() => {
    if (!isLocalScope.value || templateLoading.value || Boolean(templateError.value)) return false
    if (activeView.value === 'authors') return filteredAuthors.value.length === 0
    if (activeView.value === 'tags') return filteredTags.value.length === 0
    return catalogStore.books.length === 0
  })

  const emptyTitle = computed(() => {
    if (activeView.value === 'authors' || activeView.value === 'tags') {
      return t('collections.emptyResult')
    }
    if (activeFilterCount.value || searchInput.value.trim()) return t('catalog.emptyTitle')
    if (catalogStore.activeSection === 'recent') return t('catalog.emptyContinueTitle')
    if (catalogStore.activeSection === 'favorites') return t('catalog.emptyFavoritesTitle')
    if (catalogStore.activeSection === 'all') return t('home.welcomeEmptyTitle')
    return t('collections.emptyResult')
  })

  const emptyDescription = computed(() => {
    if (activeView.value !== 'items' || activeFilterCount.value || searchInput.value.trim()) return ''
    if (catalogStore.activeSection === 'recent') return t('catalog.emptyContinueHint')
    if (catalogStore.activeSection === 'favorites') return t('catalog.emptyFavoritesHint')
    return ''
  })

  function resolveLibraryName(libId: string): string {
    return catalogStore.libraries.find((l) => l.id === libId)?.name ?? libId
  }

  function handleScopeChange(nextScope: SourceScope): void {
    filterSheetOpen.value = false
    void sourceFilter.setScope(nextScope)
  }

  function handleViewChange(nextView: BookBrowseView): void {
    activeView.value = nextView
    syncRouteQuery()
    void loadActiveLocalData()
  }

  function handleSearchSubmit(query: string): void {
    const trimmed = query.trim()
    searchInput.value = query
    catalogStore.keyword = trimmed
    catalogStore.page = 1
    syncRouteQuery()
    if (isOnlineScope.value) {
      options.submitOnlineSearch(trimmed)
    } else if (isLocalScope.value) {
      void loadActiveLocalData()
    }
  }

  function handleSearchClear(): void {
    searchInput.value = ''
    catalogStore.keyword = ''
    catalogStore.page = 1
    syncRouteQuery()
    if (isOnlineScope.value) {
      options.clearOnlineSearch()
    } else if (isLocalScope.value) {
      void loadActiveLocalData()
    }
  }

  function handleOnlineKeywordSync(nextKw: string): void {
    searchInput.value = nextKw
    catalogStore.keyword = nextKw.trim()
    syncRouteQuery()
  }

  function handleOnlineSourceSync(nextSourceId: string | null): void {
    void sourceFilter.setSource(nextSourceId)
  }

  function handleRemoteSourceChange(nextSourceId: string): void {
    void sourceFilter.setSource(nextSourceId || null)
  }

  function goRemoteSettings(): void {
    void router.push('/book/settings/repositories')
  }

  function triggerRefetch(): void {
    catalogStore.page = 1
    syncRouteQuery()
    void loadActiveLocalData()
  }

  function handleSortByChange(val: string | number): void {
    const raw = String(val)
    if (raw === 'created_at' || raw === 'updated_at' || raw === 'title' || raw === 'file_size') {
      catalogStore.sortBy = raw as BookSortField
      triggerRefetch()
    }
  }

  function handlePageChange(nextPage: number): void {
    if (nextPage < 1 || nextPage > totalPages.value) return
    catalogStore.page = nextPage
    syncRouteQuery()
    void loadActiveLocalData()
  }

  function handleResetFilters(): void {
    activeView.value = 'items'
    catalogStore.activeSection = 'all'
    catalogStore.activeShelfId = ''
    catalogStore.resetFilters()
    searchInput.value = ''
    syncRouteQuery()
    void loadActiveLocalData()
  }

  function selectDimensionAuthor(author: string): void {
    activeView.value = 'items'
    catalogStore.filterAuthors = [author]
    catalogStore.page = 1
    syncRouteQuery()
    void loadActiveLocalData()
  }

  function selectDimensionTag(tag: string): void {
    activeView.value = 'items'
    catalogStore.filterTags = [tag]
    catalogStore.page = 1
    syncRouteQuery()
    void loadActiveLocalData()
  }

  function removeFormatChip(fmt: BookFormat): void {
    catalogStore.filterFormats = catalogStore.filterFormats.filter((f) => f !== fmt)
    triggerRefetch()
  }

  function removeLibraryChip(libId: string): void {
    catalogStore.filterLibraryIds = catalogStore.filterLibraryIds.filter((id) => id !== libId)
    triggerRefetch()
  }

  function removeAuthorChip(author: string): void {
    catalogStore.filterAuthors = catalogStore.filterAuthors.filter((a) => a !== author)
    triggerRefetch()
  }

  function removeTagChip(tag: string): void {
    catalogStore.filterTags = catalogStore.filterTags.filter((tg) => tg !== tag)
    triggerRefetch()
  }

  function toggleSortOrder(): void {
    catalogStore.sortOrder = catalogStore.sortOrder === 'desc' ? 'asc' : 'desc'
    triggerRefetch()
  }

  async function handleCardMutated(): Promise<void> {
    invalidateSwr('book:')
    await Promise.all([catalogStore.refreshSidebarData(), loadActiveLocalData()])
  }

  function handlePoolChanged(): void {
    void catalogStore.refreshSidebarData()
  }

  async function handleRefresh(): Promise<void> {
    if (manualRefreshing.value) return
    manualRefreshing.value = true
    try {
      await Promise.allSettled([catalogStore.refreshSidebarData(), loadActiveLocalData()])
    } finally {
      manualRefreshing.value = false
    }
  }

  return {
    sourceFilter,
    activeScope,
    onlineSourceId,
    activeView,
    searchInput,
    filterSheetOpen,
    manualRefreshing,
    isLocalScope,
    isPoolScope,
    isOnlineScope,
    isRemoteScope,
    selectedRemoteSourceId,
    viewModeOptions,
    sortOptions,
    isShowingBooksGrid,
    activeFilterCount,
    totalPages,
    filteredAuthors,
    filteredTags,
    headerCount,
    templateLoading,
    templateError,
    templateEmpty,
    emptyTitle,
    emptyDescription,
    resolveLibraryName,
    handleScopeChange,
    handleViewChange,
    handleSearchSubmit,
    handleSearchClear,
    handleOnlineKeywordSync,
    handleOnlineSourceSync,
    handleRemoteSourceChange,
    goRemoteSettings,
    triggerRefetch,
    handleSortByChange,
    handlePageChange,
    handleResetFilters,
    selectDimensionAuthor,
    selectDimensionTag,
    removeFormatChip,
    removeLibraryChip,
    removeAuthorChip,
    removeTagChip,
    toggleSortOrder,
    handleCardMutated,
    handlePoolChanged,
    handleRefresh,
  }
}
