<script setup lang="ts">
import { computed, ref, toRef, watch } from 'vue'
import { LuArrowLeft, LuCompass, LuListMusic, LuMusic, LuPlay, LuShuffle } from 'vue-icons-plus/lu'
import { PaginationBar } from '@/components/domain'
import MediaItemCard from '@/components/domain/MediaItemCard.vue'
import { mediaGridClassFor } from '@/components/domain/mediaLayout'
import OnlineMediaSearchShell from '@/components/online-sources/OnlineMediaSearchShell.vue'
import {
  useOnlineSearchBrowse,
  type OnlineBrowseCategory,
  type UseOnlineSearchBrowseReturn,
} from '@/components/online-sources/useOnlineSearchBrowse'
import { MdButton, MdEmptyState, MdSkeleton, MediaCoverImage } from '@/components/ui'
import { type MediaItemVM } from '@/sources'
import { useMusicI18n as useI18n } from '../i18n'
import {
  onlineMusicApi,
  resolveOnlineMusicCoverUrl,
  type MusicSourceSummaryDto,
  type OnlineMusicTrackDto,
} from '../onlineApi'
import { onlineTrackToTrackedRef } from '../onlineTrackRef'
import { buildOnlineTrackKey, usePlayerStore } from '../player'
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
const playerStore = usePlayerStore()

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
  return (
    resolveOnlineMusicCoverUrl(
      pl.proxy_cover_url,
      pl.cover_url,
      pl.source_id,
      pl.cover_id,
      pl.track_id,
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

<template>
  <!-- Active Online Playlist Drill-Down View -->
  <div v-if="activePlaylist" class="space-y-4">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <MdButton variant="text" :icon="LuArrowLeft" @click="closePlaylist">
        {{ t('common.back') }}
      </MdButton>
      <div v-if="playlistTracks.length > 0" class="flex items-center gap-2">
        <MdButton
          variant="tonal"
          :icon="LuPlay"
          @click="playerStore.playOnlineTracks(playlistTracks, 0)"
        >
          {{ t('common.playAllBtn') }}
        </MdButton>
        <MdButton
          variant="text"
          :icon="LuShuffle"
          @click="playerStore.shuffleAndPlayOnline(playlistTracks)"
        >
          {{ t('common.shufflePlayBtn') }}
        </MdButton>
      </div>
    </div>

    <div
      class="flex flex-col gap-4 rounded-corner-lg bg-surface-container-low p-4 sm:flex-row sm:items-center"
    >
      <MediaCoverImage
        :src="activePlaylistCover"
        :alt="activePlaylist.title"
        aspect-class="aspect-square h-24 w-24 shrink-0 sm:h-28 sm:w-28"
        rounded="rounded-corner-md"
        :fallback-icon="LuListMusic"
      />
      <div class="min-w-0 flex-1 space-y-1">
        <h2 class="text-title-large font-semibold text-on-surface">
          {{ activePlaylist.title }}
        </h2>
        <p v-if="buildPlaylistSubtitle(activePlaylist)" class="text-body-medium text-on-surface-variant">
          {{ buildPlaylistSubtitle(activePlaylist) }}
        </p>
        <p
          v-if="activePlaylist.description"
          class="text-body-small line-clamp-2 text-on-surface-variant/80"
        >
          {{ activePlaylist.description }}
        </p>
      </div>
    </div>

    <div v-if="playlistLoading" class="space-y-2">
      <MdSkeleton v-for="i in 6" :key="i" variant="rect" class="h-14 w-full rounded-corner-md" />
    </div>

    <MdEmptyState
      v-else-if="playlistError"
      compact
      :icon="LuMusic"
      :title="playlistError"
    >
      <template #action>
        <MdButton variant="tonal" @click="fetchPlaylistPage(activePlaylist, 1)">
          {{ t('common.retry') }}
        </MdButton>
      </template>
    </MdEmptyState>

    <MdEmptyState
      v-else-if="playlistTracks.length === 0"
      compact
      :icon="LuListMusic"
      :title="t('common.noResults')"
    />

    <template v-else>
      <OnlineTrackTable :tracks="playlistTracks" />
      <PaginationBar
        mode="load-more"
        :has-more="playlistHasMore"
        :loading="playlistLoadingMore"
        :load-more-label="t('online.loadMore')"
        @load-more="loadMorePlaylistTracks"
      />
    </template>
  </div>

  <OnlineMediaSearchShell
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
    :item-count="displayItems.length"
    :has-more="browse.activeHasMore.value"
    :loading-more="browse.activeLoadingMore.value"
    :idle-hint="t('online.promptToSearch')"
    @update:keyword="browse.setKeyword($event, { debounce: true })"
    @search-submit="browse.submitSearch()"
    @search-clear="browse.clearSearch()"
    @toggle-source="browse.toggleSource($event)"
    @clear-sources="browse.clearSourceFilter()"
    @select-category="browse.selectCategory($event)"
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
      <MdEmptyState compact :icon="LuMusic" :title="t('online.promptToSearch')">
        <template v-if="exploreTargetSourceId" #action>
          <MdButton
            variant="tonal"
            :icon="LuCompass"
            :loading="browse.browsing.value"
            @click="handleTriggerExplore"
          >
            {{ browse.browsing.value ? t('online.exploringBtn') : t('online.exploreBtn') }}
          </MdButton>
        </template>
      </MdEmptyState>
    </template>

    <template #summary-actions>
      <MdButton
        v-if="exploreTargetSourceId && !browse.showBrowseView.value"
        variant="text"
        :icon="LuCompass"
        :loading="browse.browsing.value"
        @click="handleTriggerExplore"
      >
        {{ t('online.exploreBtn') }}
      </MdButton>
      <template v-if="displayTracks.length > 0">
        <MdButton
          variant="tonal"
          :icon="LuPlay"
          @click="playerStore.playOnlineTracks(displayTracks, 0)"
        >
          {{ t('common.playAllBtn') }}
        </MdButton>
        <MdButton
          variant="text"
          :icon="LuShuffle"
          @click="playerStore.shuffleAndPlayOnline(displayTracks)"
        >
          {{ t('common.shufflePlayBtn') }}
        </MdButton>
      </template>
    </template>

    <template #results>
      <div class="space-y-6">
        <section v-if="displayPlaylistVMs.length > 0" class="space-y-2.5">
          <div
            v-if="displayTracks.length > 0"
            class="flex items-center gap-2"
          >
            <h3 class="text-title-medium text-on-surface">
              {{ t('online.playlistsSectionTitle') }}
            </h3>
            <span class="text-label-medium tabular-nums text-on-surface-variant">
              {{ displayPlaylistVMs.length }}
            </span>
          </div>
          <div :class="mediaGridClassFor('square')">
            <MediaItemCard
              v-for="entry in displayPlaylistVMs"
              :key="buildOnlineTrackKey(entry.raw)"
              :item="entry.vm"
              aspect="square"
              :fallback-icon="LuListMusic"
              :show-source-badge="true"
              @select="openPlaylist(entry.raw)"
            />
          </div>
        </section>

        <section v-if="displayTracks.length > 0" class="space-y-2.5">
          <div
            v-if="displayPlaylistVMs.length > 0"
            class="flex items-center gap-2"
          >
            <h3 class="text-title-medium text-on-surface">
              {{ t('online.tracksSectionTitle') }}
            </h3>
            <span class="text-label-medium tabular-nums text-on-surface-variant">
              {{ displayTracks.length }}
            </span>
          </div>
          <OnlineTrackTable :tracks="displayTracks" />
        </section>
      </div>
    </template>
  </OnlineMediaSearchShell>
</template>
