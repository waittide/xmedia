<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { RouterLink, useRouter } from 'vue-router'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  LuChevronLeft,
  LuChevronRight,
  LuClock,
  LuCompass,
  LuDisc3,
  LuGlobe,
  LuHeart,
  LuListMusic,
  LuPause,
  LuPlay,
  LuPlus,
  LuSearch,
  LuVolume2,
} from 'vue-icons-plus/lu'
import { Button, MediaCoverImage, Skeleton } from '@/components/ui'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import { api, buildCoverUrl } from '../api'
import { useMusicI18n as useI18n } from '../i18n'
import { usePlayerStore } from '../player'
import { useMusicStore } from '../store'
import type { PlaylistSummaryDto, TrackDto } from '../types'

const MAX_EXPANDED_PLAYLISTS = 6
const MAX_ROW_TRACKS = 16

const props = withDefaults(
  defineProps<{
    searchQuery?: string
  }>(),
  {
    searchQuery: '',
  },
)

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const router = useRouter()
const musicStore = useMusicStore()
const playerStore = usePlayerStore()
const dialogStore = useDialogStore()
const snackbarStore = useSnackbarStore()

const loading = ref(true)
const error = ref<string | null>(null)
const likedTracks = ref<TrackDto[]>([])
const playlists = ref<PlaylistSummaryDto[]>([])
const playlistTracksMap = ref<Record<string, TrackDto[]>>({})
const latestTracks = ref<TrackDto[]>([])
const latestTotal = ref(0)
const starringIds = ref<Set<string>>(new Set())
const playingPlaylistId = ref<string | null>(null)

const shelfRefs = new Map<string, HTMLElement>()
let loadSeq = 0

function setShelfRef(key: string, el: unknown): void {
  if (el instanceof HTMLElement) {
    shelfRefs.set(key, el)
  } else {
    shelfRefs.delete(key)
  }
}

function scrollShelf(key: string, direction: -1 | 1): void {
  const el = shelfRefs.get(key)
  if (!el) return
  const step = Math.max(280, Math.round(el.clientWidth * 0.78))
  el.scrollBy({ left: step * direction, behavior: 'smooth' })
}

const searchNeedle = computed(() => props.searchQuery.trim().toLowerCase())

function matchesTrack(tr: TrackDto, needle: string): boolean {
  if (!needle) return true
  return (
    tr.title.toLowerCase().includes(needle) ||
    tr.artist_name.toLowerCase().includes(needle) ||
    tr.album_title.toLowerCase().includes(needle)
  )
}

const filteredLikedTracks = computed(() => {
  const needle = searchNeedle.value
  const list = needle
    ? likedTracks.value.filter((tr) => matchesTrack(tr, needle))
    : likedTracks.value
  return list.slice(0, MAX_ROW_TRACKS)
})

const filteredPlaylists = computed(() => {
  const needle = searchNeedle.value
  if (!needle) return playlists.value
  return playlists.value.filter((pl) => {
    if (pl.name.toLowerCase().includes(needle)) return true
    if (pl.comment && pl.comment.toLowerCase().includes(needle)) return true
    const tracks = playlistTracksMap.value[pl.id] ?? []
    return tracks.some((tr) => matchesTrack(tr, needle))
  })
})

const expandedPlaylists = computed(() => filteredPlaylists.value.slice(0, MAX_EXPANDED_PLAYLISTS))
const overflowPlaylists = computed(() => filteredPlaylists.value.slice(MAX_EXPANDED_PLAYLISTS))

function visibleTracksForPlaylist(pl: PlaylistSummaryDto): TrackDto[] {
  const raw = playlistTracksMap.value[pl.id] ?? []
  const needle = searchNeedle.value
  if (!needle || pl.name.toLowerCase().includes(needle)) {
    return raw.slice(0, MAX_ROW_TRACKS)
  }
  return raw.filter((tr) => matchesTrack(tr, needle)).slice(0, MAX_ROW_TRACKS)
}

const filteredLatestTracks = computed(() => {
  const needle = searchNeedle.value
  const list = needle
    ? latestTracks.value.filter((tr) => matchesTrack(tr, needle))
    : latestTracks.value
  return list.slice(0, MAX_ROW_TRACKS)
})

function isCurrentTrack(track: TrackDto): boolean {
  return playerStore.currentTrack?.kind === 'local' && playerStore.currentTrack.id === track.id
}

function playTrackFromList(list: TrackDto[], index: number): void {
  const clicked = list[index]
  if (!clicked) return
  if (isCurrentTrack(clicked)) {
    void playerStore.togglePlay()
  } else {
    playerStore.playQueue(list, index)
  }
}

async function handleToggleStar(track: TrackDto): Promise<void> {
  if (starringIds.value.has(track.id)) return
  const next = new Set(starringIds.value)
  next.add(track.id)
  starringIds.value = next
  try {
    const starred = await musicStore.toggleTrackStar(track)
    // Sync star state across all rows in-place for snappy feedback
    const ts = starred ? new Date().toISOString() : null
    const syncList = (arr: TrackDto[]) =>
      arr.map((item) => (item.id === track.id ? { ...item, starred_at: ts } : item))
    latestTracks.value = syncList(latestTracks.value)
    const nextMap: Record<string, TrackDto[]> = {}
    for (const [pid, arr] of Object.entries(playlistTracksMap.value)) {
      nextMap[pid] = syncList(arr)
    }
    playlistTracksMap.value = nextMap

    if (starred) {
      if (!likedTracks.value.some((item) => item.id === track.id)) {
        likedTracks.value = [{ ...track, starred_at: ts }, ...likedTracks.value]
      }
      snackbarStore.show(t('playlist.likedToast'))
    } else {
      likedTracks.value = likedTracks.value.filter((item) => item.id !== track.id)
      snackbarStore.show(t('playlist.unlikedToast'))
    }
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    const done = new Set(starringIds.value)
    done.delete(track.id)
    starringIds.value = done
  }
}

async function playOverflowPlaylist(pl: PlaylistSummaryDto): Promise<void> {
  if (playingPlaylistId.value) return
  playingPlaylistId.value = pl.id
  try {
    const detail = await api.getPlaylist(pl.id)
    if (detail.tracks.length > 0) {
      playerStore.playQueue(detail.tracks, 0)
    } else {
      await router.push(`/music/playlist/${encodeURIComponent(pl.id)}`)
    }
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    playingPlaylistId.value = null
  }
}

async function openCreatePlaylist(): Promise<void> {
  const name = await dialogStore.prompt({
    title: t('playlist.createTitle'),
    message: t('playlist.createPrompt'),
    placeholder: t('playlist.namePlaceholder'),
  })
  if (!name || !name.trim()) return
  try {
    const detail = await api.createPlaylist({ name: name.trim() })
    musicStore.bumpCatalogVersion()
    await musicStore.refreshSidebar()
    await load()
    snackbarStore.show({
      message: t('playlist.createdToast', { name: detail.playlist.name }),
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
  }
}

async function load(silent = false): Promise<void> {
  const seq = ++loadSeq
  if (!silent) {
    loading.value = true
  }
  error.value = null

  try {
    const [starredRes, playlistsRes, latestRes] = await Promise.all([
      api.getStarred(),
      api.listPlaylists(),
      api.queryTracks({
        sort_by: 'created_at',
        sort_order: 'desc',
        page: 1,
        page_size: MAX_ROW_TRACKS,
      }),
    ])
    if (seq !== loadSeq) return

    likedTracks.value = starredRes.tracks
    playlists.value = playlistsRes
    musicStore.playlists = playlistsRes
    latestTracks.value = latestRes.items
    latestTotal.value = latestRes.total

    // Fetch tracks for the top expanded playlists in parallel so each row displays songs inline
    const toExpand = playlistsRes.slice(0, MAX_EXPANDED_PLAYLISTS).filter((pl) => pl.track_count > 0)
    if (toExpand.length > 0) {
      const details = await Promise.allSettled(toExpand.map((pl) => api.getPlaylist(pl.id)))
      if (seq !== loadSeq) return
      const nextMap: Record<string, TrackDto[]> = {}
      for (const res of details) {
        if (res.status === 'fulfilled') {
          nextMap[res.value.playlist.id] = res.value.tracks
        }
      }
      playlistTracksMap.value = nextMap
    } else {
      playlistTracksMap.value = {}
    }
  } catch (err) {
    if (seq !== loadSeq) return
    error.value = err instanceof Error ? err.message : String(err)
  } finally {
    if (seq === loadSeq) {
      loading.value = false
    }
  }
}

function formatMins(secs: number): string {
  const mins = Math.max(1, Math.round(secs / 60))
  return t('common.minutesCount', { count: mins })
}

watch(
  () => [musicStore.catalogVersion, musicStore.favoritesVersion],
  () => {
    void load(true)
  },
)

onMounted(() => {
  void load()
})

defineExpose({
  refresh: () => load(false),
  openCreatePlaylist,
})
</script>

<template>
  <div class="space-y-7 pb-2">
    <!-- Loading Skeleton -->
    <div v-if="loading && likedTracks.length === 0 && playlists.length === 0 && latestTracks.length === 0" class="space-y-7">
      <div v-for="row in 3" :key="`sk-row-${row}`" class="space-y-2.5">
        <div class="flex items-center justify-between">
          <Skeleton class="h-5 w-36 rounded-md" />
          <Skeleton class="h-5 w-14 rounded-md" />
        </div>
        <div class="flex gap-3.5 overflow-hidden">
          <div v-for="i in 6" :key="`sk-card-${row}-${i}`" class="w-32 shrink-0 space-y-2 sm:w-36 md:w-40">
            <Skeleton class="aspect-square w-full rounded-xl" />
            <Skeleton class="h-3.5 w-4/5 rounded" />
            <Skeleton class="h-3 w-3/5 rounded" />
          </div>
        </div>
      </div>
    </div>

    <!-- Error State -->
    <div
      v-else-if="error"
      class="flex flex-col items-center justify-center gap-3 rounded-2xl bg-card/70 px-6 py-12 text-center ring-1 ring-border/50"
    >
      <p class="text-sm text-muted-foreground">{{ error }}</p>
      <Button size="sm" variant="secondary" @click="load(false)">
        {{ t('common.retry') }}
      </Button>
    </div>

    <template v-else>
      <!-- Search Shortcut Banner when filtering -->
      <div
        v-if="searchNeedle"
        class="flex flex-wrap items-center justify-between gap-2 rounded-xl bg-muted/45 px-3.5 py-2.5 text-xs ring-1 ring-border/40"
      >
        <span class="text-muted-foreground">
          {{ t('catalog.searchResultsFor', { q: props.searchQuery.trim() }) }}
        </span>
        <RouterLink
          :to="{ path: '/music/library', query: { view: 'tracks', q: props.searchQuery.trim() } }"
          class="inline-flex items-center gap-1 font-medium text-primary hover:underline"
        >
          <LuSearch class="size-3.5" aria-hidden="true" />
          <span>{{ t('playlist.searchAllTracksHint', { q: props.searchQuery.trim() }) }}</span>
          <LuChevronRight class="size-3.5" aria-hidden="true" />
        </RouterLink>
      </div>

      <!-- ================================================================== -->
      <!-- ROW 1: 我喜欢的音乐 (Liked Music)                                    -->
      <!-- ================================================================== -->
      <section class="space-y-3">
        <div class="flex items-center justify-between gap-3">
          <div class="flex min-w-0 items-center gap-2.5">
            <span
              class="inline-flex size-7 shrink-0 items-center justify-center rounded-lg bg-gradient-to-br from-rose-500 to-pink-600 text-white shadow-xs"
            >
              <LuHeart class="size-3.5 fill-current" aria-hidden="true" />
            </span>
            <RouterLink
              to="/music/playlist/liked"
              class="truncate text-base font-semibold tracking-tight text-foreground transition-colors hover:text-primary sm:text-lg"
            >
              {{ t('playlist.likedTitle') }}
            </RouterLink>
            <span
              v-if="likedTracks.length > 0"
              class="shrink-0 rounded-full bg-rose-500/12 px-2 py-0.5 text-[11px] font-medium tabular-nums text-rose-600 dark:text-rose-400"
            >
              {{ likedTracks.length }}
            </span>
            <RouterLink
              to="/music/playlist/liked"
              class="inline-flex shrink-0 items-center gap-0.5 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground"
            >
              <span>{{ t('playlist.moreBtn') }}</span>
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </RouterLink>
          </div>

          <div class="flex shrink-0 items-center gap-1.5">
            <Button
              v-if="filteredLikedTracks.length > 0"
              size="xs"
              variant="secondary"
              class="h-7 rounded-full px-2.5 text-xs"
              @click="playerStore.playQueue(likedTracks, 0)"
            >
              <LuPlay class="size-3 fill-current" aria-hidden="true" />
              <span>{{ t('common.playAllBtn') }}</span>
            </Button>
            <div v-if="filteredLikedTracks.length > 4" class="hidden items-center gap-1 sm:flex">
              <button
                type="button"
                class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                @click="scrollShelf('liked-row', -1)"
              >
                <LuChevronLeft class="size-3.5" aria-hidden="true" />
              </button>
              <button
                type="button"
                class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                @click="scrollShelf('liked-row', 1)"
              >
                <LuChevronRight class="size-3.5" aria-hidden="true" />
              </button>
            </div>
          </div>
        </div>

        <!-- Liked Tracks Horizontal Shelf -->
        <div
          v-if="filteredLikedTracks.length > 0"
          :ref="(el) => setShelfRef('liked-row', el)"
          class="-mx-4 flex snap-x snap-mandatory gap-3 overflow-x-auto px-4 pb-1.5 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:gap-3.5 sm:px-0 [&::-webkit-scrollbar]:hidden"
        >
          <div
            v-for="(tr, idx) in filteredLikedTracks"
            :key="`liked-${tr.id}`"
            role="button"
            tabindex="0"
            class="group flex w-[38vw] max-w-[152px] shrink-0 cursor-pointer snap-start flex-col gap-1.5 outline-none sm:w-36 md:w-40"
            @click="playTrackFromList(searchNeedle ? filteredLikedTracks : likedTracks, idx)"
            @keydown.enter.prevent="
              playTrackFromList(searchNeedle ? filteredLikedTracks : likedTracks, idx)
            "
          >
            <div
              class="relative aspect-square w-full overflow-hidden rounded-xl bg-muted shadow-xs ring-1 ring-border/40 transition-shadow duration-200 group-hover:shadow-md"
            >
              <MediaCoverImage
                :src="tr.cover_key ? buildCoverUrl(tr.id, 360) : null"
                :alt="tr.title"
                aspect-class="aspect-square"
                rounded="rounded-xl"
                cover-style="plain"
                :fallback-icon="LuDisc3"
                class="transition-transform duration-300 group-hover:scale-[1.03]"
              >
                <button
                  type="button"
                  :disabled="starringIds.has(tr.id)"
                  :title="t('common.unfavorite')"
                  :aria-label="t('common.unfavorite')"
                  class="absolute top-1.5 right-1.5 inline-flex size-7 cursor-pointer items-center justify-center rounded-full bg-black/50 text-rose-400 backdrop-blur-xs transition-all hover:scale-105 hover:bg-black/70"
                  @click.stop="handleToggleStar(tr)"
                >
                  <LuHeart class="size-3.5 fill-current" aria-hidden="true" />
                </button>

                <span
                  class="pointer-events-none absolute right-2 bottom-2 flex size-8 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-md transition-all duration-200 sm:size-9"
                  :class="
                    isCurrentTrack(tr)
                      ? 'translate-y-0 opacity-100'
                      : 'opacity-90 sm:translate-y-1 sm:opacity-0 sm:group-hover:translate-y-0 sm:group-hover:opacity-100'
                  "
                >
                  <LuPause
                    v-if="isCurrentTrack(tr) && playerStore.isPlaying"
                    class="size-4 fill-current"
                    aria-hidden="true"
                  />
                  <LuVolume2
                    v-else-if="isCurrentTrack(tr)"
                    class="size-4"
                    aria-hidden="true"
                  />
                  <LuPlay v-else class="ml-0.5 size-4 fill-current" aria-hidden="true" />
                </span>
              </MediaCoverImage>
            </div>
            <div class="min-w-0 space-y-0.5 px-0.5">
              <p
                class="truncate text-[13px] font-medium transition-colors group-hover:text-primary"
                :class="isCurrentTrack(tr) ? 'text-primary' : 'text-foreground'"
              >
                {{ tr.title }}
              </p>
              <p class="truncate text-[11px] text-muted-foreground">
                {{ tr.artist_name }}
              </p>
            </div>
          </div>

          <!-- Trailing View All Card -->
          <RouterLink
            v-if="!searchNeedle && likedTracks.length > MAX_ROW_TRACKS"
            to="/music/playlist/liked"
            class="group flex w-32 shrink-0 snap-start flex-col gap-1.5 outline-none sm:w-36 md:w-40"
          >
            <div
              class="flex aspect-square w-full flex-col items-center justify-center gap-2 rounded-xl bg-gradient-to-br from-rose-500/15 via-pink-500/10 to-muted/80 ring-1 ring-border/50 transition-all duration-200 group-hover:from-rose-500/25 group-hover:shadow-md"
            >
              <span
                class="flex size-10 items-center justify-center rounded-full bg-rose-500/15 text-rose-500 transition-transform group-hover:scale-110"
              >
                <LuChevronRight class="size-5" aria-hidden="true" />
              </span>
              <span class="px-2 text-center text-xs font-medium text-foreground">
                {{ t('playlist.viewAllCount', { count: likedTracks.length }) }}
              </span>
            </div>
          </RouterLink>
        </div>

        <!-- Compact Rose Gradient Placeholder when No Liked Songs Yet -->
        <RouterLink
          v-else-if="!searchNeedle"
          to="/music/playlist/liked"
          class="group flex max-w-xl items-center gap-4 rounded-2xl bg-gradient-to-r from-rose-500/12 via-pink-500/6 to-card p-3.5 ring-1 ring-border/50 transition-all duration-200 hover:ring-rose-500/40 hover:shadow-xs"
        >
          <div
            class="flex size-15 shrink-0 items-center justify-center rounded-xl bg-gradient-to-br from-rose-500 to-pink-600 text-white shadow-sm transition-transform duration-200 group-hover:scale-[1.04]"
          >
            <LuHeart class="size-7 fill-current" aria-hidden="true" />
          </div>
          <div class="min-w-0 flex-1 space-y-0.5">
            <p class="truncate text-sm font-semibold text-foreground group-hover:text-primary">
              {{ t('playlist.likedTitle') }}
            </p>
            <p class="line-clamp-2 text-xs text-muted-foreground">
              {{ t('playlist.likedEmptyHint') }}
            </p>
          </div>
          <span
            class="inline-flex shrink-0 items-center gap-0.5 text-xs font-medium text-muted-foreground transition-colors group-hover:text-foreground"
          >
            <span>{{ t('playlist.enterPlaylist') }}</span>
            <LuChevronRight class="size-3.5" aria-hidden="true" />
          </span>
        </RouterLink>
      </section>

      <!-- ================================================================== -->
      <!-- ROWS 2..N: 收藏 / 创建的歌单（按歌单排序，每张歌单独立成行）            -->
      <!-- ================================================================== -->
      <template v-if="expandedPlaylists.length > 0">
        <section
          v-for="pl in expandedPlaylists"
          :key="`pl-row-${pl.id}`"
          class="space-y-3"
        >
          <div class="flex items-center justify-between gap-3">
            <div class="flex min-w-0 items-center gap-2.5">
              <RouterLink
                :to="`/music/playlist/${encodeURIComponent(pl.id)}`"
                class="size-7 shrink-0 overflow-hidden rounded-lg bg-primary/12 ring-1 ring-border/40"
              >
                <MediaCoverImage
                  :src="pl.cover_key ? buildCoverUrl(pl.id, 96) : null"
                  :alt="pl.name"
                  aspect-class="aspect-square h-full w-full"
                  rounded="rounded-lg"
                  cover-style="plain"
                  :fallback-icon="LuListMusic"
                  fallback-icon-class="size-3.5 text-primary"
                />
              </RouterLink>
              <RouterLink
                :to="`/music/playlist/${encodeURIComponent(pl.id)}`"
                class="truncate text-base font-semibold tracking-tight text-foreground transition-colors hover:text-primary sm:text-lg"
              >
                {{ pl.name }}
              </RouterLink>
              <span
                class="shrink-0 rounded-full bg-muted px-2 py-0.5 text-[11px] font-medium tabular-nums text-muted-foreground"
              >
                {{ pl.track_count }}
              </span>
              <span
                v-if="pl.is_public"
                class="hidden shrink-0 items-center gap-1 rounded-full bg-primary/10 px-2 py-0.5 text-[10px] font-medium text-primary sm:inline-flex"
              >
                <LuGlobe class="size-2.5" aria-hidden="true" />
                {{ t('playlist.publicBadge') }}
              </span>
              <RouterLink
                :to="`/music/playlist/${encodeURIComponent(pl.id)}`"
                class="inline-flex shrink-0 items-center gap-0.5 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground"
              >
                <span>{{ t('playlist.moreBtn') }}</span>
                <LuChevronRight class="size-3.5" aria-hidden="true" />
              </RouterLink>
            </div>

            <div class="flex shrink-0 items-center gap-1.5">
              <Button
                v-if="(playlistTracksMap[pl.id] ?? []).length > 0"
                size="xs"
                variant="secondary"
                class="h-7 rounded-full px-2.5 text-xs"
                @click="playerStore.playQueue(playlistTracksMap[pl.id] ?? [], 0)"
              >
                <LuPlay class="size-3 fill-current" aria-hidden="true" />
                <span>{{ t('common.playAllBtn') }}</span>
              </Button>
              <div v-if="visibleTracksForPlaylist(pl).length > 4" class="hidden items-center gap-1 sm:flex">
                <button
                  type="button"
                  class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                  @click="scrollShelf(`pl-${pl.id}`, -1)"
                >
                  <LuChevronLeft class="size-3.5" aria-hidden="true" />
                </button>
                <button
                  type="button"
                  class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                  @click="scrollShelf(`pl-${pl.id}`, 1)"
                >
                  <LuChevronRight class="size-3.5" aria-hidden="true" />
                </button>
              </div>
            </div>
          </div>

          <!-- Playlist Track Cards Shelf -->
          <div
            v-if="visibleTracksForPlaylist(pl).length > 0"
            :ref="(el) => setShelfRef(`pl-${pl.id}`, el)"
            class="-mx-4 flex snap-x snap-mandatory gap-3 overflow-x-auto px-4 pb-1.5 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:gap-3.5 sm:px-0 [&::-webkit-scrollbar]:hidden"
          >
            <div
              v-for="(tr, idx) in visibleTracksForPlaylist(pl)"
              :key="`pl-${pl.id}-${tr.id}-${idx}`"
              role="button"
              tabindex="0"
              class="group flex w-[38vw] max-w-[152px] shrink-0 cursor-pointer snap-start flex-col gap-1.5 outline-none sm:w-36 md:w-40"
              @click="
                playTrackFromList(
                  searchNeedle ? visibleTracksForPlaylist(pl) : (playlistTracksMap[pl.id] ?? []),
                  idx,
                )
              "
              @keydown.enter.prevent="
                playTrackFromList(
                  searchNeedle ? visibleTracksForPlaylist(pl) : (playlistTracksMap[pl.id] ?? []),
                  idx,
                )
              "
            >
              <div
                class="relative aspect-square w-full overflow-hidden rounded-xl bg-muted shadow-xs ring-1 ring-border/40 transition-shadow duration-200 group-hover:shadow-md"
              >
                <MediaCoverImage
                  :src="tr.cover_key ? buildCoverUrl(tr.id, 360) : null"
                  :alt="tr.title"
                  aspect-class="aspect-square"
                  rounded="rounded-xl"
                  cover-style="plain"
                  :fallback-icon="LuDisc3"
                  class="transition-transform duration-300 group-hover:scale-[1.03]"
                >
                  <button
                    type="button"
                    :disabled="starringIds.has(tr.id)"
                    :title="tr.starred_at ? t('common.unfavorite') : t('common.favorite')"
                    :aria-label="tr.starred_at ? t('common.unfavorite') : t('common.favorite')"
                    class="absolute top-1.5 right-1.5 inline-flex size-7 cursor-pointer items-center justify-center rounded-full bg-black/50 backdrop-blur-xs transition-all hover:scale-105 hover:bg-black/70"
                    :class="
                      tr.starred_at
                        ? 'text-rose-400 opacity-100'
                        : 'text-white/85 opacity-85 sm:opacity-0 sm:group-hover:opacity-100'
                    "
                    @click.stop="handleToggleStar(tr)"
                  >
                    <LuHeart
                      class="size-3.5"
                      :class="tr.starred_at ? 'fill-current' : ''"
                      aria-hidden="true"
                    />
                  </button>

                  <span
                    class="pointer-events-none absolute right-2 bottom-2 flex size-8 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-md transition-all duration-200 sm:size-9"
                    :class="
                      isCurrentTrack(tr)
                        ? 'translate-y-0 opacity-100'
                        : 'opacity-90 sm:translate-y-1 sm:opacity-0 sm:group-hover:translate-y-0 sm:group-hover:opacity-100'
                    "
                  >
                    <LuPause
                      v-if="isCurrentTrack(tr) && playerStore.isPlaying"
                      class="size-4 fill-current"
                      aria-hidden="true"
                    />
                    <LuVolume2
                      v-else-if="isCurrentTrack(tr)"
                      class="size-4"
                      aria-hidden="true"
                    />
                    <LuPlay v-else class="ml-0.5 size-4 fill-current" aria-hidden="true" />
                  </span>
                </MediaCoverImage>
              </div>
              <div class="min-w-0 space-y-0.5 px-0.5">
                <p
                  class="truncate text-[13px] font-medium transition-colors group-hover:text-primary"
                  :class="isCurrentTrack(tr) ? 'text-primary' : 'text-foreground'"
                >
                  {{ tr.title }}
                </p>
                <p class="truncate text-[11px] text-muted-foreground">
                  {{ tr.artist_name }}
                </p>
              </div>
            </div>

            <!-- Trailing View All Card -->
            <RouterLink
              v-if="!searchNeedle && pl.track_count > MAX_ROW_TRACKS"
              :to="`/music/playlist/${encodeURIComponent(pl.id)}`"
              class="group flex w-32 shrink-0 snap-start flex-col gap-1.5 outline-none sm:w-36 md:w-40"
            >
              <div
                class="flex aspect-square w-full flex-col items-center justify-center gap-2 rounded-xl bg-muted/65 ring-1 ring-border/50 transition-all duration-200 group-hover:bg-muted group-hover:shadow-md"
              >
                <span
                  class="flex size-10 items-center justify-center rounded-full bg-primary/12 text-primary transition-transform group-hover:scale-110"
                >
                  <LuChevronRight class="size-5" aria-hidden="true" />
                </span>
                <span class="px-2 text-center text-xs font-medium text-foreground">
                  {{ t('playlist.viewAllCount', { count: pl.track_count }) }}
                </span>
              </div>
            </RouterLink>
          </div>

          <!-- Empty Playlist Slim Bar -->
          <RouterLink
            v-else
            :to="`/music/playlist/${encodeURIComponent(pl.id)}`"
            class="group flex max-w-xl items-center justify-between gap-3 rounded-xl bg-card/70 px-4 py-3 ring-1 ring-border/50 transition-colors hover:bg-muted/60"
          >
            <div class="flex min-w-0 items-center gap-3">
              <div
                class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground"
              >
                <LuListMusic class="size-4" aria-hidden="true" />
              </div>
              <div class="min-w-0">
                <p class="truncate text-xs font-medium text-foreground">
                  {{ t('playlist.emptyTracks') }}
                </p>
                <p v-if="pl.comment" class="truncate text-[11px] text-muted-foreground">
                  {{ pl.comment }}
                </p>
              </div>
            </div>
            <span
              class="inline-flex shrink-0 items-center gap-0.5 text-xs font-medium text-primary"
            >
              <span>{{ t('playlist.managePlaylist') }}</span>
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </span>
          </RouterLink>
        </section>

        <!-- Overflow Playlists (> MAX_EXPANDED_PLAYLISTS) as Compact Cover Card Row -->
        <section v-if="overflowPlaylists.length > 0" class="space-y-3">
          <div class="flex items-center justify-between gap-3">
            <div class="flex min-w-0 items-center gap-2">
              <h2 class="truncate text-base font-semibold tracking-tight text-foreground sm:text-lg">
                {{ t('playlist.morePlaylistsTitle') }}
              </h2>
              <span
                class="shrink-0 rounded-full bg-muted px-2 py-0.5 text-[11px] font-medium tabular-nums text-muted-foreground"
              >
                {{ overflowPlaylists.length }}
              </span>
            </div>
            <div v-if="overflowPlaylists.length > 4" class="hidden items-center gap-1 sm:flex">
              <button
                type="button"
                class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                @click="scrollShelf('more-playlists-row', -1)"
              >
                <LuChevronLeft class="size-3.5" aria-hidden="true" />
              </button>
              <button
                type="button"
                class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                @click="scrollShelf('more-playlists-row', 1)"
              >
                <LuChevronRight class="size-3.5" aria-hidden="true" />
              </button>
            </div>
          </div>

          <div
            :ref="(el) => setShelfRef('more-playlists-row', el)"
            class="-mx-4 flex snap-x snap-mandatory gap-3 overflow-x-auto px-4 pb-1.5 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:gap-3.5 sm:px-0 [&::-webkit-scrollbar]:hidden"
          >
            <div
              v-for="pl in overflowPlaylists"
              :key="`more-pl-${pl.id}`"
              class="group flex w-36 shrink-0 snap-start flex-col gap-1.5 sm:w-40"
            >
              <RouterLink
                :to="`/music/playlist/${encodeURIComponent(pl.id)}`"
                class="relative aspect-square w-full overflow-hidden rounded-xl bg-muted shadow-xs ring-1 ring-border/40 transition-shadow duration-200 group-hover:shadow-md"
              >
                <MediaCoverImage
                  :src="pl.cover_key ? buildCoverUrl(pl.id, 360) : null"
                  :alt="pl.name"
                  aspect-class="aspect-square"
                  rounded="rounded-xl"
                  cover-style="plain"
                  :fallback-icon="LuListMusic"
                  class="transition-transform duration-300 group-hover:scale-[1.03]"
                >
                  <button
                    type="button"
                    :disabled="playingPlaylistId === pl.id"
                    :aria-label="t('common.playAll')"
                    class="absolute right-2 bottom-2 flex size-9 cursor-pointer items-center justify-center rounded-full bg-primary text-primary-foreground opacity-0 shadow-md transition-all duration-200 group-hover:opacity-100"
                    @click.prevent.stop="playOverflowPlaylist(pl)"
                  >
                    <LuPlay class="ml-0.5 size-4 fill-current" aria-hidden="true" />
                  </button>
                </MediaCoverImage>
              </RouterLink>
              <RouterLink
                :to="`/music/playlist/${encodeURIComponent(pl.id)}`"
                class="min-w-0 space-y-0.5 px-0.5"
              >
                <p
                  class="truncate text-[13px] font-medium text-foreground transition-colors group-hover:text-primary"
                >
                  {{ pl.name }}
                </p>
                <p class="truncate text-[11px] text-muted-foreground">
                  {{
                    pl.duration_secs > 0
                      ? `${t('common.tracksCount', { count: pl.track_count })} · ${formatMins(pl.duration_secs)}`
                      : t('common.tracksCount', { count: pl.track_count })
                  }}
                </p>
              </RouterLink>
            </div>
          </div>
        </section>
      </template>

      <!-- Empty Playlists Invitation (when user has no playlists yet) -->
      <section v-else-if="!searchNeedle" class="space-y-2.5">
        <div class="flex items-center justify-between gap-3">
          <div class="flex items-center gap-2.5">
            <span
              class="inline-flex size-7 shrink-0 items-center justify-center rounded-lg bg-primary/12 text-primary"
            >
              <LuListMusic class="size-3.5" aria-hidden="true" />
            </span>
            <h2 class="text-base font-semibold tracking-tight text-foreground sm:text-lg">
              {{ t('playlist.myPlaylistsTitle') }}
            </h2>
          </div>
        </div>

        <button
          type="button"
          class="group flex w-full max-w-xl cursor-pointer items-center gap-3.5 rounded-2xl border border-dashed border-border/80 bg-card/45 px-4 py-3.5 text-left transition-colors hover:border-primary/50 hover:bg-muted/50"
          @click="openCreatePlaylist"
        >
          <span
            class="flex size-11 shrink-0 items-center justify-center rounded-xl bg-primary/10 text-primary transition-transform group-hover:scale-105"
          >
            <LuPlus class="size-5" aria-hidden="true" />
          </span>
          <div class="min-w-0 flex-1">
            <p class="text-sm font-medium text-foreground group-hover:text-primary">
              {{ t('playlist.createBtn') }}
            </p>
            <p class="truncate text-xs text-muted-foreground">
              {{ t('playlist.createPlaylistHint') }}
            </p>
          </div>
        </button>
      </section>

      <!-- ================================================================== -->
      <!-- LAST ROW: 最新 (Latest Added Music)                                 -->
      <!-- ================================================================== -->
      <section class="space-y-3">
        <div class="flex items-center justify-between gap-3">
          <div class="flex min-w-0 items-center gap-2.5">
            <span
              class="inline-flex size-7 shrink-0 items-center justify-center rounded-lg bg-sky-500/12 text-sky-600 dark:text-sky-400"
            >
              <LuClock class="size-3.5" aria-hidden="true" />
            </span>
            <RouterLink
              :to="{ path: '/music/library', query: { view: 'tracks' } }"
              class="truncate text-base font-semibold tracking-tight text-foreground transition-colors hover:text-primary sm:text-lg"
            >
              {{ t('playlist.latestTitle') }}
            </RouterLink>
            <span
              v-if="latestTotal > 0"
              class="shrink-0 rounded-full bg-muted px-2 py-0.5 text-[11px] font-medium tabular-nums text-muted-foreground"
            >
              {{ latestTotal }}
            </span>
            <RouterLink
              :to="{ path: '/music/library', query: { view: 'tracks' } }"
              class="inline-flex shrink-0 items-center gap-0.5 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground"
            >
              <span>{{ t('playlist.moreBtn') }}</span>
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </RouterLink>
          </div>

          <div class="flex shrink-0 items-center gap-1.5">
            <Button
              v-if="filteredLatestTracks.length > 0"
              size="xs"
              variant="secondary"
              class="h-7 rounded-full px-2.5 text-xs"
              @click="playerStore.playQueue(filteredLatestTracks, 0)"
            >
              <LuPlay class="size-3 fill-current" aria-hidden="true" />
              <span>{{ t('common.playAllBtn') }}</span>
            </Button>
            <div v-if="filteredLatestTracks.length > 4" class="hidden items-center gap-1 sm:flex">
              <button
                type="button"
                class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                @click="scrollShelf('latest-row', -1)"
              >
                <LuChevronLeft class="size-3.5" aria-hidden="true" />
              </button>
              <button
                type="button"
                class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                @click="scrollShelf('latest-row', 1)"
              >
                <LuChevronRight class="size-3.5" aria-hidden="true" />
              </button>
            </div>
          </div>
        </div>

        <div
          v-if="filteredLatestTracks.length > 0"
          :ref="(el) => setShelfRef('latest-row', el)"
          class="-mx-4 flex snap-x snap-mandatory gap-3 overflow-x-auto px-4 pb-1.5 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:gap-3.5 sm:px-0 [&::-webkit-scrollbar]:hidden"
        >
          <div
            v-for="(tr, idx) in filteredLatestTracks"
            :key="`latest-${tr.id}`"
            role="button"
            tabindex="0"
            class="group flex w-[38vw] max-w-[152px] shrink-0 cursor-pointer snap-start flex-col gap-1.5 outline-none sm:w-36 md:w-40"
            @click="playTrackFromList(filteredLatestTracks, idx)"
            @keydown.enter.prevent="playTrackFromList(filteredLatestTracks, idx)"
          >
            <div
              class="relative aspect-square w-full overflow-hidden rounded-xl bg-muted shadow-xs ring-1 ring-border/40 transition-shadow duration-200 group-hover:shadow-md"
            >
              <MediaCoverImage
                :src="tr.cover_key ? buildCoverUrl(tr.id, 360) : null"
                :alt="tr.title"
                aspect-class="aspect-square"
                rounded="rounded-xl"
                cover-style="plain"
                :fallback-icon="LuDisc3"
                class="transition-transform duration-300 group-hover:scale-[1.03]"
              >
                <span
                  v-if="tr.is_lossless"
                  class="pointer-events-none absolute top-1.5 left-1.5 rounded bg-black/65 px-1.5 py-0.5 font-mono text-[9px] font-semibold uppercase leading-none text-white backdrop-blur-xs"
                >
                  {{ tr.format }}
                </span>

                <button
                  type="button"
                  :disabled="starringIds.has(tr.id)"
                  :title="tr.starred_at ? t('common.unfavorite') : t('common.favorite')"
                  :aria-label="tr.starred_at ? t('common.unfavorite') : t('common.favorite')"
                  class="absolute top-1.5 right-1.5 inline-flex size-7 cursor-pointer items-center justify-center rounded-full bg-black/50 backdrop-blur-xs transition-all hover:scale-105 hover:bg-black/70"
                  :class="
                    tr.starred_at
                      ? 'text-rose-400 opacity-100'
                      : 'text-white/85 opacity-85 sm:opacity-0 sm:group-hover:opacity-100'
                  "
                  @click.stop="handleToggleStar(tr)"
                >
                  <LuHeart
                    class="size-3.5"
                    :class="tr.starred_at ? 'fill-current' : ''"
                    aria-hidden="true"
                  />
                </button>

                <span
                  class="pointer-events-none absolute right-2 bottom-2 flex size-8 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-md transition-all duration-200 sm:size-9"
                  :class="
                    isCurrentTrack(tr)
                      ? 'translate-y-0 opacity-100'
                      : 'opacity-90 sm:translate-y-1 sm:opacity-0 sm:group-hover:translate-y-0 sm:group-hover:opacity-100'
                  "
                >
                  <LuPause
                    v-if="isCurrentTrack(tr) && playerStore.isPlaying"
                    class="size-4 fill-current"
                    aria-hidden="true"
                  />
                  <LuVolume2
                    v-else-if="isCurrentTrack(tr)"
                    class="size-4"
                    aria-hidden="true"
                  />
                  <LuPlay v-else class="ml-0.5 size-4 fill-current" aria-hidden="true" />
                </span>
              </MediaCoverImage>
            </div>
            <div class="min-w-0 space-y-0.5 px-0.5">
              <p
                class="truncate text-[13px] font-medium transition-colors group-hover:text-primary"
                :class="isCurrentTrack(tr) ? 'text-primary' : 'text-foreground'"
              >
                {{ tr.title }}
              </p>
              <p class="truncate text-[11px] text-muted-foreground">
                {{ tr.artist_name }}
              </p>
            </div>
          </div>

          <RouterLink
            v-if="!searchNeedle && latestTotal > MAX_ROW_TRACKS"
            :to="{ path: '/music/library', query: { view: 'tracks' } }"
            class="group flex w-32 shrink-0 snap-start flex-col gap-1.5 outline-none sm:w-36 md:w-40"
          >
            <div
              class="flex aspect-square w-full flex-col items-center justify-center gap-2 rounded-xl bg-muted/65 ring-1 ring-border/50 transition-all duration-200 group-hover:bg-muted group-hover:shadow-md"
            >
              <span
                class="flex size-10 items-center justify-center rounded-full bg-sky-500/12 text-sky-600 transition-transform group-hover:scale-110 dark:text-sky-400"
              >
                <LuChevronRight class="size-5" aria-hidden="true" />
              </span>
              <span class="px-2 text-center text-xs font-medium text-foreground">
                {{ t('playlist.viewAllCount', { count: latestTotal }) }}
              </span>
            </div>
          </RouterLink>
        </div>

        <!-- Empty Latest Library Hint -->
        <div
          v-else-if="!searchNeedle"
          class="flex max-w-xl flex-wrap items-center justify-between gap-3 rounded-2xl bg-card/70 px-4 py-4 ring-1 ring-border/50"
        >
          <div class="min-w-0 space-y-0.5">
            <p class="text-sm font-medium text-foreground">{{ t('home.emptyLibraryTitle') }}</p>
            <p class="text-xs text-muted-foreground">{{ t('home.emptyLibraryDesc') }}</p>
          </div>
          <Button size="sm" variant="secondary" to="/music/explore" class="rounded-full">
            <LuCompass class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{{ globalT('nav.explore') }}</span>
          </Button>
        </div>
      </section>
    </template>
  </div>
</template>
