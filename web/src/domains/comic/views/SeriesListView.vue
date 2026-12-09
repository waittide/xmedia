<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { RouterLink } from 'vue-router'
import {
  LuBookOpen,
  LuCheck,
  LuCompass,
  LuFolder,
  LuFolderMinus,
  LuFolderPlus,
  LuHeart,
  LuImage,
  LuLayoutGrid,
  LuListChecks,
  LuMoreVertical,
  LuPlay,
  LuPlus,
  LuTag,
  LuUploadCloud,
  LuX,
} from 'vue-icons-plus/lu'
import { withAuthToken } from '@/api/client'
import {
  DomainLibraryTemplate,
  useLibraryViewMode,
} from '@/components/domain'
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  MediaCoverImage,
} from '@/components/ui'
import { usePushMediaToSync } from '@/composables/usePushMediaToSync'
import { api } from '@/domains/comic/api'
import ComicCatalogFilterSheet from '@/domains/comic/components/catalog/ComicCatalogFilterSheet.vue'
import ComicShelfLayoutSheet, {
  type ComicGridCols,
} from '@/domains/comic/components/catalog/ComicShelfLayoutSheet.vue'
import ComicShelvesSheet from '@/domains/comic/components/catalog/ComicShelvesSheet.vue'
import { useComicLibraryCatalog } from '@/domains/comic/composables/useComicLibraryCatalog'
import { useComicI18n as useI18n } from '@/domains/comic/i18n'
import { useSidebarStore } from '@/domains/comic/store'
import type { SeriesSummaryDto } from '@/domains/comic/types'
import { itemRoute, playRoute } from '@/sources'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import { useUploadStore } from '@/stores/uploads'

const GRID_COLS_STORAGE_KEY = 'xmedia:comic:grid-cols'

function loadStoredGridCols(): ComicGridCols {
  try {
    const raw = window.localStorage.getItem(GRID_COLS_STORAGE_KEY)
    if (raw === '3') return 3
    if (raw === '4') return 4
    if (raw === '5') return 5
  } catch {
    // ignore storage errors
  }
  return 'auto'
}

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const sidebarStore = useSidebarStore()
const dialogStore = useDialogStore()
const snackbarStore = useSnackbarStore()
const uploadStore = useUploadStore()
const viewMode = useLibraryViewMode('comic')

const {
  activeView,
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
  seriesList,
  manualRefreshing,
  filterSheetOpen,
  viewOptions,
  activeFilterCount,
  activeFilterChips,
  taxonomyItems,
  headerTitle,
  headerCount,
  templateLoading,
  templateError,
  templateEmpty,
  templateEmptyTitle,
  updateQuery,
  handleViewChange,
  selectTaxonomyValue,
  handleSearchSubmit,
  handleSearchClear,
  removeFilterChip,
  resetLocalFilters,
  refreshActiveView,
  handleUnbindLocalSeries,
} = useComicLibraryCatalog({
  submitOnlineSearch: () => {},
  clearOnlineSearch: () => {},
  refreshOnlineSearch: async () => {},
})

const gridCols = ref<ComicGridCols>(loadStoredGridCols())
const layoutSheetOpen = ref(false)
const shelvesSheetOpen = ref(false)
const shelvesSheetMode = ref<'manage' | 'assign'>('manage')
const shelvesAssignSeriesIds = ref<string[]>([])
const shelvesAssignSubtitle = ref('')

const selectionMode = ref(false)
const selectedIds = ref<Set<string>>(new Set())
const batchBusy = ref(false)

function updateGridCols(next: ComicGridCols): void {
  gridCols.value = next
  try {
    window.localStorage.setItem(GRID_COLS_STORAGE_KEY, String(next))
  } catch {
    // ignore storage errors
  }
}

const gridContainerClass = computed(() => {
  switch (gridCols.value) {
    case 3:
      return 'grid grid-cols-3 gap-2.5 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6'
    case 4:
      return 'grid grid-cols-4 gap-1.5 sm:grid-cols-5 sm:gap-2 md:grid-cols-6 lg:grid-cols-7'
    case 5:
      return 'grid grid-cols-5 gap-1.5 sm:grid-cols-6 sm:gap-2 md:grid-cols-7 lg:grid-cols-8'
    default:
      return 'grid grid-cols-3 gap-2 sm:grid-cols-4 sm:gap-2.5 md:grid-cols-5 lg:grid-cols-6 xl:grid-cols-7 2xl:grid-cols-8'
  }
})

const selectedCount = computed(() => selectedIds.value.size)

const hasToolbarChips = computed(
  () => activeView.value !== 'items' || activeFilterChips.value.length > 0,
)

type ComicTab =
  | { key: string; kind: 'all'; label: string }
  | { key: string; kind: 'read_status'; value: 'in_progress' | 'unread' | 'completed'; label: string }
  | { key: string; kind: 'status'; value: 'ongoing'; label: string }
  | { key: string; kind: 'favorites'; label: string }
  | { key: string; kind: 'shelf'; shelfId: string; label: string }

const quickFilterTabs = computed<ComicTab[]>(() => [
  { key: 'all', kind: 'all', label: t('series.all') },
  { key: 'in_progress', kind: 'read_status', value: 'in_progress', label: t('series.readInProgress') },
  { key: 'unread', kind: 'read_status', value: 'unread', label: t('series.readUnread') },
  { key: 'completed', kind: 'read_status', value: 'completed', label: t('series.readCompleted') },
  { key: 'ongoing', kind: 'status', value: 'ongoing', label: t('series.statusOngoing') },
  { key: 'favorites', kind: 'favorites', label: t('nav.favorites') },
  ...sidebarStore.shelves.map((item) => ({
    key: `shelf-${item.shelf.id}`,
    kind: 'shelf' as const,
    shelfId: item.shelf.id,
    label: item.shelf.name,
  })),
])

function isQuickTabActive(tab: ComicTab): boolean {
  if (tab.kind === 'all') {
    return !readStatusFilter.value && !statusFilter.value && !favoritesOnly.value && !shelfId.value
  }
  if (tab.kind === 'read_status') {
    return readStatusFilter.value === tab.value && !statusFilter.value && !favoritesOnly.value && !shelfId.value
  }
  if (tab.kind === 'status') {
    return statusFilter.value === tab.value && !readStatusFilter.value && !favoritesOnly.value && !shelfId.value
  }
  if (tab.kind === 'favorites') {
    return favoritesOnly.value && !shelfId.value
  }
  return shelfId.value === tab.shelfId
}

function selectQuickTab(tab: ComicTab): void {
  if (selectionMode.value) {
    selectedIds.value = new Set()
  }
  if (tab.kind === 'all') {
    updateQuery({ read_status: null, status: null, favorites: null, shelf: null })
  } else if (tab.kind === 'read_status') {
    updateQuery({ read_status: tab.value, status: null, favorites: null, shelf: null })
  } else if (tab.kind === 'status') {
    updateQuery({ read_status: null, status: tab.value, favorites: null, shelf: null })
  } else if (tab.kind === 'favorites') {
    updateQuery({ read_status: null, status: null, favorites: '1', shelf: null })
  } else {
    updateQuery({ read_status: null, status: null, favorites: null, shelf: tab.shelfId })
  }
}

function isSelected(id: string): boolean {
  return selectedIds.value.has(id)
}

function enterManageMode(): void {
  if (activeView.value !== 'items') {
    handleViewChange('items')
  }
  selectionMode.value = true
  selectedIds.value = new Set()
}

function exitManageMode(): void {
  selectionMode.value = false
  selectedIds.value = new Set()
}

function toggleSelect(id: string): void {
  const next = new Set(selectedIds.value)
  if (next.has(id)) next.delete(id)
  else next.add(id)
  selectedIds.value = next
}

function selectAllVisible(): void {
  const next = new Set(selectedIds.value)
  for (const s of seriesList.value) {
    next.add(s.id)
  }
  selectedIds.value = next
}

function invertVisibleSelection(): void {
  const next = new Set(selectedIds.value)
  for (const s of seriesList.value) {
    if (next.has(s.id)) next.delete(s.id)
    else next.add(s.id)
  }
  selectedIds.value = next
}

function handleItemClick(event: MouseEvent, series: SeriesSummaryDto): void {
  if (!selectionMode.value) return
  event.preventDefault()
  event.stopPropagation()
  toggleSelect(series.id)
}

function openManageGroups(): void {
  shelvesSheetMode.value = 'manage'
  shelvesAssignSeriesIds.value = []
  shelvesAssignSubtitle.value = ''
  shelvesSheetOpen.value = true
}

function openAssignShelfForSeries(series: SeriesSummaryDto): void {
  shelvesSheetMode.value = 'assign'
  shelvesAssignSeriesIds.value = [series.id]
  shelvesAssignSubtitle.value = series.title
  shelvesSheetOpen.value = true
}

function openAssignShelfForSelected(): void {
  const ids = Array.from(selectedIds.value)
  if (ids.length === 0) return
  shelvesSheetMode.value = 'assign'
  shelvesAssignSeriesIds.value = ids
  shelvesAssignSubtitle.value = t('library.selectedCount', { count: ids.length })
  shelvesSheetOpen.value = true
}

function handleSelectShelfFromSheet(nextShelfId: string): void {
  if (activeView.value !== 'items') {
    handleViewChange('items')
  }
  updateQuery({ read_status: null, status: null, favorites: null, shelf: nextShelfId })
}

function handleDeletedShelf(deletedId: string): void {
  if (shelfId.value === deletedId) {
    updateQuery({ shelf: null })
  }
}

async function handleToggleFavorite(series: SeriesSummaryDto): Promise<void> {
  const nextFav = !series.is_favorite
  try {
    await api.setFavorite(series.id, nextFav)
    snackbarStore.show(
      nextFav ? t('library.favoriteAddedToast') : t('library.favoriteRemovedToast'),
    )
    uploadStore.notifyCatalogChanged()
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function handleRemoveSeriesFromCurrentShelf(seriesIdsToRemove: string[]): Promise<void> {
  const currentId = shelfId.value
  if (!currentId || seriesIdsToRemove.length === 0) return
  const target = sidebarStore.shelves.find((s) => s.shelf.id === currentId)?.shelf
  if (!target) return
  const removeSet = new Set(seriesIdsToRemove)
  const remaining = target.series_ids.filter((id) => !removeSet.has(id))
  await api.updateShelf(target.id, {
    name: target.name,
    description: target.description,
    series_ids: remaining,
  })
  await sidebarStore.refresh()
  uploadStore.notifyCatalogChanged()
}

async function handleSingleRemoveFromShelf(series: SeriesSummaryDto): Promise<void> {
  try {
    await handleRemoveSeriesFromCurrentShelf([series.id])
    snackbarStore.show(t('library.removedFromShelfToast'))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function handleBatchFavorite(): Promise<void> {
  const ids = Array.from(selectedIds.value)
  if (ids.length === 0 || batchBusy.value) return
  batchBusy.value = true
  try {
    await Promise.all(ids.map((id) => api.setFavorite(id, true)))
    snackbarStore.show(t('library.batchUpdatedToast', { count: ids.length }))
    uploadStore.notifyCatalogChanged()
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    batchBusy.value = false
  }
}

async function handleBatchRemoveFromShelf(): Promise<void> {
  const ids = Array.from(selectedIds.value)
  if (ids.length === 0 || !shelfId.value || batchBusy.value) return
  const ok = await dialogStore.confirm({
    title: t('library.removeFromGroup'),
    message: t('library.batchRemoveFromShelfConfirm', { count: ids.length }),
    danger: true,
  })
  if (!ok) return
  batchBusy.value = true
  try {
    await handleRemoveSeriesFromCurrentShelf(ids)
    selectedIds.value = new Set()
    snackbarStore.show(t('library.batchRemovedToast', { count: ids.length }))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    batchBusy.value = false
  }
}

async function handleBatchUnbind(): Promise<void> {
  const ids = Array.from(selectedIds.value)
  if (ids.length === 0 || batchBusy.value) return
  const ok = await dialogStore.confirm({
    title: globalT('pool.unbindConfirmTitle'),
    message: t('library.batchUnbindConfirm', { count: ids.length }),
    danger: true,
    confirmText: globalT('pool.unbindBtn'),
  })
  if (!ok) return
  batchBusy.value = true
  try {
    await Promise.all(ids.map((id) => api.unbindItem(id)))
    selectedIds.value = new Set()
    snackbarStore.show(t('library.batchRemovedToast', { count: ids.length }))
    await sidebarStore.refresh()
    uploadStore.notifyCatalogChanged()
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    batchBusy.value = false
  }
}

const {
  showPushAction,
  canPushMedia,
  pushMenuLabel,
  pushing: pushingSync,
  isPushing: isPushingSync,
  pushMedia: pushMediaToSync,
} = usePushMediaToSync()

async function handleBatchPushToSync(): Promise<void> {
  const ids = Array.from(selectedIds.value)
  if (ids.length === 0 || batchBusy.value || pushingSync.value) return
  await pushMediaToSync(
    ids.map((id) => ({ kind: 'comic_series' as const, id })),
    'comic:batch',
  )
}

function coverUrl(s: SeriesSummaryDto): string | null {
  return s.cover_url ? withAuthToken(s.cover_url) : null
}

function unreadCount(s: SeriesSummaryDto): number {
  return Math.max(0, s.chapter_count - s.completed_chapters)
}

function progressPercent(s: SeriesSummaryDto): number | null {
  if (s.chapter_count <= 0) return null
  if (s.completed_chapters > 0 && s.completed_chapters < s.chapter_count) {
    return Math.min(99, Math.max(2, Math.round((s.completed_chapters / s.chapter_count) * 100)))
  }
  if (s.continue_reading && s.continue_reading.total_pages > 0) {
    const pct = Math.round((s.continue_reading.current_page / s.continue_reading.total_pages) * 100)
    return pct > 0 ? Math.min(100, pct) : null
  }
  return null
}

function seriesDetailTo(s: SeriesSummaryDto) {
  return itemRoute({ scope: 'local', domain: 'comic', id: s.id })
}

function seriesPlayTo(s: SeriesSummaryDto) {
  if (!s.continue_reading) return null
  return playRoute(
    { scope: 'local', domain: 'comic', id: s.continue_reading.chapter_id },
    {
      position: s.continue_reading.current_page,
      duration: s.continue_reading.total_pages,
    },
  )
}

watch(activeView, (next) => {
  if (next !== 'items' && selectionMode.value) {
    exitManageMode()
  }
})
</script>

<template>
  <div
    class="px-4 pt-3 sm:px-6 sm:pt-3.5 lg:px-8"
    :class="selectionMode ? 'pb-28 sm:pb-24' : 'pb-5 sm:pb-6'"
  >
    <DomainLibraryTemplate
      domain="comic"
      :title="headerTitle"
      :count="headerCount"
      scope="local"
      :sync-scope-url="false"
      :show-scope-bar="false"
      :search-query="searchInput"
      :search-placeholder="globalT('common.searchComic')"
      show-search
      show-refresh
      :show-view-mode="false"
      :refreshing="manualRefreshing"
      :loading="templateLoading"
      skeleton-aspect="poster"
      :error="templateError"
      :empty="templateEmpty"
      :empty-title="templateEmptyTitle"
      :filter-sheet-open="filterSheetOpen"
      :filter-sheet-title="t('library.filterSheetTitle')"
      :active-filter-count="activeFilterCount"
      @update:search-query="searchInput = $event"
      @search-submit="handleSearchSubmit"
      @search-clear="handleSearchClear"
      @update:filter-sheet-open="filterSheetOpen = $event"
      @reset-filters="resetLocalFilters"
      @retry="refreshActiveView"
      @refresh="refreshActiveView"
    >
      <!-- Quick Exit Pill When in Batch Management Mode -->
      <template v-if="selectionMode" #toolbar-trailing>
        <Button size="xs" variant="secondary" class="h-7 rounded-full px-3 text-xs" @click="exitManageMode">
          <LuCheck class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{{ t('library.exitManageMode') }}</span>
        </Button>
      </template>

      <!-- Top-Right Overflow Menu Items (书架管理 / 分组管理 / 书架布局) -->
      <template #actions-menu-extra>
        <DropdownMenuItem @select="selectionMode ? exitManageMode() : enterManageMode()">
          <LuListChecks class="size-4 text-muted-foreground" aria-hidden="true" />
          <span>{{ selectionMode ? t('library.exitManageMode') : t('library.manageShelfMode') }}</span>
        </DropdownMenuItem>
        <DropdownMenuItem @select="openManageGroups">
          <LuFolder class="size-4 text-muted-foreground" aria-hidden="true" />
          <span>{{ t('library.manageGroups') }}</span>
        </DropdownMenuItem>
        <DropdownMenuItem v-if="isLocalItemsView" @select="layoutSheetOpen = true">
          <LuLayoutGrid class="size-4 text-muted-foreground" aria-hidden="true" />
          <span>{{ t('library.shelfLayout') }}</span>
        </DropdownMenuItem>
      </template>

      <template v-if="hasToolbarChips" #toolbar-chips>
        <Button
          v-if="activeView !== 'items'"
          size="xs"
          variant="default"
          class="h-7 shrink-0 rounded-md text-xs"
        >
          <span>{{ viewOptions.find((o) => o.value === activeView)?.label ?? activeView }}</span>
          <span
            role="button"
            tabindex="0"
            class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100"
            @click.stop="handleViewChange('items')"
          >×</span>
        </Button>
        <Button
          v-for="chip in activeFilterChips"
          :key="chip.key"
          size="xs"
          variant="default"
          class="h-7 shrink-0 rounded-md text-xs"
        >
          <span>{{ chip.label }}</span>
          <span
            role="button"
            tabindex="0"
            class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100"
            @click.stop="removeFilterChip(chip.key)"
          >×</span>
        </Button>
        <Button
          v-if="activeFilterChips.length > 0"
          variant="ghost"
          size="sm"
          class="shrink-0"
          @click="resetLocalFilters"
        >
          {{ t('series.clearFilters') }}
        </Button>
      </template>

      <!-- Single-Row Filter + Custom Shelf Group Strip -->
      <template v-if="isLocalItemsView" #subheader>
        <div
          class="no-scrollbar -mx-4 flex items-center gap-1.5 overflow-x-auto px-4 sm:mx-0 sm:px-0"
        >
          <button
            v-for="tab in quickFilterTabs"
            :key="tab.key"
            type="button"
            class="inline-flex h-7.5 shrink-0 cursor-pointer items-center rounded-full px-3 text-xs font-medium transition-colors"
            :class="
              isQuickTabActive(tab)
                ? 'bg-primary text-primary-foreground shadow-2xs'
                : 'bg-muted/70 text-muted-foreground hover:bg-muted hover:text-foreground'
            "
            @click="selectQuickTab(tab)"
          >
            {{ tab.label }}
          </button>

          <button
            type="button"
            class="inline-flex size-7.5 shrink-0 cursor-pointer items-center justify-center rounded-full bg-muted/60 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
            :title="t('library.manageGroups')"
            :aria-label="t('library.manageGroups')"
            @click="openManageGroups"
          >
            <LuPlus class="size-3.5" aria-hidden="true" />
          </button>
        </div>
      </template>

      <template #filter-sheet>
        <ComicCatalogFilterSheet
          :active-view="activeView"
          :view-options="viewOptions"
          :library-id="libraryId"
          :status-filter="statusFilter"
          :read-status-filter="readStatusFilter"
          :sort-by="sortBy"
          :sort-order="sortOrder"
          @patch-query="updateQuery"
          @change-view="handleViewChange"
        />
      </template>

      <template v-if="isLocalItemsView" #empty-actions>
        <Button
          v-if="activeFilterChips.length > 0 || shelfId || favoritesOnly"
          variant="secondary"
          @click="resetLocalFilters"
        >
          <LuX class="size-4 shrink-0" aria-hidden="true" />
          {{ t('series.clearFilters') }}
        </Button>
        <Button v-else variant="secondary" to="/comic/explore">
          <LuCompass class="size-4 shrink-0" aria-hidden="true" />
          {{ globalT('nav.explore') }}
        </Button>
      </template>

      <!-- Taxonomy Grid -->
      <div
        v-if="isTaxonomyView"
        class="grid grid-cols-2 gap-2.5 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5"
      >
        <button
          v-for="item in taxonomyItems"
          :key="item.name"
          type="button"
          class="flex cursor-pointer items-center justify-between gap-2 rounded-lg bg-card px-3.5 py-2.5 text-left ring-1 ring-border/45 transition-colors hover:bg-muted"
          @click="selectTaxonomyValue(item.name)"
        >
          <span class="flex min-w-0 items-center gap-2 text-sm font-medium text-foreground">
            <LuTag class="size-3.5 shrink-0 text-primary" aria-hidden="true" />
            <span class="truncate">{{ activeView === 'tags' ? `#${item.name}` : item.name }}</span>
          </span>
          <span
            class="shrink-0 rounded-full bg-muted px-2 py-0.5 text-[11px] font-medium tabular-nums text-muted-foreground"
          >
            {{ item.count }}
          </span>
        </button>
      </div>

      <!-- Aidoku High-Density List Mode -->
      <div
        v-else-if="viewMode === 'list'"
        class="divide-y divide-border/35 overflow-hidden rounded-xl bg-card ring-1 ring-border/45"
      >
        <div
          v-for="s in seriesList"
          :key="s.id"
          class="group relative flex items-center gap-3 px-2.5 py-2 transition-colors sm:px-3.5 sm:py-2.5"
          :class="[
            selectionMode ? 'cursor-pointer select-none' : '',
            selectionMode && isSelected(s.id) ? 'bg-primary/8' : 'hover:bg-muted/60',
          ]"
          @click="handleItemClick($event, s)"
        >
          <span
            v-if="selectionMode"
            class="flex size-5 shrink-0 items-center justify-center rounded-full border transition-colors"
            :class="
              isSelected(s.id)
                ? 'border-primary bg-primary text-primary-foreground'
                : 'border-muted-foreground/45 bg-background'
            "
            aria-hidden="true"
          >
            <LuCheck v-if="isSelected(s.id)" class="size-3.5 stroke-[2.5]" />
          </span>

          <RouterLink
            :to="seriesDetailTo(s)"
            class="relative h-16 w-11 shrink-0 overflow-hidden rounded-md bg-muted shadow-xs ring-1 ring-black/10"
            @click="handleItemClick($event, s)"
          >
            <MediaCoverImage
              :src="coverUrl(s)"
              :alt="s.title"
              aspect-class="h-full w-full"
              rounded="rounded-md"
              cover-style="plain"
              :fallback-icon="LuImage"
              fallback-icon-class="size-4 text-muted-foreground/50"
            />
          </RouterLink>

          <RouterLink
            :to="seriesDetailTo(s)"
            class="flex min-w-0 flex-1 flex-col gap-0.5 outline-none"
            @click="handleItemClick($event, s)"
          >
            <div class="flex items-center gap-1.5">
              <h3
                class="min-w-0 flex-1 truncate text-[13.5px] font-semibold leading-snug text-foreground group-hover:text-primary sm:text-sm"
              >
                {{ s.title }}
              </h3>
              <LuHeart
                v-if="s.is_favorite"
                class="size-3 shrink-0 fill-current text-rose-500"
                aria-hidden="true"
              />
              <span
                v-if="unreadCount(s) > 0"
                class="shrink-0 rounded-full bg-primary px-1.5 py-0.5 text-[10px] font-semibold leading-none tabular-nums text-primary-foreground"
              >
                {{ unreadCount(s) }}
              </span>
              <span
                v-else-if="s.chapter_count > 0"
                class="inline-flex size-4 shrink-0 items-center justify-center rounded-full bg-emerald-500/15 text-emerald-600 dark:text-emerald-400"
              >
                <LuCheck class="size-2.5" aria-hidden="true" />
              </span>
            </div>

            <p class="truncate text-[11.5px] text-muted-foreground">
              {{
                [
                  s.writers[0] || '',
                  s.chapter_count > 0 ? t('home.chaptersCount', { count: s.chapter_count }) : '',
                ]
                  .filter(Boolean)
                  .join(' · ')
              }}
            </p>

            <div v-if="s.continue_reading" class="mt-0.5 flex items-center gap-2">
              <span class="truncate text-[11px] text-primary">
                #{{ s.continue_reading.chapter_number }}
                {{ s.continue_reading.chapter_title ? `· ${s.continue_reading.chapter_title}` : '' }}
              </span>
              <div
                v-if="progressPercent(s) != null"
                class="h-1 w-14 shrink-0 overflow-hidden rounded-full bg-muted"
              >
                <div
                  class="h-full rounded-full bg-primary"
                  :style="{ width: `${progressPercent(s)}%` }"
                />
              </div>
            </div>
          </RouterLink>

          <div v-if="!selectionMode" class="flex shrink-0 items-center gap-1" @click.stop>
            <Button
              v-if="seriesPlayTo(s)"
              variant="ghost"
              size="icon-sm"
              class="size-7 text-primary"
              :to="seriesPlayTo(s)!"
              :title="t('home.continueReading')"
            >
              <LuPlay class="size-3.5 fill-current" aria-hidden="true" />
            </Button>
            <DropdownMenu>
              <DropdownMenuTrigger as-child>
                <Button variant="ghost" size="icon-sm" class="size-7 text-muted-foreground">
                  <LuMoreVertical class="size-3.5" aria-hidden="true" />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end" side="bottom">
                <DropdownMenuItem v-if="seriesPlayTo(s)" :to="seriesPlayTo(s)!">
                  <LuPlay class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span class="flex-1 truncate">{{ t('home.continueReading') }}</span>
                </DropdownMenuItem>
                <DropdownMenuItem :to="seriesDetailTo(s)">
                  <LuBookOpen class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span class="flex-1 truncate">{{ t('nav.allSeries') }}</span>
                </DropdownMenuItem>
                <DropdownMenuSeparator />
                <DropdownMenuItem @select="handleToggleFavorite(s)">
                  <LuHeart
                    class="size-4 shrink-0"
                    :class="s.is_favorite ? 'fill-current text-rose-500' : 'text-muted-foreground'"
                    aria-hidden="true"
                  />
                  <span class="flex-1 truncate">
                    {{ s.is_favorite ? t('library.removeFavorite') : t('library.addToFavorite') }}
                  </span>
                </DropdownMenuItem>
                <DropdownMenuItem @select="openAssignShelfForSeries(s)">
                  <LuFolderPlus class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span class="flex-1 truncate">{{ t('library.assignToGroup') }}</span>
                </DropdownMenuItem>
                <DropdownMenuItem v-if="shelfId" @select="handleSingleRemoveFromShelf(s)">
                  <LuFolderMinus class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span class="flex-1 truncate">{{ t('library.removeFromGroup') }}</span>
                </DropdownMenuItem>
                <DropdownMenuItem
                  v-if="showPushAction && s.chapter_count > 0"
                  :disabled="!canPushMedia || isPushingSync(`comic_series:${s.id}`)"
                  :title="!canPushMedia ? globalT('syncPush.adminOnlyHint') : undefined"
                  @select="pushMediaToSync([{ kind: 'comic_series', id: s.id }], `comic_series:${s.id}`)"
                >
                  <LuUploadCloud class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span class="flex-1 truncate">{{ isPushingSync(`comic_series:${s.id}`) ? globalT('syncPush.pushingBtn') : pushMenuLabel }}</span>
                </DropdownMenuItem>
                <DropdownMenuSeparator />
                <DropdownMenuItem variant="destructive" @select="handleUnbindLocalSeries(s)">
                  <LuX class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span class="flex-1 truncate">{{ globalT('pool.unbindBtn') }}</span>
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          </div>
        </div>
      </div>

      <!-- Aidoku Signature High-Density Overlay-Title Cover Grid -->
      <div v-else :class="gridContainerClass">
        <article
          v-for="s in seriesList"
          :key="s.id"
          class="group relative aspect-[2/3] overflow-hidden rounded-lg bg-muted shadow-xs transition-all duration-200 hover:shadow-md"
          :class="[
            selectionMode ? 'cursor-pointer select-none' : '',
            selectionMode && isSelected(s.id)
              ? 'ring-2 ring-primary ring-offset-1 ring-offset-background'
              : 'ring-1 ring-black/15',
          ]"
          @click="handleItemClick($event, s)"
        >
          <RouterLink
            :to="seriesDetailTo(s)"
            class="block h-full w-full outline-none"
            @click="handleItemClick($event, s)"
          >
            <MediaCoverImage
              :src="coverUrl(s)"
              :alt="s.title"
              aspect-class="aspect-[2/3]"
              rounded="rounded-lg"
              cover-style="plain"
              :fallback-icon="LuImage"
              class="transition-transform duration-300 group-hover:scale-[1.04]"
            >
              <!-- Aidoku Top-Left Unread Badge (hidden while selecting) -->
              <template v-if="!selectionMode">
                <span
                  v-if="unreadCount(s) > 0"
                  class="pointer-events-none absolute top-1.5 left-1.5 rounded-md bg-primary px-1.5 py-0.5 text-[10px] font-bold leading-none tabular-nums text-primary-foreground shadow-sm"
                >
                  {{ unreadCount(s) }}
                </span>
                <span
                  v-else-if="s.chapter_count > 0"
                  class="pointer-events-none absolute top-1.5 left-1.5 inline-flex size-4.5 items-center justify-center rounded-md bg-emerald-600/90 text-white shadow-sm"
                >
                  <LuCheck class="size-3" aria-hidden="true" />
                </span>
              </template>

              <div
                class="pointer-events-none absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/90 via-black/50 to-transparent px-2 pt-8 pb-2"
              >
                <p class="line-clamp-2 text-[11.5px] font-semibold leading-tight text-white drop-shadow-xs sm:text-[12.5px]">
                  {{ s.title }}
                </p>
              </div>

              <div
                v-if="progressPercent(s) != null"
                class="pointer-events-none absolute right-0 bottom-0 left-0 h-[3px] bg-black/40"
              >
                <div
                  class="h-full bg-primary"
                  :style="{ width: `${progressPercent(s)}%` }"
                />
              </div>
            </MediaCoverImage>
          </RouterLink>

          <!-- Batch Selection Checkmark -->
          <span
            v-if="selectionMode"
            class="pointer-events-none absolute top-1.5 left-1.5 flex size-5 items-center justify-center rounded-full border shadow-sm transition-colors"
            :class="
              isSelected(s.id)
                ? 'border-primary bg-primary text-primary-foreground'
                : 'border-white/85 bg-black/45 text-transparent backdrop-blur-xs'
            "
          >
            <LuCheck class="size-3.5 stroke-[2.5]" />
          </span>

          <!-- Subtle Top-Right Action Trigger -->
          <div
            v-if="!selectionMode"
            class="absolute top-1 right-1 opacity-90 sm:opacity-0 sm:transition-opacity sm:group-hover:opacity-100"
            @click.stop
          >
            <DropdownMenu>
              <DropdownMenuTrigger as-child>
                <button
                  type="button"
                  class="inline-flex size-6 cursor-pointer items-center justify-center rounded-full bg-black/55 text-white backdrop-blur-xs transition-colors hover:bg-black/80"
                >
                  <LuMoreVertical class="size-3.5" aria-hidden="true" />
                </button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end" side="bottom">
                <DropdownMenuItem v-if="seriesPlayTo(s)" :to="seriesPlayTo(s)!">
                  <LuPlay class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span class="flex-1 truncate">{{ t('home.continueReading') }}</span>
                </DropdownMenuItem>
                <DropdownMenuItem @select="handleToggleFavorite(s)">
                  <LuHeart
                    class="size-4 shrink-0"
                    :class="s.is_favorite ? 'fill-current text-rose-500' : 'text-muted-foreground'"
                    aria-hidden="true"
                  />
                  <span class="flex-1 truncate">
                    {{ s.is_favorite ? t('library.removeFavorite') : t('library.addToFavorite') }}
                  </span>
                </DropdownMenuItem>
                <DropdownMenuItem @select="openAssignShelfForSeries(s)">
                  <LuFolderPlus class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span class="flex-1 truncate">{{ t('library.assignToGroup') }}</span>
                </DropdownMenuItem>
                <DropdownMenuItem v-if="shelfId" @select="handleSingleRemoveFromShelf(s)">
                  <LuFolderMinus class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span class="flex-1 truncate">{{ t('library.removeFromGroup') }}</span>
                </DropdownMenuItem>
                <DropdownMenuItem
                  v-if="showPushAction && s.chapter_count > 0"
                  :disabled="!canPushMedia || isPushingSync(`comic_series:${s.id}`)"
                  :title="!canPushMedia ? globalT('syncPush.adminOnlyHint') : undefined"
                  @select="pushMediaToSync([{ kind: 'comic_series', id: s.id }], `comic_series:${s.id}`)"
                >
                  <LuUploadCloud class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span class="flex-1 truncate">{{ isPushingSync(`comic_series:${s.id}`) ? globalT('syncPush.pushingBtn') : pushMenuLabel }}</span>
                </DropdownMenuItem>
                <DropdownMenuSeparator />
                <DropdownMenuItem variant="destructive" @select="handleUnbindLocalSeries(s)">
                  <LuX class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span class="flex-1 truncate">{{ globalT('pool.unbindBtn') }}</span>
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          </div>
        </article>
      </div>
    </DomainLibraryTemplate>

    <!-- Floating Bottom Batch Management Bar -->
    <Transition
      enter-active-class="transition duration-150 ease-out"
      enter-from-class="translate-y-4 opacity-0"
      enter-to-class="translate-y-0 opacity-100"
      leave-active-class="transition duration-120 ease-in"
      leave-from-class="translate-y-0 opacity-100"
      leave-to-class="translate-y-4 opacity-0"
    >
      <div
        v-if="selectionMode && isLocalItemsView"
        class="fixed inset-x-3 bottom-[calc(var(--md-snackbar-bottom,4.75rem)+var(--safe-area-bottom))] z-40 mx-auto max-w-2xl rounded-2xl border border-border/70 bg-card/95 px-3 py-2.5 shadow-xl backdrop-blur-md"
      >
        <div class="flex items-center justify-between gap-2 pb-2">
          <span class="text-xs font-semibold tabular-nums text-foreground">
            {{ t('library.selectedCount', { count: selectedCount }) }}
          </span>
          <div class="flex items-center gap-1">
            <Button size="xs" variant="ghost" class="h-7 px-2 text-xs" @click="selectAllVisible">
              {{ t('library.selectAll') }}
            </Button>
            <Button size="xs" variant="ghost" class="h-7 px-2 text-xs" @click="invertVisibleSelection">
              {{ t('library.invertSelection') }}
            </Button>
            <Button size="xs" variant="secondary" class="h-7 px-2.5 text-xs" @click="exitManageMode">
              {{ t('library.exitManageMode') }}
            </Button>
          </div>
        </div>

        <div class="no-scrollbar flex items-center gap-1.5 overflow-x-auto border-t border-border/45 pt-2">
          <Button
            size="xs"
            variant="secondary"
            class="h-8 shrink-0 rounded-lg px-2.5 text-xs"
            :disabled="selectedCount === 0 || batchBusy"
            @click="openAssignShelfForSelected"
          >
            <LuFolderPlus class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{{ t('library.assignToGroup') }}</span>
          </Button>
          <Button
            size="xs"
            variant="secondary"
            class="h-8 shrink-0 rounded-lg px-2.5 text-xs"
            :disabled="selectedCount === 0 || batchBusy"
            @click="handleBatchFavorite"
          >
            <LuHeart class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{{ t('library.batchFavorite') }}</span>
          </Button>
          <Button
            v-if="shelfId"
            size="xs"
            variant="secondary"
            class="h-8 shrink-0 rounded-lg px-2.5 text-xs"
            :disabled="selectedCount === 0 || batchBusy"
            @click="handleBatchRemoveFromShelf"
          >
            <LuFolderMinus class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{{ t('library.removeFromGroup') }}</span>
          </Button>
          <Button
            v-if="showPushAction"
            size="xs"
            variant="secondary"
            class="h-8 shrink-0 rounded-lg px-2.5 text-xs"
            :disabled="selectedCount === 0 || batchBusy || pushingSync || !canPushMedia"
            :title="!canPushMedia ? globalT('syncPush.adminOnlyHint') : undefined"
            @click="handleBatchPushToSync"
          >
            <LuUploadCloud class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{{ pushingSync ? globalT('syncPush.pushingBtn') : globalT('syncPush.actionBtn') }}</span>
          </Button>
          <Button
            size="xs"
            variant="destructive"
            class="ml-auto h-8 shrink-0 rounded-lg px-2.5 text-xs"
            :disabled="selectedCount === 0 || batchBusy"
            @click="handleBatchUnbind"
          >
            <LuX class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{{ t('library.batchRemoveShelf') }}</span>
          </Button>
        </div>
      </div>
    </Transition>

    <!-- Comic Group Management & Assign Sheet -->
    <ComicShelvesSheet
      v-model:open="shelvesSheetOpen"
      :mode="shelvesSheetMode"
      :series-ids="shelvesAssignSeriesIds"
      :subtitle="shelvesAssignSubtitle"
      @select-shelf="handleSelectShelfFromSheet"
      @deleted-shelf="handleDeletedShelf"
      @mutated="uploadStore.notifyCatalogChanged()"
    />

    <!-- Comic Layout Sheet -->
    <ComicShelfLayoutSheet
      v-model:open="layoutSheetOpen"
      :view-mode="viewMode"
      :grid-cols="gridCols"
      :sort-by="sortBy"
      :sort-order="sortOrder"
      @update:view-mode="viewMode = $event"
      @update:grid-cols="updateGridCols"
      @patch-query="updateQuery"
    />
  </div>
</template>
