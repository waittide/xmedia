<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { RouterLink, useRouter } from 'vue-router'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  LuChevronLeft,
  LuChevronRight,
  LuCompass,
  LuDisc3,
  LuHeart,
  LuHistory,
  LuListMusic,
  LuPause,
  LuPlay,
  LuPlus,
  LuVolume2,
} from 'vue-icons-plus/lu'
import { Button, MediaCoverImage, Skeleton } from '@/components/ui'
import { getSwr, setSwr } from '@/composables/useSwrCache'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import { api, buildCoverUrl } from '../api'
import { useMusicI18n as useI18n } from '../i18n'
import { usePlayerStore } from '../player'
import { useMusicStore } from '../store'
import type { PlaylistSummaryDto, TrackDto } from '../types'

const MAX_HOME_PLAYLISTS = 9
const MAX_RECENT_TRACKS = 9
const RECENT_ROWS_PER_COLUMN = 3

interface MusicHubCache {
  likedTracks: TrackDto[]
  playlists: PlaylistSummaryDto[]
  recentTracks: TrackDto[]
}

interface HomePlaylistCard {
  id: string
  isLiked: boolean
  name: string
  trackCount: number
  coverKey: string | null
  to: string
  playlist?: PlaylistSummaryDto
}

interface RecentTrackColumn {
  columnIndex: number
  items: Array<{ track: TrackDto; index: number }>
}

const HUB_CACHE_KEY = 'music:hub:v2'

const props = withDefaults(
  defineProps<{
    searchQuery?: string
  }>(),
  {
    searchQuery: '',
  },
)

const emit = defineEmits<{
  'open-tracks': []
}>()

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const router = useRouter()
const musicStore = useMusicStore()
const playerStore = usePlayerStore()
const dialogStore = useDialogStore()
const snackbarStore = useSnackbarStore()

const initialCache = getSwr<MusicHubCache>(HUB_CACHE_KEY)
const loading = ref(!initialCache)
const error = ref<string | null>(null)
const likedTracks = ref<TrackDto[]>(initialCache?.likedTracks ?? [])
const playlists = ref<PlaylistSummaryDto[]>(initialCache?.playlists ?? [])
const recentTracks = ref<TrackDto[]>(initialCache?.recentTracks ?? [])
const starringIds = ref<Set<string>>(new Set())
const playingPlaylistId = ref<string | null>(null)
const playlistsScrollerRef = ref<HTMLElement | null>(null)
const recentScrollerRef = ref<HTMLElement | null>(null)
let loadSeq = 0

const searchNeedle = computed(() => props.searchQuery.trim().toLowerCase())

function matchesTrack(tr: TrackDto, needle: string): boolean {
  if (!needle) return true
  return (
    tr.title.toLowerCase().includes(needle) ||
    tr.artist_name.toLowerCase().includes(needle) ||
    tr.album_title.toLowerCase().includes(needle)
  )
}

const filteredPlaylists = computed(() => {
  const needle = searchNeedle.value
  if (!needle) return playlists.value
  return playlists.value.filter(
    (pl) =>
      pl.name.toLowerCase().includes(needle) ||
      Boolean(pl.comment && pl.comment.toLowerCase().includes(needle)),
  )
})

const homePlaylistCards = computed<HomePlaylistCard[]>(() => {
  const cards: HomePlaylistCard[] = []
  const needle = searchNeedle.value
  const likedTitle = t('playlist.likedTitle')

  if (
    likedTracks.value.length > 0 &&
    (!needle || likedTitle.toLowerCase().includes(needle))
  ) {
    cards.push({
      id: '__liked__',
      isLiked: true,
      name: likedTitle,
      trackCount: likedTracks.value.length,
      coverKey: likedTracks.value[0]?.cover_key ?? null,
      to: '/music/playlist/liked',
    })
  }

  for (const pl of filteredPlaylists.value) {
    cards.push({
      id: pl.id,
      isLiked: false,
      name: pl.name,
      trackCount: pl.track_count,
      coverKey: pl.cover_key ?? null,
      to: `/music/playlist/${encodeURIComponent(pl.id)}`,
      playlist: pl,
    })
  }

  return cards.slice(0, MAX_HOME_PLAYLISTS)
})

const displayedRecentTracks = computed<TrackDto[]>(() => {
  const needle = searchNeedle.value
  const list = needle
    ? recentTracks.value.filter((tr) => matchesTrack(tr, needle))
    : recentTracks.value
  return list.slice(0, MAX_RECENT_TRACKS)
})

const recentTrackColumns = computed<RecentTrackColumn[]>(() => {
  const list = displayedRecentTracks.value
  const cols: RecentTrackColumn[] = []
  for (let i = 0; i < list.length; i += RECENT_ROWS_PER_COLUMN) {
    cols.push({
      columnIndex: cols.length,
      items: list.slice(i, i + RECENT_ROWS_PER_COLUMN).map((track, offset) => ({
        track,
        index: i + offset,
      })),
    })
  }
  return cols
})

const recentColumnWidthClass = computed(() => {
  const count = recentTrackColumns.value.length
  if (count <= 1) {
    return 'w-full lg:w-[calc((100%-32px)/3)]'
  }
  if (count === 2) {
    return 'w-[calc(100%-40px)] sm:w-[calc((100%-16px)/2)] lg:w-[calc((100%-32px)/3)]'
  }
  return 'w-[calc(100%-40px)] sm:w-[calc((100%-44px)/2)] lg:w-[calc((100%-32px)/3)]'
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

function scrollCarousel(el: HTMLElement | null, direction: -1 | 1): void {
  if (!el) return
  const step = Math.max(240, Math.round(el.clientWidth * 0.85))
  el.scrollBy({ left: direction * step, behavior: 'smooth' })
}

async function handlePlayPlaylistCard(card: HomePlaylistCard): Promise<void> {
  if (card.isLiked) {
    if (likedTracks.value.length > 0) {
      playerStore.playQueue(likedTracks.value, 0)
    } else {
      void router.push('/music/playlist/liked')
    }
    return
  }
  if (!card.playlist || playingPlaylistId.value === card.id) return
  playingPlaylistId.value = card.id
  try {
    const detail = await api.getPlaylist(card.playlist.id)
    if (detail.tracks.length > 0) {
      playerStore.playQueue(detail.tracks, 0)
    } else {
      void router.push(card.to)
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

async function handleToggleStar(track: TrackDto): Promise<void> {
  if (starringIds.value.has(track.id)) return
  const next = new Set(starringIds.value)
  next.add(track.id)
  starringIds.value = next
  try {
    const starred = await musicStore.toggleTrackStar(track)
    const ts = starred ? new Date().toISOString() : null
    recentTracks.value = recentTracks.value.map((item) =>
      item.id === track.id ? { ...item, starred_at: ts } : item,
    )
    if (starred) {
      if (!likedTracks.value.some((item) => item.id === track.id)) {
        likedTracks.value = [{ ...track, starred_at: ts }, ...likedTracks.value]
      }
    } else {
      likedTracks.value = likedTracks.value.filter((item) => item.id !== track.id)
    }
    setSwr<MusicHubCache>(HUB_CACHE_KEY, {
      likedTracks: likedTracks.value,
      playlists: playlists.value,
      recentTracks: recentTracks.value,
    })
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    const cleaned = new Set(starringIds.value)
    cleaned.delete(track.id)
    starringIds.value = cleaned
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
    const created = await api.createPlaylist({ name: name.trim() })
    snackbarStore.show(t('playlist.createdToast', { name: created.playlist.name }))
    musicStore.bumpCatalogVersion()
    await loadHub(true)
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function loadHub(silent = false): Promise<void> {
  const seq = ++loadSeq
  const cached = getSwr<MusicHubCache>(HUB_CACHE_KEY)
  if (cached) {
    likedTracks.value = cached.likedTracks
    playlists.value = cached.playlists
    recentTracks.value = cached.recentTracks
    loading.value = false
  } else if (!silent) {
    loading.value = true
  }
  error.value = null
  try {
    const [starredRes, playlistsRes, recentRes] = await Promise.all([
      api.getStarred().catch(() => ({ tracks: [] as TrackDto[], albums: [], artists: [] })),
      api.listPlaylists().catch(() => [] as PlaylistSummaryDto[]),
      api.recentTracks(MAX_RECENT_TRACKS).catch(() => [] as TrackDto[]),
    ])
    if (seq !== loadSeq) return
    likedTracks.value = starredRes.tracks
    playlists.value = playlistsRes
    recentTracks.value = recentRes.slice(0, MAX_RECENT_TRACKS)
    setSwr<MusicHubCache>(HUB_CACHE_KEY, {
      likedTracks: likedTracks.value,
      playlists: playlists.value,
      recentTracks: recentTracks.value,
    })
  } catch (err) {
    if (seq !== loadSeq) return
    error.value = err instanceof Error ? err.message : String(err)
  } finally {
    if (seq === loadSeq) {
      loading.value = false
    }
  }
}

watch(
  () => musicStore.catalogVersion,
  () => {
    void loadHub(true)
  },
)

onMounted(() => {
  void loadHub(Boolean(initialCache))
})

defineExpose({
  refresh: () => loadHub(true),
  openCreatePlaylist,
})
</script>

<template>
  <div class="space-y-7">
    <!-- Loading Skeleton (Cold Start Only) -->
    <div v-if="loading" class="space-y-7">
      <div class="space-y-3">
        <Skeleton class="h-5 w-24 rounded-md" />
        <div
          class="no-scrollbar -mx-4 flex gap-3 overflow-hidden px-4 sm:-mx-6 sm:gap-4 sm:px-6 lg:mx-0 lg:px-0"
        >
          <div
            v-for="i in 4"
            :key="`sk-pl-${i}`"
            class="flex shrink-0 flex-col gap-2 w-[calc((100%-44px)/3)] sm:w-[calc((100%-60px)/3)] lg:w-[calc((100%-108px)/3)]"
          >
            <Skeleton class="aspect-square w-full rounded-xl sm:rounded-2xl" />
            <Skeleton class="h-3.5 w-3/4 rounded-md" />
          </div>
        </div>
      </div>

      <div class="space-y-3">
        <Skeleton class="h-5 w-24 rounded-md" />
        <div
          class="no-scrollbar -mx-4 flex gap-3 overflow-hidden px-4 sm:-mx-6 sm:gap-4 sm:px-6 lg:mx-0 lg:px-0"
        >
          <div
            v-for="col in 3"
            :key="`sk-col-${col}`"
            class="flex shrink-0 flex-col gap-2 w-[calc(100%-40px)] sm:w-[calc((100%-44px)/2)] lg:w-[calc((100%-32px)/3)]"
          >
            <Skeleton v-for="row in 3" :key="`sk-tr-${col}-${row}`" class="h-14 w-full rounded-xl" />
          </div>
        </div>
      </div>
    </div>

    <!-- Error State -->
    <div
      v-else-if="error && homePlaylistCards.length === 0 && displayedRecentTracks.length === 0"
      class="flex flex-col items-center justify-center gap-3 rounded-2xl bg-card p-8 text-center ring-1 ring-border/50"
    >
      <p class="text-sm text-muted-foreground">{{ error }}</p>
      <Button size="sm" variant="secondary" @click="loadHub(false)">
        {{ globalT('common.retry') }}
      </Button>
    </div>

    <template v-else>
      <!-- SECTION 1: 歌单列表 (1 row, 3 visible + right peek, max 9) -->
      <section class="space-y-3">
        <div class="flex items-center justify-between gap-2">
          <div class="flex min-w-0 items-baseline gap-1.5">
            <h2 class="text-base font-bold tracking-tight text-foreground sm:text-lg">
              {{ t('playlist.playlistsSectionTitle') }}
            </h2>
            <span
              v-if="homePlaylistCards.length > 0"
              class="text-xs font-medium tabular-nums text-muted-foreground"
            >
              {{ homePlaylistCards.length }}
            </span>
          </div>

          <div class="flex shrink-0 items-center gap-1">
            <div v-if="homePlaylistCards.length > 3" class="hidden items-center gap-0.5 sm:flex">
              <Button
                variant="ghost"
                size="icon-xs"
                :aria-label="globalT('domainUi.exploreScrollLeft')"
                @click="scrollCarousel(playlistsScrollerRef, -1)"
              >
                <LuChevronLeft class="size-4" aria-hidden="true" />
              </Button>
              <Button
                variant="ghost"
                size="icon-xs"
                :aria-label="globalT('domainUi.exploreScrollRight')"
                @click="scrollCarousel(playlistsScrollerRef, 1)"
              >
                <LuChevronRight class="size-4" aria-hidden="true" />
              </Button>
            </div>
            <Button
              size="xs"
              variant="ghost"
              class="h-7.5 rounded-full px-2.5 text-xs text-muted-foreground hover:text-foreground"
              @click="openCreatePlaylist"
            >
              <LuPlus class="size-3.5 shrink-0" aria-hidden="true" />
              <span>{{ t('playlist.createBtn') }}</span>
            </Button>
          </div>
        </div>

        <div
          v-if="homePlaylistCards.length > 0"
          ref="playlistsScrollerRef"
          data-music-home-playlists
          class="no-scrollbar -mx-4 flex snap-x snap-mandatory gap-3 overflow-x-auto scroll-pl-4 scroll-pr-4 px-4 pb-1 sm:-mx-6 sm:gap-4 sm:scroll-pl-6 sm:scroll-pr-6 sm:px-6 lg:mx-0 lg:scroll-pl-0 lg:scroll-pr-0 lg:px-0"
        >
          <article
            v-for="card in homePlaylistCards"
            :key="card.id"
            class="group flex shrink-0 snap-start flex-col gap-1.5 w-[calc((100%-44px)/3)] sm:w-[calc((100%-60px)/3)] lg:w-[calc((100%-108px)/3)]"
          >
            <div
              class="relative aspect-square w-full overflow-hidden rounded-xl bg-muted shadow-xs ring-1 ring-black/10 transition-shadow duration-200 group-hover:shadow-md sm:rounded-2xl"
              :class="
                card.isLiked && !card.coverKey
                  ? 'bg-gradient-to-br from-rose-500/20 via-primary/10 to-card'
                  : ''
              "
            >
              <RouterLink :to="card.to" class="block h-full w-full outline-none">
                <MediaCoverImage
                  v-if="!card.isLiked || card.coverKey"
                  :src="buildCoverUrl(card.coverKey, 480)"
                  :alt="card.name"
                  aspect-class="aspect-square"
                  rounded="rounded-xl sm:rounded-2xl"
                  cover-style="plain"
                  :fallback-icon="card.isLiked ? LuHeart : LuListMusic"
                  fallback-icon-class="size-8 text-muted-foreground/45"
                  class="transition-transform duration-300 group-hover:scale-[1.03]"
                />
                <div
                  v-else
                  class="flex h-full w-full items-center justify-center text-rose-500/80"
                >
                  <LuHeart class="size-9 fill-current" aria-hidden="true" />
                </div>
              </RouterLink>

              <span
                v-if="card.isLiked && card.coverKey"
                class="pointer-events-none absolute top-2 left-2 inline-flex size-6 items-center justify-center rounded-full bg-background/80 text-rose-500 shadow-2xs backdrop-blur-sm"
              >
                <LuHeart class="size-3.5 fill-current" aria-hidden="true" />
              </span>

              <button
                type="button"
                class="absolute right-2 bottom-2 flex size-8 cursor-pointer items-center justify-center rounded-full bg-background/85 text-foreground shadow-md backdrop-blur-md transition-all hover:scale-105 hover:bg-primary hover:text-primary-foreground sm:top-1/2 sm:left-1/2 sm:right-auto sm:bottom-auto sm:size-11 sm:-translate-x-1/2 sm:-translate-y-1/2 sm:opacity-0 sm:group-hover:opacity-100"
                :disabled="playingPlaylistId === card.id"
                :title="t('common.playAllBtn')"
                :aria-label="t('common.playAllBtn')"
                @click.stop="handlePlayPlaylistCard(card)"
              >
                <LuPlay class="ml-0.5 size-4 fill-current sm:size-5" aria-hidden="true" />
              </button>
            </div>

            <RouterLink :to="card.to" class="min-w-0 px-0.5 outline-none">
              <p
                class="line-clamp-1 text-xs font-semibold text-foreground group-hover:text-primary sm:text-sm"
              >
                {{ card.name }}
              </p>
              <p class="mt-0.5 truncate text-[11px] text-muted-foreground tabular-nums sm:text-xs">
                {{ t('common.tracksCount', { count: card.trackCount }) }}
              </p>
            </RouterLink>
          </article>
        </div>

        <div
          v-else
          class="flex flex-wrap items-center justify-between gap-3 rounded-xl bg-muted/40 px-4 py-3.5 text-xs text-muted-foreground"
        >
          <span>{{ searchNeedle ? t('common.noResults') : t('playlist.createPlaylistHint') }}</span>
          <Button
            v-if="!searchNeedle"
            size="xs"
            variant="secondary"
            class="shrink-0 rounded-full"
            @click="openCreatePlaylist"
          >
            <LuPlus class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{{ t('playlist.createBtn') }}</span>
          </Button>
        </div>
      </section>

      <!-- SECTION 2: 最近播放 (mobile 1 col x 3 rows with next-track peek, max 3 pages = 9 tracks) -->
      <section class="space-y-3">
        <div class="flex items-center justify-between gap-2">
          <div class="flex min-w-0 items-baseline gap-1.5">
            <h2 class="text-base font-bold tracking-tight text-foreground sm:text-lg">
              {{ t('playlist.recentlyPlayedTitle') }}
            </h2>
            <span
              v-if="displayedRecentTracks.length > 0"
              class="text-xs font-medium tabular-nums text-muted-foreground"
            >
              {{ displayedRecentTracks.length }}
            </span>
          </div>

          <div class="flex shrink-0 items-center gap-1">
            <div
              v-if="recentTrackColumns.length > 2"
              class="hidden items-center gap-0.5 sm:flex lg:hidden"
            >
              <Button
                variant="ghost"
                size="icon-xs"
                :aria-label="globalT('domainUi.exploreScrollLeft')"
                @click="scrollCarousel(recentScrollerRef, -1)"
              >
                <LuChevronLeft class="size-4" aria-hidden="true" />
              </Button>
              <Button
                variant="ghost"
                size="icon-xs"
                :aria-label="globalT('domainUi.exploreScrollRight')"
                @click="scrollCarousel(recentScrollerRef, 1)"
              >
                <LuChevronRight class="size-4" aria-hidden="true" />
              </Button>
            </div>
            <button
              type="button"
              class="inline-flex cursor-pointer items-center gap-0.5 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground"
              @click="emit('open-tracks')"
            >
              <span>{{ t('playlist.viewAllSongs') }}</span>
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </button>
          </div>
        </div>

        <div
          v-if="recentTrackColumns.length > 0"
          ref="recentScrollerRef"
          data-music-home-recent
          class="no-scrollbar -mx-4 flex snap-x snap-mandatory gap-3 overflow-x-auto scroll-pl-4 scroll-pr-4 px-4 pb-1 sm:-mx-6 sm:gap-4 sm:scroll-pl-6 sm:scroll-pr-6 sm:px-6 lg:mx-0 lg:scroll-pl-0 lg:scroll-pr-0 lg:px-0"
        >
          <div
            v-for="col in recentTrackColumns"
            :key="`recent-col-${col.columnIndex}`"
            class="flex shrink-0 snap-start flex-col gap-1.5"
            :class="recentColumnWidthClass"
          >
            <div
              v-for="entry in col.items"
              :key="`recent-${entry.track.id}`"
              class="group flex cursor-pointer items-center gap-2.5 rounded-xl bg-card/70 px-2 py-1.5 ring-1 ring-border/40 transition-colors hover:bg-muted/75"
              :class="isCurrentTrack(entry.track) ? 'bg-primary/10 ring-primary/30' : ''"
              @click="playTrackFromList(displayedRecentTracks, entry.index)"
            >
              <div
                class="relative size-11 shrink-0 overflow-hidden rounded-lg bg-muted ring-1 ring-black/10"
              >
                <MediaCoverImage
                  :src="buildCoverUrl(entry.track.cover_key, 128)"
                  :alt="entry.track.title"
                  aspect-class="h-full w-full"
                  rounded="rounded-lg"
                  cover-style="plain"
                  :fallback-icon="LuDisc3"
                  fallback-icon-class="size-4 text-muted-foreground/50"
                />
                <span
                  v-if="isCurrentTrack(entry.track)"
                  class="absolute inset-0 flex items-center justify-center bg-black/45 text-white"
                >
                  <LuPause v-if="playerStore.isPlaying" class="size-4 fill-current" aria-hidden="true" />
                  <LuVolume2 v-else class="size-4" aria-hidden="true" />
                </span>
              </div>

              <div class="min-w-0 flex-1">
                <p
                  class="truncate text-[13.5px] font-medium"
                  :class="isCurrentTrack(entry.track) ? 'text-primary' : 'text-foreground'"
                >
                  {{ entry.track.title }}
                </p>
                <p class="truncate text-xs text-muted-foreground">
                  {{ [entry.track.artist_name, entry.track.album_title].filter(Boolean).join(' · ') }}
                </p>
              </div>

              <button
                type="button"
                class="inline-flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-full transition-colors hover:bg-background/80"
                :class="
                  entry.track.starred_at
                    ? 'text-rose-500'
                    : 'text-muted-foreground/60 sm:opacity-0 sm:group-hover:opacity-100'
                "
                :disabled="starringIds.has(entry.track.id)"
                :aria-label="
                  entry.track.starred_at ? t('common.unfavorite') : t('common.favorite')
                "
                @click.stop="handleToggleStar(entry.track)"
              >
                <LuHeart
                  class="size-3.5"
                  :class="entry.track.starred_at ? 'fill-current' : ''"
                  aria-hidden="true"
                />
              </button>
            </div>
          </div>
        </div>

        <div
          v-else
          class="flex flex-col items-center justify-center gap-3 rounded-2xl bg-card px-5 py-8 text-center ring-1 ring-border/50"
        >
          <div class="flex size-10 items-center justify-center rounded-xl bg-primary/12 text-primary">
            <LuHistory class="size-5" aria-hidden="true" />
          </div>
          <div class="space-y-1">
            <p class="text-sm font-semibold text-foreground">
              {{ searchNeedle ? t('common.noResults') : t('playlist.recentEmptyTitle') }}
            </p>
            <p v-if="!searchNeedle" class="text-xs text-muted-foreground">
              {{ t('playlist.recentEmptyHint') }}
            </p>
          </div>
          <div v-if="!searchNeedle" class="flex flex-wrap items-center justify-center gap-2">
            <Button size="xs" variant="secondary" class="rounded-full px-3.5" @click="emit('open-tracks')">
              <span>{{ t('playlist.viewAllSongs') }}</span>
            </Button>
            <Button size="xs" variant="ghost" class="rounded-full px-3.5" to="/music/explore">
              <LuCompass class="size-3.5 shrink-0" aria-hidden="true" />
              <span>{{ globalT('nav.explore') }}</span>
            </Button>
          </div>
        </div>
      </section>
    </template>
  </div>
</template>
