<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { RouterLink, useRoute } from 'vue-router'
import {
  LuCheck,
  LuCompass,
  LuFilm,
  LuFolder,
  LuHeart,
  LuLayoutGrid,
  LuListChecks,
  LuMoreVertical,
  LuPencil,
  LuPlay,
  LuPlus,
  LuSparkles,
  LuStar,
  LuTag,
  LuTv,
  LuUploadCloud,
  LuX,
} from 'vue-icons-plus/lu'
import { DomainLibraryTemplate } from '@/components/domain'
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  MediaCoverImage,
} from '@/components/ui'
import { getSwr, setSwr } from '@/composables/useSwrCache'
import { usePushMediaToSync } from '@/composables/usePushMediaToSync'
import { api, buildPosterUrl } from '@/domains/video/api'
import VideoMetadataModal from '@/domains/video/components/VideoMetadataModal.vue'
import VideoCatalogFilterSheet from '@/domains/video/components/catalog/VideoCatalogFilterSheet.vue'
import VideoShelfLayoutSheet, {
  type VideoGridCols,
  type VideoLayoutMode,
} from '@/domains/video/components/catalog/VideoShelfLayoutSheet.vue'
import VideoShelvesSheet from '@/domains/video/components/catalog/VideoShelvesSheet.vue'
import { useVideoLibraryCatalog } from '@/domains/video/composables/useVideoLibraryCatalog'
import { useVideoI18n as useI18n } from '@/domains/video/i18n'
import { useVideoStore } from '@/domains/video/store'
import type { ShowSummaryDto, VideoSortBy, VideoSummaryDto } from '@/domains/video/types'
import { itemRoute, playRoute } from '@/sources'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'

const LAYOUT_STORAGE_KEY = 'xmedia:video:layout-mode'
const GRID_COLS_STORAGE_KEY = 'xmedia:video:grid-cols'

function loadLayoutMode(): VideoLayoutMode {
  try {
    const raw = window.localStorage.getItem(LAYOUT_STORAGE_KEY)
    if (raw === 'grid') return 'grid'
  } catch {
    // ignore
  }
  return 'list'
}

function loadGridCols(): VideoGridCols {
  try {
    const raw = window.localStorage.getItem(GRID_COLS_STORAGE_KEY)
    if (raw === '3') return 3
    if (raw === '4') return 4
    if (raw === '5') return 5
  } catch {
    // ignore
  }
  return 'auto'
}

function formatSecs(totalSecs: number): string {
  const s = Math.max(0, Math.floor(totalSecs))
  const h = Math.floor(s / 3600)
  const m = Math.floor((s % 3600) / 60)
  const sec = s % 60
  if (h > 0) {
    return `${h}:${String(m).padStart(2, '0')}:${String(sec).padStart(2, '0')}`
  }
  return `${m}:${String(sec).padStart(2, '0')}`
}

type VideoStatusTab = 'watching' | 'all' | 'unwatched' | 'completed' | 'favorites' | `shelf:${string}`

type AnimekoEntry =
  | {
      key: string
      kind: 'show'
      id: string
      show: ShowSummaryDto
      continueEp: VideoSummaryDto | null
    }
  | {
      key: string
      kind: 'video'
      id: string
      video: VideoSummaryDto
    }

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const route = useRoute()
const videoStore = useVideoStore()
const dialogStore = useDialogStore()
const snackbarStore = useSnackbarStore()

const {
  filterSheetOpen,
  editingVideo,
  videos,
  shows,
  catalogEntries,
  manualRefreshing,
  activeView,
  selectedLibrary,
  selectedGenre,
  selectedTag,
  kindFilter,
  sortKey,
  searchInput,
  viewChipOptions,
  sortOptions,
  activeLibraryName,
  filteredGenres,
  filteredTags,
  activeFilterCount,
  showVideoSort,
  pageTitle,
  templateLoading,
  templateError,
  updateLibraryQuery,
  handleViewChange,
  handleSortChange,
  handleSearchUpdate,
  handleSearchSubmit,
  handleSearchClear,
  handleResetFilters,
  fetchActiveData,
  handleRefresh,
} = useVideoLibraryCatalog({
  submitOnlineKeyword: () => {},
  clearOnlineKeyword: () => {},
  refreshOnlineSearch: async () => {},
})

const sortBy = computed<VideoSortBy>(() => {
  const raw = sortKey.value.split(':')[0]
  if (raw === 'title' || raw === 'year' || raw === 'duration') return raw
  return 'created_at'
})

const sortOrder = computed<'asc' | 'desc'>(() =>
  sortKey.value.endsWith(':asc') ? 'asc' : 'desc',
)

function handleMetadataSaved(): void {
  editingVideo.value = null
  videoStore.bumpCatalogVersion()
  void fetchActiveData()
}

// Continue-watching episode map (SWR cached for zero flicker)
const continueList = ref<VideoSummaryDto[]>(getSwr<VideoSummaryDto[]>('video:home:continue') ?? [])
const shelfVideos = ref<VideoSummaryDto[]>([])
const shelfLoading = ref(false)

async function fetchContinueOverview(): Promise<void> {
  try {
    const home = await api.homeOverview()
    continueList.value = home.continue_watching
    setSwr('video:home:continue', home.continue_watching)
  } catch {
    // non-fatal
  }
}

const continueByShowId = computed<Map<string, VideoSummaryDto>>(() => {
  const map = new Map<string, VideoSummaryDto>()
  for (const v of continueList.value) {
    if (v.show_id && !map.has(v.show_id)) {
      map.set(v.show_id, v)
    }
  }
  return map
})

// Animeko status tab (defaults to 'watching' = 正在看还没看完的!)
const activeStatusTab = computed<VideoStatusTab>(() => {
  const rawShelf = typeof route.query.shelf === 'string' ? route.query.shelf.trim() : ''
  if (rawShelf) return `shelf:${rawShelf}`
  const rawStatus = typeof route.query.status === 'string' ? route.query.status.trim() : ''
  if (
    rawStatus === 'all' ||
    rawStatus === 'watching' ||
    rawStatus === 'unwatched' ||
    rawStatus === 'completed' ||
    rawStatus === 'favorites'
  ) {
    return rawStatus
  }
  // If user applied explicit filters (genre/tag/library/search), show all matching items
  if (selectedLibrary.value || selectedGenre.value || selectedTag.value || searchInput.value.trim()) {
    return 'all'
  }
  return 'watching'
})

const activeShelfId = computed(() =>
  activeStatusTab.value.startsWith('shelf:') ? activeStatusTab.value.slice('shelf:'.length) : '',
)

async function loadShelfVideos(id: string): Promise<void> {
  if (!id) {
    shelfVideos.value = []
    return
  }
  const cacheKey = `video:shelf:${id}`
  const cached = getSwr<VideoSummaryDto[]>(cacheKey)
  if (cached) {
    shelfVideos.value = cached
    shelfLoading.value = false
  } else {
    shelfLoading.value = true
  }
  try {
    const detail = await api.getShelf(id)
    shelfVideos.value = detail.videos
    setSwr(cacheKey, detail.videos)
  } catch {
    // keep cached or empty
  } finally {
    shelfLoading.value = false
  }
}

watch(
  activeShelfId,
  (id) => {
    if (id) void loadShelfVideos(id)
  },
  { immediate: true },
)

watch(
  () => videoStore.catalogVersion,
  () => {
    void fetchContinueOverview()
    if (activeShelfId.value) void loadShelfVideos(activeShelfId.value)
  },
  { immediate: true },
)

const statusTabs = computed<Array<{ key: VideoStatusTab; label: string }>>(() => [
  { key: 'watching', label: t('catalog.tabWatching') },
  { key: 'all', label: t('nav.all') },
  { key: 'unwatched', label: t('catalog.tabUnwatched') },
  { key: 'completed', label: t('catalog.tabCompleted') },
  { key: 'favorites', label: t('nav.favorites') },
  ...videoStore.shelves.map((sh) => ({
    key: `shelf:${sh.id}` as VideoStatusTab,
    label: sh.name,
  })),
])

function selectStatusTab(key: VideoStatusTab): void {
  if (selectionMode.value) selectedIds.value = new Set()
  if (key.startsWith('shelf:')) {
    updateLibraryQuery({ shelf: key.slice('shelf:'.length), status: null, view: null })
  } else {
    updateLibraryQuery({ status: key === 'watching' ? null : key, shelf: null, view: null })
  }
}

// Unified Animeko entries filtered by active status tab
const isShowWatching = (show: ShowSummaryDto): boolean => {
  if (show.episode_count > 0 && show.watched_episode_count >= show.episode_count) return false
  return show.watched_episode_count > 0 || continueByShowId.value.has(show.id)
}

const isVideoWatching = (video: VideoSummaryDto): boolean =>
  Boolean(video.progress && video.progress.position_secs > 0 && !video.progress.completed)

const allRawEntries = computed<AnimekoEntry[]>(() => {
  if (activeShelfId.value) {
    return shelfVideos.value.map((video) => ({
      key: `video:${video.id}`,
      kind: 'video' as const,
      id: video.id,
      video,
    }))
  }
  if (activeView.value === 'shows') {
    return shows.value.map((show) => ({
      key: `show:${show.id}`,
      kind: 'show' as const,
      id: show.id,
      show,
      continueEp: continueByShowId.value.get(show.id) ?? null,
    }))
  }
  if (activeView.value === 'movies' || activeView.value === 'episodes') {
    return videos.value.map((video) => ({
      key: `video:${video.id}`,
      kind: 'video' as const,
      id: video.id,
      video,
    }))
  }
  return catalogEntries.value.map((entry) =>
    entry.kind === 'show'
      ? {
          key: entry.key,
          kind: 'show' as const,
          id: entry.show.id,
          show: entry.show,
          continueEp: continueByShowId.value.get(entry.show.id) ?? null,
        }
      : {
          key: entry.key,
          kind: 'video' as const,
          id: entry.video.id,
          video: entry.video,
        },
  )
})

const filteredEntries = computed<AnimekoEntry[]>(() => {
  const tab = activeStatusTab.value
  if (tab === 'all' || tab.startsWith('shelf:')) return allRawEntries.value
  return allRawEntries.value.filter((entry) => {
    if (tab === 'watching') {
      return entry.kind === 'show' ? isShowWatching(entry.show) : isVideoWatching(entry.video)
    }
    if (tab === 'completed') {
      return entry.kind === 'show'
        ? entry.show.episode_count > 0 && entry.show.watched_episode_count >= entry.show.episode_count
        : Boolean(entry.video.progress?.completed)
    }
    if (tab === 'unwatched') {
      return entry.kind === 'show'
        ? entry.show.watched_episode_count === 0 && !entry.continueEp
        : !entry.video.progress || entry.video.progress.position_secs <= 0
    }
    if (tab === 'favorites') {
      return entry.kind === 'show' ? entry.show.is_favorite : entry.video.is_favorite
    }
    return true
  })
})

const isItemsBrowseView = computed(
  () => activeView.value !== 'genres' && activeView.value !== 'tags',
)

const displayCount = computed<number | null>(() => {
  if (activeView.value === 'genres') return filteredGenres.value.length
  if (activeView.value === 'tags') return filteredTags.value.length
  return filteredEntries.value.length
})

const displayLoading = computed(() =>
  activeShelfId.value ? shelfLoading.value : templateLoading.value,
)

const displayEmpty = computed(() => {
  if (displayLoading.value || templateError.value) return false
  if (activeView.value === 'genres') return filteredGenres.value.length === 0
  if (activeView.value === 'tags') return filteredTags.value.length === 0
  return filteredEntries.value.length === 0
})

const displayEmptyTitle = computed(() => {
  if (activeStatusTab.value === 'watching') return t('catalog.emptyWatchingTitle')
  if (activeView.value === 'genres' || activeView.value === 'tags') return t('common.noResults')
  return t('home.emptyLibraryTitle')
})

const displayEmptyDesc = computed(() => {
  if (activeStatusTab.value === 'watching') return t('catalog.emptyWatchingDesc')
  return ''
})

// Layout & Grid Columns
const layoutMode = ref<VideoLayoutMode>(loadLayoutMode())
const gridCols = ref<VideoGridCols>(loadGridCols())
const layoutSheetOpen = ref(false)
const shelvesSheetOpen = ref(false)

function updateLayoutMode(next: VideoLayoutMode): void {
  layoutMode.value = next
  try {
    window.localStorage.setItem(LAYOUT_STORAGE_KEY, next)
  } catch {
    // ignore
  }
}

function updateGridCols(next: VideoGridCols): void {
  gridCols.value = next
  try {
    window.localStorage.setItem(GRID_COLS_STORAGE_KEY, String(next))
  } catch {
    // ignore
  }
}

const posterGridClass = computed(() => {
  switch (gridCols.value) {
    case 3:
      return 'grid grid-cols-3 gap-2.5 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6'
    case 4:
      return 'grid grid-cols-4 gap-1.5 sm:grid-cols-5 sm:gap-2 md:grid-cols-6 lg:grid-cols-7'
    case 5:
      return 'grid grid-cols-5 gap-1.5 sm:grid-cols-6 sm:gap-2 md:grid-cols-7 lg:grid-cols-8'
    default:
      return 'grid grid-cols-3 gap-2 sm:grid-cols-4 sm:gap-2.5 md:grid-cols-5 lg:grid-cols-6 xl:grid-cols-7'
  }
})

// Batch Selection Mode
const selectionMode = ref(false)
const selectedIds = ref<Set<string>>(new Set())
const batchBusy = ref(false)

const selectedCount = computed(() => selectedIds.value.size)

function isSelected(key: string): boolean {
  return selectedIds.value.has(key)
}

function enterManageMode(): void {
  if (!isItemsBrowseView.value) handleViewChange('items')
  selectionMode.value = true
  selectedIds.value = new Set()
}

function exitManageMode(): void {
  selectionMode.value = false
  selectedIds.value = new Set()
}

function toggleSelect(key: string): void {
  const next = new Set(selectedIds.value)
  if (next.has(key)) next.delete(key)
  else next.add(key)
  selectedIds.value = next
}

function selectAllVisible(): void {
  const next = new Set(selectedIds.value)
  for (const e of filteredEntries.value) next.add(e.key)
  selectedIds.value = next
}

function invertVisibleSelection(): void {
  const next = new Set(selectedIds.value)
  for (const e of filteredEntries.value) {
    if (next.has(e.key)) next.delete(e.key)
    else next.add(e.key)
  }
  selectedIds.value = next
}

function handleEntryClick(event: MouseEvent, entry: AnimekoEntry): void {
  if (!selectionMode.value) return
  event.preventDefault()
  event.stopPropagation()
  toggleSelect(entry.key)
}

function entryTitle(entry: AnimekoEntry): string {
  return entry.kind === 'show' ? entry.show.title : entry.video.title
}

function entryPoster(entry: AnimekoEntry): string | null {
  const key = entry.kind === 'show' ? entry.show.poster_key : entry.video.poster_key
  return buildPosterUrl(key, 360)
}

function entryRating(entry: AnimekoEntry): string | null {
  const r = entry.kind === 'show' ? entry.show.rating : entry.video.rating
  return typeof r === 'number' && r > 0 ? r.toFixed(1) : null
}

function entryMeta(entry: AnimekoEntry): string {
  if (entry.kind === 'show') {
    const s = entry.show
    return [s.year, s.studio, ...s.genres.slice(0, 2)].filter(Boolean).join(' · ')
  }
  const v = entry.video
  return [v.year, v.resolution, v.studio, ...v.genres.slice(0, 2)].filter(Boolean).join(' · ')
}

function entryProgressPct(entry: AnimekoEntry): number {
  if (entry.kind === 'show') {
    const s = entry.show
    if (s.episode_count <= 0) return 0
    return Math.min(100, Math.max(0, Math.round((s.watched_episode_count / s.episode_count) * 100)))
  }
  const p = entry.video.progress
  if (!p || p.duration_secs <= 0) return 0
  return Math.min(100, Math.max(0, Math.round((p.position_secs / p.duration_secs) * 100)))
}

function entryProgressText(entry: AnimekoEntry): string {
  if (entry.kind === 'show') {
    const s = entry.show
    if (s.episode_count > 0) {
      return t('common.watchedProgress', {
        watched: s.watched_episode_count,
        total: s.episode_count,
      })
    }
    return t('common.episodesCount', { count: s.episode_count })
  }
  const v = entry.video
  if (v.progress && v.progress.duration_secs > 0) {
    return `${formatSecs(v.progress.position_secs)} / ${formatSecs(v.progress.duration_secs)}`
  }
  return v.duration_secs > 0 ? formatSecs(v.duration_secs) : ''
}

function entryDetailTo(entry: AnimekoEntry) {
  if (entry.kind === 'show') {
    return itemRoute({ scope: 'local', domain: 'video', id: entry.show.id })
  }
  return playRoute({ scope: 'local', domain: 'video', id: entry.video.id })
}

function entryPlayTo(entry: AnimekoEntry) {
  if (entry.kind === 'show') {
    if (entry.continueEp) {
      return playRoute(
        { scope: 'local', domain: 'video', id: entry.continueEp.id },
        {
          position: entry.continueEp.progress?.position_secs ?? 0,
          duration: entry.continueEp.progress?.duration_secs ?? entry.continueEp.duration_secs,
        },
      )
    }
    return itemRoute({ scope: 'local', domain: 'video', id: entry.show.id })
  }
  return playRoute(
    { scope: 'local', domain: 'video', id: entry.video.id },
    {
      position: entry.video.progress?.position_secs ?? 0,
      duration: entry.video.progress?.duration_secs ?? entry.video.duration_secs,
    },
  )
}

function entryPlayLabel(entry: AnimekoEntry): string {
  if (entry.kind === 'show') {
    if (entry.continueEp?.episode_number != null) {
      return t('catalog.continueEpBtn', { ep: entry.continueEp.episode_number })
    }
    return entry.show.watched_episode_count > 0 ? t('common.resume') : t('catalog.startWatchBtn')
  }
  return entry.video.progress && entry.video.progress.position_secs > 0
    ? t('common.resume')
    : t('catalog.startWatchBtn')
}

function entryIsFavorite(entry: AnimekoEntry): boolean {
  return entry.kind === 'show' ? entry.show.is_favorite : entry.video.is_favorite
}

async function handleToggleFavorite(entry: AnimekoEntry): Promise<void> {
  const next = !entryIsFavorite(entry)
  try {
    await api.setFavorite(entry.kind, entry.id, next)
    videoStore.bumpCatalogVersion()
    await fetchActiveData()
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function handleUnbindEntry(entry: AnimekoEntry): Promise<void> {
  const ok = await dialogStore.confirm({
    title: globalT('pool.unbindConfirmTitle'),
    message: globalT('pool.unbindConfirmMessage', { title: entryTitle(entry) }),
    danger: true,
    confirmText: globalT('pool.unbindBtn'),
  })
  if (!ok) return
  try {
    await api.unbindItem(entry.id)
    snackbarStore.show(globalT('pool.unboundToast'))
    videoStore.bumpCatalogVersion()
    await fetchActiveData()
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function handleBatchFavorite(): Promise<void> {
  const selected = filteredEntries.value.filter((e) => selectedIds.value.has(e.key))
  if (selected.length === 0 || batchBusy.value) return
  batchBusy.value = true
  try {
    await Promise.all(selected.map((e) => api.setFavorite(e.kind, e.id, true)))
    snackbarStore.show(t('catalog.batchUpdatedToast', { count: selected.length }))
    videoStore.bumpCatalogVersion()
    await fetchActiveData()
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
  const selected = filteredEntries.value.filter((e) => selectedIds.value.has(e.key))
  if (selected.length === 0 || batchBusy.value) return
  const ok = await dialogStore.confirm({
    title: globalT('pool.unbindConfirmTitle'),
    message: t('catalog.batchUnbindConfirm', { count: selected.length }),
    danger: true,
    confirmText: globalT('pool.unbindBtn'),
  })
  if (!ok) return
  batchBusy.value = true
  try {
    await Promise.all(selected.map((e) => api.unbindItem(e.id)))
    selectedIds.value = new Set()
    snackbarStore.show(t('catalog.batchRemovedToast', { count: selected.length }))
    videoStore.bumpCatalogVersion()
    await fetchActiveData()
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

function entryToPushTarget(entry: AnimekoEntry) {
  return entry.kind === 'show'
    ? ({ kind: 'video_show' as const, id: entry.show.id })
    : ({ kind: 'video' as const, id: entry.video.id })
}

async function handleBatchPushToSync(): Promise<void> {
  const selected = filteredEntries.value.filter((e) => selectedIds.value.has(e.key))
  if (selected.length === 0 || batchBusy.value || pushingSync.value) return
  await pushMediaToSync(selected.map(entryToPushTarget), 'video:batch')
}

async function handleFullRefresh(): Promise<void> {
  await Promise.allSettled([
    handleRefresh(),
    fetchContinueOverview(),
    activeShelfId.value ? loadShelfVideos(activeShelfId.value) : Promise.resolve(),
  ])
}

const hasToolbarChips = computed(
  () =>
    activeView.value !== 'items' ||
    Boolean(activeLibraryName.value) ||
    Boolean(selectedGenre.value) ||
    Boolean(selectedTag.value),
)
</script>

<template>
  <div
    class="px-4 pt-3 sm:px-6 sm:pt-3.5 lg:px-8"
    :class="selectionMode ? 'pb-28 sm:pb-24' : 'pb-5 sm:pb-6'"
  >
    <DomainLibraryTemplate
      domain="video"
      :title="pageTitle"
      :count="displayCount"
      scope="local"
      :sync-scope-url="false"
      :show-scope-bar="false"
      :search-query="searchInput"
      :search-placeholder="globalT('common.searchVideo')"
      show-search
      show-refresh
      :show-view-mode="false"
      :refreshing="manualRefreshing"
      :loading="displayLoading"
      skeleton-aspect="poster"
      :error="templateError"
      :empty="displayEmpty"
      :empty-title="displayEmptyTitle"
      :empty-description="displayEmptyDesc"
      v-model:filter-sheet-open="filterSheetOpen"
      :active-filter-count="activeFilterCount"
      @update:search-query="handleSearchUpdate"
      @search-submit="handleSearchSubmit"
      @search-clear="handleSearchClear"
      @reset-filters="handleResetFilters"
      @retry="handleFullRefresh"
      @refresh="handleFullRefresh"
    >
      <template v-if="selectionMode" #toolbar-trailing>
        <Button size="xs" variant="secondary" class="h-7 rounded-full px-3 text-xs" @click="exitManageMode">
          <LuCheck class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{{ t('catalog.exitManageMode') }}</span>
        </Button>
      </template>

      <template #actions-menu-extra>
        <DropdownMenuItem @select="selectionMode ? exitManageMode() : enterManageMode()">
          <LuListChecks class="size-4 text-muted-foreground" aria-hidden="true" />
          <span>{{ selectionMode ? t('catalog.exitManageMode') : t('catalog.manageShelfMode') }}</span>
        </DropdownMenuItem>
        <DropdownMenuItem @select="shelvesSheetOpen = true">
          <LuFolder class="size-4 text-muted-foreground" aria-hidden="true" />
          <span>{{ t('catalog.manageGroups') }}</span>
        </DropdownMenuItem>
        <DropdownMenuItem v-if="isItemsBrowseView" @select="layoutSheetOpen = true">
          <LuLayoutGrid class="size-4 text-muted-foreground" aria-hidden="true" />
          <span>{{ t('catalog.shelfLayout') }}</span>
        </DropdownMenuItem>
      </template>

      <template v-if="hasToolbarChips" #toolbar-chips>
        <Button
          v-if="activeView !== 'items'"
          size="xs"
          variant="outline"
          class="h-7 shrink-0 rounded-md text-xs"
        >
          <span>{{ viewChipOptions.find((o) => o.value === activeView)?.label ?? activeView }}</span>
          <span
            role="button"
            tabindex="0"
            class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100"
            @click.stop="handleViewChange('items')"
          >×</span>
        </Button>
        <Button
          v-if="activeLibraryName"
          size="xs"
          variant="outline"
          class="h-7 shrink-0 rounded-md text-xs"
        >
          <span>{{ activeLibraryName }}</span>
          <span
            role="button"
            tabindex="0"
            class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100"
            @click.stop="updateLibraryQuery({ library: null })"
          >×</span>
        </Button>
        <Button
          v-if="selectedGenre"
          size="xs"
          variant="outline"
          class="h-7 shrink-0 rounded-md text-xs"
        >
          <span>{{ selectedGenre }}</span>
          <span
            role="button"
            tabindex="0"
            class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100"
            @click.stop="updateLibraryQuery({ genre: null })"
          >×</span>
        </Button>
        <Button
          v-if="selectedTag"
          size="xs"
          variant="outline"
          class="h-7 shrink-0 rounded-md text-xs"
        >
          <span>{{ `#${selectedTag}` }}</span>
          <span
            role="button"
            tabindex="0"
            class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100"
            @click.stop="updateLibraryQuery({ tag: null })"
          >×</span>
        </Button>
      </template>

      <!-- Animeko Single-Row Watch Status + Custom Watchlists Strip -->
      <template v-if="isItemsBrowseView" #subheader>
        <div
          class="no-scrollbar -mx-4 flex items-center gap-1.5 overflow-x-auto px-4 sm:mx-0 sm:px-0"
        >
          <button
            v-for="tab in statusTabs"
            :key="tab.key"
            type="button"
            class="inline-flex h-7.5 shrink-0 cursor-pointer items-center rounded-full px-3 text-xs font-medium transition-colors"
            :class="
              activeStatusTab === tab.key
                ? 'bg-primary text-primary-foreground shadow-2xs'
                : 'bg-muted/70 text-muted-foreground hover:bg-muted hover:text-foreground'
            "
            @click="selectStatusTab(tab.key)"
          >
            {{ tab.label }}
          </button>
          <button
            type="button"
            class="inline-flex size-7.5 shrink-0 cursor-pointer items-center justify-center rounded-full bg-muted/60 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
            :title="t('catalog.manageGroups')"
            :aria-label="t('catalog.manageGroups')"
            @click="shelvesSheetOpen = true"
          >
            <LuPlus class="size-3.5" aria-hidden="true" />
          </button>
        </div>
      </template>

      <template #filter-sheet>
        <VideoCatalogFilterSheet
          :active-view="activeView"
          :view-options="viewChipOptions"
          :show-video-sort="showVideoSort"
          :selected-library="selectedLibrary"
          :selected-genre="selectedGenre"
          :selected-tag="selectedTag"
          :kind-filter="kindFilter"
          :sort-key="sortKey"
          :sort-options="sortOptions"
          @patch-query="updateLibraryQuery"
          @sort-change="handleSortChange"
          @change-view="handleViewChange"
        />
      </template>

      <template v-if="isItemsBrowseView" #empty-actions>
        <Button
          v-if="activeStatusTab === 'watching'"
          variant="default"
          @click="selectStatusTab('all')"
        >
          <span>{{ t('catalog.viewAllBtn') }}</span>
        </Button>
        <Button
          v-else-if="activeFilterCount > 0 || activeStatusTab !== 'all'"
          variant="secondary"
          @click="selectStatusTab('all')"
        >
          <span>{{ t('catalog.viewAllBtn') }}</span>
        </Button>
        <Button variant="secondary" to="/video/explore">
          <LuCompass class="size-4 shrink-0" aria-hidden="true" />
          <span>{{ globalT('nav.explore') }}</span>
        </Button>
      </template>

      <!-- Genres / Tags View -->
      <div
        v-if="activeView === 'genres' || activeView === 'tags'"
        class="flex flex-wrap gap-2"
      >
        <Button
          v-for="item in activeView === 'genres' ? filteredGenres : filteredTags"
          :key="item.name"
          size="xs"
          variant="outline"
          class="h-7 rounded-md text-xs"
          @click="
            updateLibraryQuery(
              activeView === 'genres'
                ? { genre: item.name, view: null, status: 'all' }
                : { tag: item.name, view: null, status: 'all' },
            )
          "
        >
          <component
            :is="activeView === 'genres' ? LuSparkles : LuTag"
            class="size-3.5 shrink-0"
            aria-hidden="true"
          />
          <span>{{ `${activeView === 'tags' ? '#' : ''}${item.name} (${item.count})` }}</span>
        </Button>
      </div>

      <!-- Animeko Signature Horizontal Tracking Cards (Default) -->
      <div
        v-else-if="layoutMode === 'list'"
        class="grid grid-cols-1 gap-2.5 lg:grid-cols-2"
      >
        <article
          v-for="entry in filteredEntries"
          :key="entry.key"
          class="group relative flex items-stretch gap-3 rounded-xl bg-card p-2.5 ring-1 transition-all duration-150 sm:p-3"
          :class="[
            selectionMode ? 'cursor-pointer select-none' : '',
            selectionMode && isSelected(entry.key)
              ? 'bg-primary/6 ring-2 ring-primary'
              : 'ring-border/45 hover:bg-muted/35 hover:ring-border/80',
          ]"
          @click="handleEntryClick($event, entry)"
        >
          <!-- Batch Selection Checkbox -->
          <div v-if="selectionMode" class="flex shrink-0 items-center">
            <span
              class="flex size-5 items-center justify-center rounded-full border transition-colors"
              :class="
                isSelected(entry.key)
                  ? 'border-primary bg-primary text-primary-foreground'
                  : 'border-muted-foreground/45 bg-background'
              "
            >
              <LuCheck v-if="isSelected(entry.key)" class="size-3.5 stroke-[2.5]" />
            </span>
          </div>

          <!-- Left Rounded Poster (Animeko ~84x118) -->
          <RouterLink
            :to="entryDetailTo(entry)"
            class="relative h-[112px] w-[80px] shrink-0 overflow-hidden rounded-lg bg-muted shadow-xs ring-1 ring-black/10 sm:h-[124px] sm:w-[88px]"
            @click="handleEntryClick($event, entry)"
          >
            <MediaCoverImage
              :src="entryPoster(entry)"
              :alt="entryTitle(entry)"
              aspect-class="h-full w-full"
              rounded="rounded-lg"
              cover-style="plain"
              :fallback-icon="entry.kind === 'show' ? LuTv : LuFilm"
              fallback-icon-class="size-5 text-muted-foreground/50"
              class="transition-transform duration-300 group-hover:scale-[1.03]"
            />
            <span
              v-if="entryRating(entry)"
              class="pointer-events-none absolute top-1 left-1 inline-flex items-center gap-0.5 rounded bg-black/65 px-1 py-0.5 text-[9.5px] font-semibold leading-none text-amber-300 backdrop-blur-xs"
            >
              <LuStar class="size-2.5 fill-current" aria-hidden="true" />
              {{ entryRating(entry) }}
            </span>
          </RouterLink>

          <!-- Right Dense Animeko Info + Progress + Tonal Resume Button -->
          <div class="flex min-w-0 flex-1 flex-col justify-between py-0.5">
            <div class="space-y-1">
              <div class="flex items-start justify-between gap-1.5">
                <RouterLink
                  :to="entryDetailTo(entry)"
                  class="min-w-0 flex-1 outline-none"
                  @click="handleEntryClick($event, entry)"
                >
                  <h3
                    class="line-clamp-1 text-sm font-semibold leading-snug text-foreground group-hover:text-primary sm:text-[15px]"
                  >
                    {{ entryTitle(entry) }}
                  </h3>
                </RouterLink>

                <div v-if="!selectionMode" class="flex shrink-0 items-center gap-0.5" @click.stop>
                  <LuHeart
                    v-if="entryIsFavorite(entry)"
                    class="mr-0.5 size-3.5 fill-current text-rose-500"
                    aria-hidden="true"
                  />
                  <DropdownMenu>
                    <DropdownMenuTrigger as-child>
                      <Button variant="ghost" size="icon-xs" class="size-6.5 text-muted-foreground">
                        <LuMoreVertical class="size-3.5" aria-hidden="true" />
                      </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="end" side="bottom">
                      <DropdownMenuItem @select="handleToggleFavorite(entry)">
                        <LuHeart
                          class="size-4 shrink-0"
                          :class="entryIsFavorite(entry) ? 'fill-current text-rose-500' : 'text-muted-foreground'"
                          aria-hidden="true"
                        />
                        <span>{{ entryIsFavorite(entry) ? t('common.unfavorite') : t('common.favorite') }}</span>
                      </DropdownMenuItem>
                      <DropdownMenuItem
                        v-if="entry.kind === 'video'"
                        @select="editingVideo = entry.video"
                      >
                        <LuPencil class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                        <span>{{ t('common.editMetadata') }}</span>
                      </DropdownMenuItem>
                      <DropdownMenuItem
                        v-if="showPushAction"
                        :disabled="!canPushMedia || isPushingSync(entry.key)"
                        :title="!canPushMedia ? globalT('syncPush.adminOnlyHint') : undefined"
                        @select="pushMediaToSync([entryToPushTarget(entry)], entry.key)"
                      >
                        <LuUploadCloud class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                        <span class="flex-1 truncate">{{ isPushingSync(entry.key) ? globalT('syncPush.pushingBtn') : pushMenuLabel }}</span>
                      </DropdownMenuItem>
                      <DropdownMenuSeparator />
                      <DropdownMenuItem variant="destructive" @select="handleUnbindEntry(entry)">
                        <LuX class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                        <span>{{ globalT('pool.unbindBtn') }}</span>
                      </DropdownMenuItem>
                    </DropdownMenuContent>
                  </DropdownMenu>
                </div>
              </div>

              <p v-if="entryMeta(entry)" class="truncate text-xs text-muted-foreground">
                {{ entryMeta(entry) }}
              </p>

              <!-- Progress Bar + Label -->
              <div class="space-y-1 pt-0.5">
                <div class="flex items-center justify-between gap-2 text-[11.5px]">
                  <span class="truncate font-medium text-foreground/85 tabular-nums">
                    {{ entryProgressText(entry) }}
                  </span>
                  <span
                    v-if="entryProgressPct(entry) > 0"
                    class="shrink-0 text-[11px] font-medium tabular-nums text-primary"
                  >
                    {{ entryProgressPct(entry) }}%
                  </span>
                </div>
                <div class="h-1.5 w-full overflow-hidden rounded-full bg-muted">
                  <div
                    class="h-full rounded-full transition-all"
                    :class="entryProgressPct(entry) >= 99 ? 'bg-emerald-500' : 'bg-primary'"
                    :style="{ width: `${entryProgressPct(entry)}%` }"
                  />
                </div>
              </div>
            </div>

            <!-- Bottom Row: Episode Hint + Animeko Tonal Watch/Resume Pill -->
            <div class="mt-2 flex items-center justify-between gap-2">
              <p class="min-w-0 truncate text-[11px] text-muted-foreground">
                <template v-if="entry.kind === 'show' && entry.continueEp">
                  {{ entry.continueEp.title }}
                </template>
                <template v-else-if="entry.kind === 'show'">
                  {{ t('common.seasonsCount', { count: entry.show.season_count }) }}
                </template>
                <template v-else>
                  {{ entry.video.container.toUpperCase() }}
                </template>
              </p>

              <Button
                v-if="!selectionMode"
                size="xs"
                variant="secondary"
                class="h-7 shrink-0 rounded-full bg-primary/12 px-3 text-xs font-medium text-primary hover:bg-primary hover:text-primary-foreground"
                :to="entryPlayTo(entry)"
                @click.stop
              >
                <LuPlay class="size-3 shrink-0 fill-current" aria-hidden="true" />
                <span>{{ entryPlayLabel(entry) }}</span>
              </Button>
            </div>
          </div>
        </article>
      </div>

      <!-- High-Density Poster Wall (Grid Mode) -->
      <div v-else :class="posterGridClass">
        <article
          v-for="entry in filteredEntries"
          :key="entry.key"
          class="group relative flex flex-col gap-1"
          :class="selectionMode ? 'cursor-pointer select-none' : ''"
          @click="handleEntryClick($event, entry)"
        >
          <div
            class="relative aspect-[2/3] w-full overflow-hidden rounded-lg bg-muted shadow-xs transition-all duration-200 group-hover:shadow-md"
            :class="
              selectionMode && isSelected(entry.key)
                ? 'ring-2 ring-primary ring-offset-1 ring-offset-background'
                : 'ring-1 ring-black/15'
            "
          >
            <RouterLink
              :to="entryDetailTo(entry)"
              class="block h-full w-full outline-none"
              @click="handleEntryClick($event, entry)"
            >
              <MediaCoverImage
                :src="entryPoster(entry)"
                :alt="entryTitle(entry)"
                aspect-class="aspect-[2/3]"
                rounded="rounded-lg"
                cover-style="plain"
                :fallback-icon="entry.kind === 'show' ? LuTv : LuFilm"
                class="transition-transform duration-300 group-hover:scale-[1.03]"
              >
                <span
                  v-if="!selectionMode && entry.kind === 'show' && entry.show.episode_count > 0"
                  class="pointer-events-none absolute top-1.5 left-1.5 rounded-md bg-black/70 px-1.5 py-0.5 text-[10px] font-semibold leading-none tabular-nums text-white backdrop-blur-xs"
                >
                  {{ entry.show.watched_episode_count }}/{{ entry.show.episode_count }}
                </span>
                <span
                  v-if="entryRating(entry)"
                  class="pointer-events-none absolute top-1.5 right-1.5 inline-flex items-center gap-0.5 rounded bg-black/65 px-1 py-0.5 text-[9.5px] font-semibold leading-none text-amber-300 backdrop-blur-xs"
                >
                  <LuStar class="size-2.5 fill-current" aria-hidden="true" />
                  {{ entryRating(entry) }}
                </span>
                <div
                  v-if="entryProgressPct(entry) > 0"
                  class="pointer-events-none absolute right-0 bottom-0 left-0 h-[3px] bg-black/40"
                >
                  <div
                    class="h-full"
                    :class="entryProgressPct(entry) >= 99 ? 'bg-emerald-500' : 'bg-primary'"
                    :style="{ width: `${entryProgressPct(entry)}%` }"
                  />
                </div>
              </MediaCoverImage>
            </RouterLink>

            <span
              v-if="selectionMode"
              class="pointer-events-none absolute top-1.5 left-1.5 flex size-5 items-center justify-center rounded-full border shadow-sm transition-colors"
              :class="
                isSelected(entry.key)
                  ? 'border-primary bg-primary text-primary-foreground'
                  : 'border-white/85 bg-black/45 text-transparent backdrop-blur-xs'
              "
            >
              <LuCheck class="size-3.5 stroke-[2.5]" />
            </span>
          </div>

          <RouterLink
            :to="entryDetailTo(entry)"
            class="min-w-0 px-0.5 outline-none"
            @click="handleEntryClick($event, entry)"
          >
            <p class="line-clamp-2 text-[12px] font-medium leading-tight text-foreground group-hover:text-primary sm:text-[12.5px]">
              {{ entryTitle(entry) }}
            </p>
            <p v-if="entryMeta(entry)" class="mt-0.5 truncate text-[10.5px] text-muted-foreground">
              {{ entryMeta(entry) }}
            </p>
          </RouterLink>
        </article>
      </div>
    </DomainLibraryTemplate>

    <!-- Floating Batch Management Bar -->
    <Transition
      enter-active-class="transition duration-150 ease-out"
      enter-from-class="translate-y-4 opacity-0"
      enter-to-class="translate-y-0 opacity-100"
      leave-active-class="transition duration-120 ease-in"
      leave-from-class="translate-y-0 opacity-100"
      leave-to-class="translate-y-4 opacity-0"
    >
      <div
        v-if="selectionMode && isItemsBrowseView"
        class="fixed inset-x-3 bottom-[calc(var(--md-snackbar-bottom,4.75rem)+var(--safe-area-bottom))] z-40 mx-auto max-w-2xl rounded-2xl border border-border/70 bg-card/95 px-3 py-2.5 shadow-xl backdrop-blur-md"
      >
        <div class="flex items-center justify-between gap-2 pb-2">
          <span class="text-xs font-semibold tabular-nums text-foreground">
            {{ t('catalog.selectedCount', { count: selectedCount }) }}
          </span>
          <div class="flex items-center gap-1">
            <Button size="xs" variant="ghost" class="h-7 px-2 text-xs" @click="selectAllVisible">
              {{ t('catalog.selectAll') }}
            </Button>
            <Button size="xs" variant="ghost" class="h-7 px-2 text-xs" @click="invertVisibleSelection">
              {{ t('catalog.invertSelection') }}
            </Button>
            <Button size="xs" variant="secondary" class="h-7 px-2.5 text-xs" @click="exitManageMode">
              {{ t('catalog.exitManageMode') }}
            </Button>
          </div>
        </div>

        <div class="flex items-center gap-1.5 border-t border-border/45 pt-2">
          <Button
            size="xs"
            variant="secondary"
            class="h-8 shrink-0 rounded-lg px-2.5 text-xs"
            :disabled="selectedCount === 0 || batchBusy"
            @click="handleBatchFavorite"
          >
            <LuHeart class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{{ t('common.favorite') }}</span>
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
            <span>{{ t('catalog.batchRemove') }}</span>
          </Button>
        </div>
      </div>
    </Transition>

    <VideoShelvesSheet
      v-model:open="shelvesSheetOpen"
      @select-shelf="selectStatusTab(`shelf:${$event}`)"
      @deleted-shelf="
        (id) => {
          if (activeShelfId === id) selectStatusTab('watching')
        }
      "
      @mutated="videoStore.bumpCatalogVersion()"
    />

    <VideoShelfLayoutSheet
      v-model:open="layoutSheetOpen"
      :layout-mode="layoutMode"
      :grid-cols="gridCols"
      :sort-by="sortBy"
      :sort-order="sortOrder"
      @update:layout-mode="updateLayoutMode"
      @update:grid-cols="updateGridCols"
      @sort-change="handleSortChange"
    />

    <VideoMetadataModal
      :open="editingVideo !== null"
      :video="editingVideo"
      @close="editingVideo = null"
      @saved="handleMetadataSaved"
    />
  </div>
</template>
