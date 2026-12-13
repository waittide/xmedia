<script setup lang="ts">
import { computed, ref, toRef, watch } from 'vue'
import { useRouter } from 'vue-router'
import { LuArrowLeft, LuCompass, LuHeart, LuLibrary, LuListMusic, LuMoreHorizontal, LuMusic, LuPlay, LuShuffle } from 'vue-icons-plus/lu'
import { PaginationBar } from '@/components/domain'
import MediaItemCard from '@/components/domain/MediaItemCard.vue'
import {
  aspectClassFor,
  aspectStyleFor,
  isLandscapeAspect,
  mediaGridClassFor,
  type MediaItemCardAspect,
} from '@/components/domain/mediaLayout'
import OnlineMediaSearchShell from '@/components/online-sources/OnlineMediaSearchShell.vue'
import {
  useOnlineSearchBrowse,
  type OnlineBrowseCategory,
  type UseOnlineSearchBrowseReturn,
} from '@/components/online-sources/useOnlineSearchBrowse'
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
  EmptyState,
  MediaCoverImage,
  Skeleton,
} from '@/components/ui'
import { type MediaItemVM } from '@/sources'
import { useSnackbarStore } from '@/stores/snackbar'
import { api } from '../api'
import { useMusicI18n as useI18n } from '../i18n'
import {
  onlineMusicApi,
  resolveOnlineMusicCoverUrl,
  type MusicSourceSummaryDto,
  type OnlineMusicTrackDto,
} from '../onlineApi'
import { onlineTrackToTrackedRef } from '../onlineTrackRef'
import { buildOnlineTrackKey, usePlayerStore } from '../player'
import { useMusicStore } from '../store'
import OnlineTrackTable from './OnlineTrackTable.vue'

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
const router = useRouter()
const playerStore = usePlayerStore()
const musicStore = useMusicStore()
const snackbarStore = useSnackbarStore()

const savingPlaylist = ref(false)
const trackTable = ref<InstanceType<typeof OnlineTrackTable> | null>(null)

async function handleSaveOnlinePlaylist(): Promise<void> {
  if (!activePlaylist.value || playlistTracks.value.length === 0 || savingPlaylist.value) return
  savingPlaylist.value = true
  try {
    const createdTracks = await onlineMusicApi.trackOnlineTracksBatch(
      playlistTracks.value.map((tr) => ({
        source_id: tr.source_id,
        track_id: tr.track_id,
        title: tr.title,
        artist: tr.artist,
        album: tr.album,
        duration_secs: tr.duration_secs,
        cover_url: tr.cover_url,
        cover_id: tr.cover_id,
        url_id: tr.url_id,
        lyric_id: tr.lyric_id,
        play_url: tr.play_url,
        detail_url: tr.detail_url,
        format: tr.format,
        quality: tr.qualities?.[0] ?? null,
      })),
    )
    const detail = await api.createPlaylist({
      name: activePlaylist.value.title,
      comment: activePlaylist.value.description?.trim() || undefined,
      track_ids: createdTracks.map((tr) => tr.id),
    })
    musicStore.bumpCatalogVersion()
    void musicStore.refreshSidebar()
    snackbarStore.show({
      message: t('playlist.savedOnlinePlaylistToast', {
        name: detail.playlist.name,
        count: createdTracks.length,
      }),
      actionLabel: t('playlist.openPlaylistAction'),
      onAction: () => {
        void router.push(`/music/playlist/${encodeURIComponent(detail.playlist.id)}`)
      },
    })
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    savingPlaylist.value = false
  }
}

const pageLimit = 20
let cachedEnabledCount = 0

function isPlaylistItem(item: OnlineMusicTrackDto): boolean {
  return item.item_type === 'playlist'
}

function formatPlayCount(count?: number | null): string {
  if (!count || !Number.isFinite(count) || count <= 0) return ''
  if (count >= 100_000_000) return `${(count / 100_000_000).toFixed(1)}亿`
  if (count >= 10_000) return `${(count / 10_000).toFixed(1)}万`
  return String(Math.floor(count))
}

function buildPlaylistSubtitle(item: OnlineMusicTrackDto): string | undefined {
  const parts: string[] = []
  if (item.artist) parts.push(item.artist)
  if (item.track_count && item.track_count > 0) parts.push(`${item.track_count} 首`)
  const plays = formatPlayCount(item.play_count)
  if (plays) parts.push(`${plays} 播放`)
  if (parts.length === 0 && item.album) parts.push(item.album)
  return parts.join(' · ') || undefined
}

const activePlaylist = ref<OnlineMusicTrackDto | null>(null)
const playlistTracks = ref<OnlineMusicTrackDto[]>([])
const playlistLoading = ref(false)
const playlistLoadingMore = ref(false)
const playlistError = ref<string | null>(null)
const playlistPage = ref(1)
const playlistHasMore = ref(false)
let playlistReqSeq = 0
let playlistAbort: AbortController | null = null

function closePlaylist(): void {
  playlistAbort?.abort()
  playlistAbort = null
  playlistReqSeq += 1
  activePlaylist.value = null
  playlistTracks.value = []
  playlistLoading.value = false
  playlistLoadingMore.value = false
  playlistError.value = null
  playlistPage.value = 1
  playlistHasMore.value = false
}

async function fetchPlaylistPage(playlist: OnlineMusicTrackDto, page: number): Promise<void> {
  playlistAbort?.abort()
  const controller = new AbortController()
  playlistAbort = controller
  const seq = ++playlistReqSeq
  const isAppend = page > 1
  if (isAppend) {
    playlistLoadingMore.value = true
  } else {
    playlistLoading.value = true
    playlistError.value = null
    playlistTracks.value = []
  }

  try {
    const res = await onlineMusicApi.explore(playlist.source_id, playlist.track_id, page, 50, {
      signal: controller.signal,
    })
    if (seq !== playlistReqSeq || controller.signal.aborted) return
    const incoming = (res.results ?? []).filter((tr) => !isPlaylistItem(tr))
    let appendedCount = incoming.length
    if (isAppend) {
      const prevLen = playlistTracks.value.length
      const seen = new Set(playlistTracks.value.map((tr) => buildOnlineTrackKey(tr)))
      playlistTracks.value = [
        ...playlistTracks.value,
        ...incoming.filter((tr) => !seen.has(buildOnlineTrackKey(tr))),
      ]
      appendedCount = playlistTracks.value.length - prevLen
    } else {
      playlistTracks.value = incoming
    }
    playlistPage.value = page
    playlistHasMore.value = incoming.length >= 50 && appendedCount > 0
  } catch (err) {
    if (seq !== playlistReqSeq || controller.signal.aborted) return
    playlistError.value = err instanceof Error ? err.message : String(err)
  } finally {
    if (seq === playlistReqSeq) {
      playlistLoading.value = false
      playlistLoadingMore.value = false
    }
  }
}

function openPlaylist(playlist: OnlineMusicTrackDto): void {
  activePlaylist.value = playlist
  void fetchPlaylistPage(playlist, 1)
}

function loadMorePlaylistTracks(): void {
  if (!activePlaylist.value || playlistLoadingMore.value || !playlistHasMore.value) return
  void fetchPlaylistPage(activePlaylist.value, playlistPage.value + 1)
}

const activePlaylistCover = computed(() => {
  const pl = activePlaylist.value
  if (!pl) return null
  const own = resolveOnlineMusicCoverUrl(
    pl.proxy_cover_url,
    pl.cover_url,
    pl.source_id,
    pl.cover_id,
    pl.track_id,
  )
  if (own) return own
  const first = playlistTracks.value[0]
  if (!first) return null
  return (
    resolveOnlineMusicCoverUrl(
      first.proxy_cover_url,
      first.cover_url,
      first.source_id,
      first.cover_id,
      first.track_id,
    ) || null
  )
})

function mapOnlineMusicItemToVM(tr: OnlineMusicTrackDto): MediaItemVM {
  const ref = onlineTrackToTrackedRef(tr)
  const cover =
    resolveOnlineMusicCoverUrl(
      tr.proxy_cover_url,
      tr.cover_url,
      tr.source_id,
      tr.cover_id,
      tr.track_id,
    ) || undefined
  const playlist = isPlaylistItem(tr)
  return {
    ref,
    title: tr.title,
    subtitle: playlist
      ? buildPlaylistSubtitle(tr)
      : [tr.artist, tr.album].filter(Boolean).join(' · ') || undefined,
    cover,
    coverAspect: tr.cover_aspect || undefined,
    badge: {
      source: tr.source_name || undefined,
      sourceKind: 'online',
      status: playlist ? '歌单' : undefined,
    },
  }
}

const browse: UseOnlineSearchBrowseReturn<OnlineMusicTrackDto, MusicSourceSummaryDto> =
  useOnlineSearchBrowse<OnlineMusicTrackDto, MusicSourceSummaryDto>(
    {
      domain: 'music',
      autoExploreOnEmpty: true,
      defaultExploreFirstSource: true,
      listSources: async () => {
        const list = await onlineMusicApi.listSources()
        cachedEnabledCount = list.filter((s) => s.enabled).length
        return list
      },
      search: async ({ keyword, sourceIds, page, filters, signal }) => {
        const res = await onlineMusicApi.search(
          keyword,
          sourceIds.length > 0 ? sourceIds : undefined,
          page,
          pageLimit,
          { signal, filters },
        )
        const incoming = res.results ?? []
        const activeSourceCount = sourceIds.length > 0 ? sourceIds.length : cachedEnabledCount
        const hasMore =
          incoming.length >= pageLimit ||
          (activeSourceCount > 1 && incoming.length >= Math.min(10, pageLimit))
        return {
          results: incoming,
          page: res.page || page,
          hasMore,
          errors: (res.errors ?? []).map((e) => ({
            source_id: e.source_id,
            source_name: e.source_name,
            error: e.message,
          })),
          toasts: res.toasts ?? [],
        }
      },
      browse: async ({ sourceId, category, page, signal }) => {
        const res = await onlineMusicApi.explore(sourceId, category?.url ?? null, page, pageLimit, {
          signal,
        })
        if (res.categories && res.categories.length > 0) {
          const mapped: OnlineBrowseCategory[] = res.categories.map((cat) => ({
            id: cat.url,
            name: cat.title,
            url: cat.url,
          }))
          browse.browseCategories.value = mapped
        }
        const incoming = res.results ?? []
        return {
          results: incoming,
          page,
          hasMore: incoming.length >= pageLimit,
          sourceId: res.source_id,
        }
      },
      fetchHome: async (sourceId, signal) => {
        const res = await onlineMusicApi.fetchHome(sourceId, { signal })
        return {
          hasHome: res.has_home,
          sections: res.sections ?? [],
        }
      },
      resolveUrl: (url, sourceId, signal) =>
        onlineMusicApi.resolvePluginUrl(url, sourceId, { signal }),
      getItemKey: (tr) => buildOnlineTrackKey(tr),
      toTrackedRef: (tr) => onlineTrackToTrackedRef(tr),
      toMediaItemVM: mapOnlineMusicItemToVM,
    },
    {
      keyword: toRef(props, 'keyword'),
      initialSourceId: toRef(props, 'initialSourceId'),
      onKeywordChange: (next) => emit('update:keyword', next),
      onSourceIdChange: (next) => emit('update:sourceId', next),
    },
  )

watch(
  () => [
    browse.activeCategoryId.value,
    browse.lastSearchKeyword.value,
    browse.selectedSourceIds.value.join(','),
  ],
  () => {
    if (activePlaylist.value) {
      closePlaylist()
    }
  },
)

const displayItems = computed(() => browse.displayItems.value)
const displayPlaylists = computed(() => displayItems.value.filter(isPlaylistItem))
const displayTracks = computed(() => displayItems.value.filter((tr) => !isPlaylistItem(tr)))
const displayPlaylistVMs = computed(() =>
  displayPlaylists.value.map((pl) => ({ raw: pl, vm: mapOnlineMusicItemToVM(pl) })),
)

const exploreTargetSourceId = computed(
  () =>
    (browse.selectedSourceIds.value.length === 1
      ? browse.selectedSourceIds.value[0]
      : browse.enabledSources.value[0]?.id) ?? null,
)

function handleTriggerExplore(): void {
  closePlaylist()
  const target = exploreTargetSourceId.value
  if (!target) return
  void browse.triggerExplore(target)
}

function handleSelectCategory(categoryId: string | null): void {
  if (categoryId && categoryId.startsWith('playlist:')) {
    const sourceId = browse.activeBrowseSourceId.value ?? exploreTargetSourceId.value
    if (sourceId) {
      const homeSec = browse.homeSections.value.find(
        (sec) => sec.more_category_id === categoryId,
      )
      const firstItem = homeSec?.items[0]
      const sourceName =
        browse.enabledSources.value.find((s) => s.id === sourceId)?.name ??
        firstItem?.source_name ??
        ''
      openPlaylist({
        source_id: sourceId,
        source_name: sourceName,
        track_id: categoryId,
        title: homeSec?.title || categoryId.slice('playlist:'.length),
        artist: homeSec?.subtitle || sourceName,
        album: null,
        duration_secs: null,
        cover_url: firstItem?.cover_url ?? null,
        proxy_cover_url: firstItem?.proxy_cover_url ?? null,
        cover_aspect: homeSec?.cover_aspect ?? firstItem?.cover_aspect ?? null,
        detail_url: null,
        play_url: null,
        url_id: null,
        lyric_id: null,
        cover_id: firstItem?.cover_id ?? null,
        qualities: firstItem?.qualities ?? [],
        format: null,
        item_type: 'playlist',
        description: homeSec?.subtitle ?? null,
      })
      return
    }
  }
  closePlaylist()
  void browse.selectCategory(categoryId)
}

function handleSelectHomeItem(vm: MediaItemVM): void {
  if (vm.ref.scope !== 'online') return
  const { sourceId, ref: trackRef } = vm.ref
  const matchItem = (tr: OnlineMusicTrackDto): boolean =>
    tr.source_id === sourceId &&
    (tr.track_id === trackRef ||
      tr.play_url === trackRef ||
      tr.detail_url === trackRef ||
      buildOnlineTrackKey(tr) === `${sourceId}:${trackRef}`)

  for (const sec of browse.homeSections.value) {
    const found = sec.items.find(matchItem)
    if (found) {
      if (isPlaylistItem(found)) {
        openPlaylist(found)
        return
      }
      const playableSectionTracks = sec.items.filter((tr) => !isPlaylistItem(tr))
      const secIdx = playableSectionTracks.findIndex(matchItem)
      if (secIdx >= 0) {
        playerStore.playOnlineTracks(playableSectionTracks, secIdx)
        return
      }
    }
  }

  const foundInDisplay = displayItems.value.find(matchItem)
  if (foundInDisplay) {
    if (isPlaylistItem(foundInDisplay)) {
      openPlaylist(foundInDisplay)
      return
    }
    const idx = displayTracks.value.findIndex(matchItem)
    if (idx >= 0) {
      playerStore.playOnlineTracks(displayTracks.value, idx)
    }
  }
}

const activePlaylistCoverAspect = computed<MediaItemCardAspect>(() => {
  const pl = activePlaylist.value
  if (!pl) return 'square'
  if (pl.cover_aspect) return pl.cover_aspect
  const src = browse.enabledSources.value.find((s) => s.id === pl.source_id)
  return src?.cover_aspect || 'square'
})

const activePlaylistCoverClass = computed(() =>
  isLandscapeAspect(activePlaylistCoverAspect.value)
    ? 'w-full shrink-0 sm:w-44'
    : 'w-24 shrink-0 sm:w-28',
)

function submitSearch(kw?: string): Promise<void> {
  closePlaylist()
  return browse.submitSearch(kw)
}

function clearSearch(): void {
  closePlaylist()
  browse.clearSearch()
}

defineExpose({
  submitSearch,
  clearSearch,
  retryInit: browse.retryInit,
  refresh: browse.retryInit,
})
</script>

<template><!-- Active Online Playlist Drill-Down View --><div v-if="activePlaylist" class="space-y-4">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <Button variant="ghost" @click="closePlaylist"><component :is="LuArrowLeft" class="size-4 shrink-0" aria-hidden="true" />{{ t('common.back') }}</Button><div v-if="playlistTracks.length > 0" class="flex flex-wrap items-center gap-2">
        <Button class="h-10" size="sm" @click="playerStore.playOnlineTracks(playlistTracks, 0)">
          <LuPlay aria-hidden="true" />{{ t('common.playAllBtn') }}
        </Button>
        <DropdownMenu>
          <DropdownMenuTrigger as-child>
            <Button size="icon" variant="outline" class="size-10" :aria-label="t('common.moreActions')">
              <LuMoreHorizontal />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent>
            <DropdownMenuItem @select="playerStore.shuffleAndPlayOnline(playlistTracks)">
              <LuShuffle />{{ t('common.shufflePlayBtn') }}
            </DropdownMenuItem>
            <DropdownMenuItem v-if="playlistTracks.length > 1" :disabled="!trackTable || trackTable.batchTracking" @select="trackTable?.addAll()">
              <LuLibrary />{{ trackTable?.batchTracking ? t('online.trackingAllToLibrary') : t('online.trackAllToLibrary', { count: playlistTracks.length }) }}
            </DropdownMenuItem>
            <DropdownMenuItem :disabled="savingPlaylist" @select="handleSaveOnlinePlaylist">
              <LuHeart />{{ savingPlaylist ? t('playlist.savingOnlinePlaylist') : t('playlist.saveOnlinePlaylist') }}
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
    </div><div
      class="flex flex-col gap-4 rounded-lg bg-card p-4 sm:flex-row sm:items-center"
    >
      <MediaCoverImage
        :src="activePlaylistCover"
        :alt="activePlaylist.title"
        :aspect-class="aspectClassFor(activePlaylistCoverAspect)"
        :aspect-style="aspectStyleFor(activePlaylistCoverAspect)"
        :class="activePlaylistCoverClass"
        rounded="rounded-md"
        :fallback-icon="LuListMusic"
      /><div class="min-w-0 flex-1 space-y-1">
        <h2 class="text-lg font-semibold font-semibold text-foreground">
          {{ activePlaylist.title }}
        </h2><p v-if="buildPlaylistSubtitle(activePlaylist)" class="text-sm text-muted-foreground">
          {{ buildPlaylistSubtitle(activePlaylist) }}
        </p><p
          v-if="activePlaylist.description"
          class="text-xs line-clamp-2 text-muted-foreground/80"
        >
          {{ activePlaylist.description }}
        </p>
      </div>
    </div><div v-if="playlistLoading" class="space-y-2">
      <Skeleton v-for="i in 6" :key="i" class="h-4 w-full h-14 w-full rounded-md" />
    </div><EmptyState
      v-else-if="playlistError"
      compact
      :icon="LuMusic"
      :title="playlistError"
    >
      <template #action>
        <Button variant="secondary" @click="fetchPlaylistPage(activePlaylist, 1)">{{ t('common.retry') }}</Button>
      </template>
    </EmptyState><EmptyState
      v-else-if="playlistTracks.length === 0"
      compact
      :icon="LuListMusic"
      :title="t('common.noResults')"
    /><template v-else>
      <OnlineTrackTable ref="trackTable" :tracks="playlistTracks" /><PaginationBar
        mode="load-more"
        :has-more="playlistHasMore"
        :loading="playlistLoadingMore"
        :load-more-label="t('online.loadMore')"
        @load-more="loadMorePlaylistTracks"
      />
    </template>
  </div><OnlineMediaSearchShell
    v-else
    domain="music"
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
    :item-count="displayItems.length"
    :has-more="browse.activeHasMore.value"
    :loading-more="browse.activeLoadingMore.value"
    :idle-hint="t('online.promptToSearch')"
    @update:keyword="browse.setKeyword($event, { debounce: true })"
    @search-submit="browse.submitSearch()"
    @search-clear="browse.clearSearch()"
    @toggle-source="browse.toggleSource($event)"
    @clear-sources="browse.clearSourceFilter()"
    @select-category="handleSelectCategory($event)"
    @retry-init="browse.retryInit()"
    @retry-browse="browse.retryBrowse()"
    @retry-search="browse.retrySearch()"
    @load-more="browse.loadMore()"
    @select-item="handleSelectHomeItem"
    @update-filter="browse.setFilterValue"
    @reset-filters="browse.resetFilters()"
    @apply-filters="browse.applyFilters()"
  >
    <template #idle>
      <EmptyState compact :icon="LuMusic" :title="t('online.promptToSearch')">
        <template v-if="exploreTargetSourceId" #action>
          <Button variant="secondary" :loading="browse.browsing.value" @click="handleTriggerExplore"><component :is="LuCompass" v-if="!(browse.browsing.value)" class="size-4 shrink-0" aria-hidden="true" />{{ browse.browsing.value ? t('online.exploringBtn') : t('online.exploreBtn') }}</Button>
        </template>
      </EmptyState>
    </template>
    <template #summary-actions>
      <template v-if="displayTracks.length > 0">
        <Button class="h-10" size="sm" @click="playerStore.playOnlineTracks(displayTracks, 0)">
          <LuPlay aria-hidden="true" />{{ t('common.playAllBtn') }}
        </Button>
        <DropdownMenu>
          <DropdownMenuTrigger as-child>
            <Button size="icon" variant="outline" class="size-10" :aria-label="t('common.moreActions')">
              <LuMoreHorizontal />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent>
            <DropdownMenuItem @select="playerStore.shuffleAndPlayOnline(displayTracks)">
              <LuShuffle />{{ t('common.shufflePlayBtn') }}
            </DropdownMenuItem>
            <DropdownMenuItem v-if="displayTracks.length > 1" :disabled="!trackTable || trackTable.batchTracking" @select="trackTable?.addAll()">
              <LuLibrary />{{ trackTable?.batchTracking ? t('online.trackingAllToLibrary') : t('online.trackAllToLibrary', { count: displayTracks.length }) }}
            </DropdownMenuItem>
            <DropdownMenuItem v-if="exploreTargetSourceId && !browse.showBrowseView.value" :disabled="browse.browsing.value" @select="handleTriggerExplore">
              <LuCompass />{{ t('online.exploreBtn') }}
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </template>
      <Button v-else-if="exploreTargetSourceId && !browse.showBrowseView.value" variant="ghost" :loading="browse.browsing.value" @click="handleTriggerExplore">
        <LuCompass />{{ t('online.exploreBtn') }}
      </Button>
    </template><template #results="{ aspect }">
      <div class="space-y-6">
        <section v-if="displayPlaylistVMs.length > 0" class="space-y-2.5">
          <div
            v-if="displayTracks.length > 0"
            class="flex items-center gap-2"
          >
            <h3 class="text-base font-semibold text-foreground">
              {{ t('online.playlistsSectionTitle') }}
            </h3><span class="text-xs font-medium tabular-nums text-muted-foreground">
              {{ displayPlaylistVMs.length }}
            </span>
          </div><div :class="mediaGridClassFor(aspect)">
            <MediaItemCard
              v-for="entry in displayPlaylistVMs"
              :key="buildOnlineTrackKey(entry.raw)"
              :item="entry.vm"
              :aspect="aspect"
              :fallback-icon="LuListMusic"
              :show-source-badge="true"
              @select="openPlaylist(entry.raw)"
            />
          </div>
        </section><section v-if="displayTracks.length > 0" class="space-y-2.5">
          <div
            v-if="displayPlaylistVMs.length > 0"
            class="flex items-center gap-2"
          >
            <h3 class="text-base font-semibold text-foreground">
              {{ t('online.tracksSectionTitle') }}
            </h3><span class="text-xs font-medium tabular-nums text-muted-foreground">
              {{ displayTracks.length }}
            </span>
          </div><OnlineTrackTable ref="trackTable" :tracks="displayTracks" />
        </section>
      </div>
    </template>
  </OnlineMediaSearchShell></template>
