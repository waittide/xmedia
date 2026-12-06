<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { RouterLink, useRouter } from 'vue-router'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  LuChevronRight,
  LuCompass,
  LuDisc3,
  LuHeart,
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

interface MusicHubCache {
  likedTracks: TrackDto[]
  playlists: PlaylistSummaryDto[]
  latestTracks: TrackDto[]
  latestTotal: number
}

const HUB_CACHE_KEY = 'music:hub:yesplay'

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
const latestTracks = ref<TrackDto[]>(initialCache?.latestTracks ?? [])
const latestTotal = ref(initialCache?.latestTotal ?? 0)
const starringIds = ref<Set<string>>(new Set())
const playingPlaylistId = ref<string | null>(null)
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

const filteredLikedTracks = computed(() => {
  const needle = searchNeedle.value
  return needle ? likedTracks.value.filter((tr) => matchesTrack(tr, needle)) : likedTracks.value
})

const filteredPlaylists = computed(() => {
  const needle = searchNeedle.value
  if (!needle) return playlists.value
  return playlists.value.filter(
    (pl) =>
      pl.name.toLowerCase().includes(needle) ||
      Boolean(pl.comment && pl.comment.toLowerCase().includes(needle)),
  )
})

const filteredLatestTracks = computed(() => {
  const needle = searchNeedle.value
  return needle ? latestTracks.value.filter((tr) => matchesTrack(tr, needle)) : latestTracks.value
})

// YesPlayMusic right-side quick tracks grid: prefer liked songs, fall back to latest tracks
const heroQuickTracks = computed(() => {
  const pool = filteredLikedTracks.value.length > 0 ? filteredLikedTracks.value : filteredLatestTracks.value
  return pool.slice(0, 8)
})

// Subtle mood preview lines inside the "我喜欢的音乐" card (YesPlayMusic signature)
const heroPreviewLines = computed(() =>
  likedTracks.value
    .slice(0, 2)
    .map((tr) => `${tr.title} — ${tr.artist_name}`),
)

const isCompletelyEmpty = computed(
  () =>
    !loading.value &&
    !error.value &&
    likedTracks.value.length === 0 &&
    playlists.value.length === 0 &&
    latestTracks.value.length === 0,
)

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

function playLikedAll(): void {
  if (likedTracks.value.length > 0) {
    playerStore.playQueue(likedTracks.value, 0)
  } else if (latestTracks.value.length > 0) {
    playerStore.playQueue(latestTracks.value, 0)
  } else {
    void router.push('/music/playlist/liked')
  }
}

async function handlePlayPlaylist(pl: PlaylistSummaryDto): Promise<void> {
  if (playingPlaylistId.value === pl.id) return
  playingPlaylistId.value = pl.id
  try {
    const detail = await api.getPlaylist(pl.id)
    if (detail.tracks.length > 0) {
      playerStore.playQueue(detail.tracks, 0)
    } else {
      void router.push(`/music/playlist/${encodeURIComponent(pl.id)}`)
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
    const syncList = (arr: TrackDto[]) =>
      arr.map((item) => (item.id === track.id ? { ...item, starred_at: ts } : item))
    latestTracks.value = syncList(latestTracks.value)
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
      latestTracks: latestTracks.value,
      latestTotal: latestTotal.value,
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
    latestTracks.value = cached.latestTracks
    latestTotal.value = cached.latestTotal
    loading.value = false
  } else if (!silent) {
    loading.value = true
  }
  error.value = null
  try {
    const [starredRes, playlistsRes, latestRes] = await Promise.all([
      api.getStarred().catch(() => ({ tracks: [] as TrackDto[], albums: [], artists: [] })),
      api.listPlaylists().catch(() => [] as PlaylistSummaryDto[]),
      api
        .queryTracks({ sort_by: 'created_at', sort_order: 'desc', page: 1, page_size: 16 })
        .catch(() => ({ items: [] as TrackDto[], total: 0 })),
    ])
    if (seq !== loadSeq) return
    likedTracks.value = starredRes.tracks
    playlists.value = playlistsRes
    latestTracks.value = latestRes.items
    latestTotal.value = latestRes.total
    setSwr<MusicHubCache>(HUB_CACHE_KEY, {
      likedTracks: starredRes.tracks,
      playlists: playlistsRes,
      latestTracks: latestRes.items,
      latestTotal: latestRes.total,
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
    <div v-if="loading" class="space-y-6">
      <div class="grid grid-cols-1 gap-4 lg:grid-cols-12">
        <Skeleton class="h-28 w-full rounded-2xl sm:h-32 lg:col-span-4" />
        <div class="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:col-span-8">
          <Skeleton v-for="i in 6" :key="`sk-t-${i}`" class="h-14 w-full rounded-xl" />
        </div>
      </div>
      <div class="grid grid-cols-2 gap-4 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5">
        <Skeleton v-for="i in 5" :key="`sk-p-${i}`" class="aspect-square w-full rounded-2xl" />
      </div>
    </div>

    <!-- Error State -->
    <div
      v-else-if="error && likedTracks.length === 0 && playlists.length === 0"
      class="flex flex-col items-center justify-center gap-3 rounded-2xl bg-card p-8 text-center ring-1 ring-border/50"
    >
      <p class="text-sm text-muted-foreground">{{ error }}</p>
      <Button size="sm" variant="secondary" @click="loadHub(false)">
        {{ globalT('common.retry') }}
      </Button>
    </div>

    <!-- Clean Empty State -->
    <section
      v-else-if="isCompletelyEmpty"
      class="flex flex-col items-center justify-center gap-4 rounded-2xl bg-card px-6 py-12 text-center ring-1 ring-border/50"
    >
      <div class="flex size-12 items-center justify-center rounded-2xl bg-primary/12 text-primary">
        <LuDisc3 class="size-6" aria-hidden="true" />
      </div>
      <div class="space-y-1">
        <h3 class="text-base font-semibold text-foreground">{{ t('playlist.emptyPlaylists') }}</h3>
        <p class="max-w-sm text-xs text-muted-foreground">{{ t('playlist.createPlaylistHint') }}</p>
      </div>
      <div class="flex flex-wrap items-center justify-center gap-2">
        <Button size="sm" class="rounded-full px-4" @click="openCreatePlaylist">
          <LuPlus class="size-4 shrink-0" aria-hidden="true" />
          <span>{{ t('playlist.createBtn') }}</span>
        </Button>
        <Button size="sm" variant="secondary" class="rounded-full px-4" to="/music/explore">
          <LuCompass class="size-4 shrink-0" aria-hidden="true" />
          <span>{{ globalT('nav.explore') }}</span>
        </Button>
      </div>
    </section>

    <template v-else>
      <!-- SECTION 1: YesPlayMusic Signature Split Hero (我喜欢的音乐 + Quick Track Grid) -->
      <section class="grid grid-cols-1 gap-4 lg:grid-cols-12">
        <!-- Left: YesPlayMusic Tinted "我喜欢的音乐" Hero Card -->
        <div
          class="group relative flex min-h-[96px] flex-col justify-between overflow-hidden rounded-2xl bg-gradient-to-br from-primary/16 via-primary/8 to-card p-3.5 ring-1 ring-primary/20 transition-all hover:ring-primary/40 sm:min-h-[112px] sm:p-4 lg:col-span-4 lg:min-h-[128px] lg:self-start"
        >
          <RouterLink
            to="/music/playlist/liked"
            class="absolute inset-0 z-0 outline-none"
            :aria-label="t('playlist.likedTitle')"
          />

          <!-- Soft Lyric / Track Preview Mood Lines -->
          <div class="pointer-events-none relative z-10 space-y-0.5">
            <template v-if="heroPreviewLines.length > 0">
              <p
                v-for="(line, idx) in heroPreviewLines"
                :key="`mood-${idx}`"
                class="truncate text-[11.5px] leading-snug text-foreground/65"
              >
                {{ line }}
              </p>
            </template>
            <p v-else class="text-[11.5px] leading-snug text-foreground/60">
              {{ t('playlist.likedEmptyHint') }}
            </p>
          </div>

          <!-- Bottom Title + Iconic Circular Play FAB -->
          <div class="relative z-10 mt-3 flex items-center justify-between gap-2.5">
            <RouterLink to="/music/playlist/liked" class="min-w-0 flex-1 outline-none">
              <div class="flex items-center gap-1.5">
                <LuHeart class="size-3.5 shrink-0 fill-current text-rose-500" aria-hidden="true" />
                <h2 class="truncate text-[15px] font-bold tracking-tight text-foreground sm:text-base">
                  {{ t('playlist.likedTitle') }}
                </h2>
              </div>
              <p class="mt-0.5 text-[11.5px] font-medium text-muted-foreground tabular-nums">
                {{ t('common.tracksCount', { count: likedTracks.length }) }}
              </p>
            </RouterLink>

            <button
              type="button"
              class="flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-full bg-primary text-primary-foreground shadow-md transition-transform hover:scale-105 active:scale-95 sm:size-10"
              :title="t('common.playAllBtn')"
              :aria-label="t('common.playAllBtn')"
              @click.stop="playLikedAll"
            >
              <LuPlay class="ml-0.5 size-4 fill-current" aria-hidden="true" />
            </button>
          </div>
        </div>

        <!-- Right: YesPlayMusic 2-Column Compact Track Grid -->
        <div
          v-if="heroQuickTracks.length > 0"
          class="grid grid-cols-1 content-start gap-1.5 sm:grid-cols-2 lg:col-span-8"
        >
          <div
            v-for="(tr, idx) in heroQuickTracks"
            :key="`hq-${tr.id}`"
            class="group flex cursor-pointer items-center gap-2.5 rounded-xl px-2 py-1.5 transition-colors hover:bg-muted/75"
            :class="isCurrentTrack(tr) ? 'bg-primary/10' : ''"
            @click="playTrackFromList(heroQuickTracks, idx)"
          >
            <div class="relative size-11 shrink-0 overflow-hidden rounded-lg bg-muted shadow-2xs ring-1 ring-black/10">
              <MediaCoverImage
                :src="buildCoverUrl(tr.cover_key, 128)"
                :alt="tr.title"
                aspect-class="h-full w-full"
                rounded="rounded-lg"
                cover-style="plain"
                :fallback-icon="LuDisc3"
                fallback-icon-class="size-4 text-muted-foreground/50"
              />
              <div
                class="absolute inset-0 flex items-center justify-center bg-black/35 text-white transition-opacity"
                :class="
                  isCurrentTrack(tr)
                    ? 'opacity-100'
                    : 'opacity-0 group-hover:opacity-100'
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
              </div>
            </div>

            <div class="min-w-0 flex-1">
              <p
                class="truncate text-[13.5px] font-semibold leading-snug"
                :class="isCurrentTrack(tr) ? 'text-primary' : 'text-foreground'"
              >
                {{ tr.title }}
              </p>
              <p class="truncate text-xs text-muted-foreground">
                {{ tr.artist_name }}
              </p>
            </div>

            <button
              type="button"
              class="inline-flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-full transition-colors hover:bg-background/80"
              :class="
                tr.starred_at
                  ? 'text-rose-500'
                  : 'text-muted-foreground/60 sm:opacity-0 sm:group-hover:opacity-100'
              "
              :disabled="starringIds.has(tr.id)"
              @click.stop="handleToggleStar(tr)"
            >
              <LuHeart
                class="size-3.5"
                :class="tr.starred_at ? 'fill-current' : ''"
                aria-hidden="true"
              />
            </button>
          </div>
        </div>
      </section>

      <!-- SECTION 2: YesPlayMusic Editorial Playlist CoverRow Grid -->
      <section class="space-y-3.5">
        <div class="flex items-center justify-between gap-2">
          <h2 class="text-base font-bold tracking-tight text-foreground sm:text-lg">
            {{ t('nav.collections') }}
            <span v-if="filteredPlaylists.length > 0" class="ml-1 text-xs font-medium tabular-nums text-muted-foreground">
              {{ filteredPlaylists.length }}
            </span>
          </h2>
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

        <div
          v-if="filteredPlaylists.length > 0"
          class="grid grid-cols-2 gap-3.5 sm:grid-cols-3 sm:gap-5 md:grid-cols-4 lg:grid-cols-5"
        >
          <article
            v-for="pl in filteredPlaylists"
            :key="pl.id"
            class="group flex flex-col gap-2"
          >
            <div
              class="relative aspect-square w-full overflow-hidden rounded-2xl bg-muted shadow-xs ring-1 ring-black/10 transition-shadow duration-200 group-hover:shadow-lg"
            >
              <RouterLink
                :to="`/music/playlist/${encodeURIComponent(pl.id)}`"
                class="block h-full w-full outline-none"
              >
                <MediaCoverImage
                  :src="buildCoverUrl(pl.cover_key, 480)"
                  :alt="pl.name"
                  aspect-class="aspect-square"
                  rounded="rounded-2xl"
                  cover-style="plain"
                  :fallback-icon="LuListMusic"
                  fallback-icon-class="size-9 text-muted-foreground/45"
                  class="transition-transform duration-300 group-hover:scale-[1.03]"
                />
              </RouterLink>

              <!-- YesPlayMusic Centered Frosted Circular Play Button -->
              <button
                type="button"
                class="absolute right-2.5 bottom-2.5 flex size-10 cursor-pointer items-center justify-center rounded-full bg-background/85 text-foreground shadow-md backdrop-blur-md transition-all hover:scale-105 hover:bg-primary hover:text-primary-foreground sm:top-1/2 sm:left-1/2 sm:right-auto sm:bottom-auto sm:size-12 sm:-translate-x-1/2 sm:-translate-y-1/2 sm:opacity-0 sm:group-hover:opacity-100"
                :disabled="playingPlaylistId === pl.id"
                :title="t('common.playAllBtn')"
                @click.stop="handlePlayPlaylist(pl)"
              >
                <LuPlay class="ml-0.5 size-5 fill-current" aria-hidden="true" />
              </button>
            </div>

            <RouterLink
              :to="`/music/playlist/${encodeURIComponent(pl.id)}`"
              class="min-w-0 px-0.5 outline-none"
            >
              <p class="line-clamp-1 text-sm font-semibold text-foreground group-hover:text-primary">
                {{ pl.name }}
              </p>
              <p class="mt-0.5 truncate text-xs text-muted-foreground tabular-nums">
                {{ t('common.tracksCount', { count: pl.track_count }) }}
              </p>
            </RouterLink>
          </article>
        </div>

        <div
          v-else
          class="flex items-center justify-between gap-3 rounded-xl bg-muted/40 px-4 py-3.5 text-xs text-muted-foreground"
        >
          <span>{{ t('playlist.createPlaylistHint') }}</span>
          <Button size="xs" variant="secondary" class="shrink-0 rounded-full" @click="openCreatePlaylist">
            <LuPlus class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{{ t('playlist.createBtn') }}</span>
          </Button>
        </div>
      </section>

      <!-- SECTION 3: Latest Added Tracks (Compact 2-Column Grid) -->
      <section v-if="filteredLatestTracks.length > 0" class="space-y-3">
        <div class="flex items-center justify-between gap-2">
          <h2 class="text-base font-bold tracking-tight text-foreground sm:text-lg">
            {{ t('playlist.latestTitle') }}
          </h2>
          <button
            type="button"
            class="inline-flex cursor-pointer items-center gap-0.5 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground"
            @click="emit('open-tracks')"
          >
            <span>{{ t('common.tracksCount', { count: latestTotal }) }}</span>
            <LuChevronRight class="size-3.5" aria-hidden="true" />
          </button>
        </div>

        <div class="grid grid-cols-1 gap-1.5 sm:grid-cols-2 lg:grid-cols-3">
          <div
            v-for="(tr, idx) in filteredLatestTracks.slice(0, 9)"
            :key="`lat-${tr.id}`"
            class="group flex cursor-pointer items-center gap-2.5 rounded-xl px-2 py-1.5 transition-colors hover:bg-muted/75"
            :class="isCurrentTrack(tr) ? 'bg-primary/10' : ''"
            @click="playTrackFromList(filteredLatestTracks, idx)"
          >
            <div class="relative size-10 shrink-0 overflow-hidden rounded-lg bg-muted ring-1 ring-black/10">
              <MediaCoverImage
                :src="buildCoverUrl(tr.cover_key, 128)"
                :alt="tr.title"
                aspect-class="h-full w-full"
                rounded="rounded-lg"
                cover-style="plain"
                :fallback-icon="LuDisc3"
                fallback-icon-class="size-4 text-muted-foreground/50"
              />
            </div>
            <div class="min-w-0 flex-1">
              <p
                class="truncate text-[13px] font-medium"
                :class="isCurrentTrack(tr) ? 'text-primary' : 'text-foreground'"
              >
                {{ tr.title }}
              </p>
              <p class="truncate text-[11.5px] text-muted-foreground">
                {{ [tr.artist_name, tr.album_title].filter(Boolean).join(' · ') }}
              </p>
            </div>
            <button
              type="button"
              class="inline-flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-full transition-colors hover:bg-background/80"
              :class="
                tr.starred_at
                  ? 'text-rose-500'
                  : 'text-muted-foreground/60 sm:opacity-0 sm:group-hover:opacity-100'
              "
              :disabled="starringIds.has(tr.id)"
              @click.stop="handleToggleStar(tr)"
            >
              <LuHeart
                class="size-3.5"
                :class="tr.starred_at ? 'fill-current' : ''"
                aria-hidden="true"
              />
            </button>
          </div>
        </div>
      </section>
    </template>
  </div>
</template>
