<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { RouterLink } from 'vue-router'
import {
  LuChevronLeft,
  LuChevronRight,
  LuCloud,
  LuDatabase,
  LuDisc3,
  LuGlobe,
  LuPause,
  LuPlay,
  LuPlus,
  LuRefreshCw,
  LuSearch,
  LuSettings,
  LuShuffle,
  LuSparkles,
  LuStore,
  LuVolume2,
} from 'vue-icons-plus/lu'
import type { RemoteSourceSummaryDto } from '@/api/appHost'
import type { OnlineSourceSummaryDto } from '@/components/online-sources/types'
import { Button, Input, MediaCoverImage, Skeleton } from '@/components/ui'
import { api as musicApi, buildCoverUrl as buildMusicCoverUrl } from '@/domains/music/api'
import { usePlayerStore as useMusicPlayerStore } from '@/domains/music/player'
import type {
  AlbumDto,
  HomeOverviewDto as MusicHomeOverviewDto,
  TrackDto,
} from '@/domains/music/types'
import { libraryRoute } from '@/sources'
import { useAuthStore } from '@/stores/auth'
import { useSnackbarStore } from '@/stores/snackbar'
import type { CoreLibraryDto } from '@/types/api'
import { formatDuration } from '@/utils/format'

const props = defineProps<{
  loading: boolean
  error: string | null
  overview: MusicHomeOverviewDto | null
  refreshingRandom: boolean
  poolCovers: Readonly<Record<string, string | null>>
  onlineSources: readonly OnlineSourceSummaryDto[]
  remoteSources: readonly RemoteSourceSummaryDto[]
  poolLibraries: readonly CoreLibraryDto[]
  hasStoreSupport: boolean
}>()

const emit = defineEmits<{
  retry: []
  'refresh-random': []
  'quick-search': [keyword: string]
  'enter-plugin': [sourceId: string | null]
  'enter-remote': [sourceId: string | null]
  'enter-pool': [libraryId: string | null]
}>()

const { t } = useI18n()
const authStore = useAuthStore()
const musicPlayer = useMusicPlayerStore()
const snackbarStore = useSnackbarStore()

const quickSearchText = ref('')
const playingAlbumId = ref<string | null>(null)
const shelfRefs = new Map<string, HTMLElement>()

const enabledOnlineSources = computed(() => props.onlineSources.filter((s) => s.enabled))

const hasAnySources = computed(
  () =>
    props.poolLibraries.length > 0 ||
    props.remoteSources.length > 0 ||
    enabledOnlineSources.value.length > 0,
)

interface QuickPickItem {
  track: TrackDto
  progressPercent: number | null
}

const quickPickItems = computed<QuickPickItem[]>(() => {
  const ov = props.overview
  if (!ov) return []
  const seen = new Set<string>()
  const out: QuickPickItem[] = []

  for (const bm of ov.bookmarks) {
    if (seen.has(bm.track.id)) continue
    seen.add(bm.track.id)
    const posSecs = Math.max(0, Math.round(bm.position_ms / 1000))
    const dur = Math.max(1, bm.track.duration_secs || 1)
    const pct = Math.min(100, Math.round((posSecs / dur) * 100))
    out.push({ track: bm.track, progressPercent: pct > 0 ? pct : null })
    if (out.length >= 8) return out
  }

  for (const tr of ov.recent_played_tracks) {
    if (seen.has(tr.id)) continue
    seen.add(tr.id)
    out.push({ track: tr, progressPercent: null })
    if (out.length >= 8) return out
  }

  return out
})

const quickPickTracks = computed<TrackDto[]>(() => quickPickItems.value.map((item) => item.track))
const randomTracks = computed<TrackDto[]>(() => props.overview?.random_tracks ?? [])
const recentAlbums = computed<AlbumDto[]>(() => props.overview?.recent_added_albums ?? [])
const frequentAlbums = computed<AlbumDto[]>(() => props.overview?.frequent_albums ?? [])

const hasContent = computed(
  () =>
    quickPickItems.value.length > 0 ||
    randomTracks.value.length > 0 ||
    recentAlbums.value.length > 0 ||
    frequentAlbums.value.length > 0,
)

function isCurrentTrack(track: TrackDto): boolean {
  return musicPlayer.currentTrack?.kind === 'local' && musicPlayer.currentTrack.id === track.id
}

function playFromList(list: TrackDto[], index: number): void {
  const clicked = list[index]
  if (!clicked) return
  if (isCurrentTrack(clicked)) {
    void musicPlayer.togglePlay()
  } else {
    musicPlayer.playQueue(list, index)
  }
}

async function playAlbumDirect(album: AlbumDto): Promise<void> {
  if (playingAlbumId.value) return
  playingAlbumId.value = album.id
  try {
    const detail = await musicApi.getAlbum(album.id)
    if (detail.tracks.length > 0) {
      musicPlayer.playQueue(detail.tracks, 0)
    }
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    playingAlbumId.value = null
  }
}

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

function submitQuickSearch(): void {
  const q = quickSearchText.value.trim()
  if (!q) return
  emit('quick-search', q)
}
</script>

<template>
  <div class="space-y-6">
    <!-- 1. Music Search & Square-Cover Audio Source Strip -->
    <section class="space-y-3">
      <div class="flex flex-col gap-2.5 sm:flex-row sm:items-center sm:justify-between">
        <form
          v-if="hasAnySources"
          class="relative w-full sm:max-w-md"
          @submit.prevent="submitQuickSearch"
        >
          <LuSearch
            class="pointer-events-none absolute top-1/2 left-3.5 size-4 -translate-y-1/2 text-muted-foreground"
            aria-hidden="true"
          />
          <Input
            v-model="quickSearchText"
            type="search"
            :placeholder="t('domainUi.exploreMusicSearchPlaceholder')"
            class="h-10 rounded-full bg-card/80 pl-10 pr-4 text-sm shadow-xs ring-1 ring-border/50 focus-visible:ring-primary/60"
          />
        </form>

        <div class="flex items-center gap-2">
          <h2
            v-if="!hasAnySources"
            class="text-base font-semibold tracking-tight text-foreground sm:text-lg"
          >
            {{ t('domainUi.exploreMusicSourcesTitle') }}
          </h2>
          <RouterLink
            v-if="hasStoreSupport"
            to="/music/settings/store"
            class="inline-flex shrink-0 items-center gap-1.5 rounded-full bg-muted/60 px-3 py-1.5 text-xs font-medium text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
          >
            <LuStore class="size-3.5" aria-hidden="true" />
            <span>{{ t('settings.navDomainStore') }}</span>
          </RouterLink>
          <RouterLink
            to="/music/settings/sources"
            class="inline-flex shrink-0 items-center gap-1.5 rounded-full bg-muted/60 px-3 py-1.5 text-xs font-medium text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
          >
            <LuSettings class="size-3.5" aria-hidden="true" />
            <span>{{ t('domainUi.manageSourcesEntry') }}</span>
          </RouterLink>
        </div>
      </div>

      <div v-if="hasAnySources" class="space-y-2">
        <h2 class="text-xs font-semibold uppercase tracking-wider text-muted-foreground">
          {{ t('domainUi.exploreMusicSourcesTitle') }}
        </h2>

        <div
          class="-mx-4 flex snap-x snap-mandatory gap-2.5 overflow-x-auto px-4 pb-1 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:flex-wrap sm:overflow-visible sm:px-0 [&::-webkit-scrollbar]:hidden"
        >
          <!-- Mounted Local Music Libraries (1:1 Square Cover Tile — no 16:9 crop!) -->
          <button
            v-for="lib in poolLibraries"
            :key="`pool-${lib.id}`"
            type="button"
            class="group flex shrink-0 cursor-pointer snap-start items-center gap-3 rounded-xl bg-card/85 p-2 pr-3.5 text-left shadow-xs ring-1 ring-border/50 transition-all hover:bg-card hover:ring-primary/40 hover:shadow-sm"
            @click="emit('enter-pool', lib.id)"
          >
            <div class="size-12 shrink-0 overflow-hidden rounded-lg bg-muted shadow-xs ring-1 ring-black/10">
              <MediaCoverImage
                :src="poolCovers[lib.id] ?? null"
                :alt="lib.name"
                aspect-class="aspect-square h-full w-full"
                rounded="rounded-lg"
                cover-style="plain"
                :fallback-icon="LuDisc3"
                fallback-icon-class="size-5 text-emerald-500/60"
              />
            </div>
            <div class="min-w-0">
              <p class="max-w-36 truncate text-[13px] font-semibold text-foreground group-hover:text-primary">
                {{ lib.name }}
              </p>
              <p class="mt-0.5 text-[11px] text-muted-foreground">
                {{
                  lib.item_count > 0
                    ? t('domainUi.exploreMusicCount', { count: lib.item_count })
                    : t('domainUi.exploreLocalLibraryBadge')
                }}
              </p>
            </div>
          </button>

          <!-- Remote Subsonic Servers -->
          <button
            v-for="srv in remoteSources"
            :key="`remote-${srv.id}`"
            type="button"
            class="group flex shrink-0 cursor-pointer snap-start items-center gap-2.5 rounded-xl bg-card/85 px-3.5 py-2.5 text-left shadow-xs ring-1 ring-border/50 transition-all hover:bg-card hover:ring-primary/40 hover:shadow-sm"
            @click="emit('enter-remote', srv.id)"
          >
            <span
              class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-emerald-500/12 text-emerald-600 dark:text-emerald-400"
            >
              <LuCloud class="size-4" aria-hidden="true" />
            </span>
            <div class="min-w-0 pr-1">
              <p class="max-w-36 truncate text-[13px] font-medium text-foreground group-hover:text-primary">
                {{ srv.name }}
              </p>
              <p class="font-mono text-[10px] uppercase text-muted-foreground">
                {{ srv.protocol }}
              </p>
            </div>
          </button>

          <!-- Aggregate All Online Music Sources -->
          <button
            v-if="enabledOnlineSources.length > 1"
            type="button"
            class="group flex shrink-0 cursor-pointer snap-start items-center gap-2.5 rounded-xl bg-primary/8 px-3.5 py-2.5 text-left ring-1 ring-primary/20 transition-all hover:bg-primary/14 hover:ring-primary/40"
            @click="emit('enter-plugin', null)"
          >
            <span
              class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/15 text-primary"
            >
              <LuGlobe class="size-4" aria-hidden="true" />
            </span>
            <div class="min-w-0 pr-1">
              <p class="truncate text-[13px] font-medium text-foreground group-hover:text-primary">
                {{ t('domainUi.exploreAllOnlinePill') }}
              </p>
              <p class="text-[11px] tabular-nums text-muted-foreground">
                {{ enabledOnlineSources.length }}
              </p>
            </div>
          </button>

          <!-- Individual Enabled Music Plugins -->
          <button
            v-for="src in enabledOnlineSources"
            :key="`src-${src.id}`"
            type="button"
            class="group flex shrink-0 cursor-pointer snap-start items-center gap-2.5 rounded-xl bg-card/85 px-3.5 py-2.5 text-left shadow-xs ring-1 ring-border/50 transition-all hover:bg-card hover:ring-primary/40 hover:shadow-sm"
            @click="emit('enter-plugin', src.id)"
          >
            <span
              class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground transition-colors group-hover:bg-primary/12 group-hover:text-primary"
            >
              <LuSparkles class="size-4" aria-hidden="true" />
            </span>
            <div class="min-w-0 pr-1">
              <p class="max-w-36 truncate text-[13px] font-medium text-foreground group-hover:text-primary">
                {{ src.name }}
              </p>
              <p v-if="src.group_name" class="max-w-32 truncate text-[11px] text-muted-foreground">
                {{ src.group_name }}
              </p>
            </div>
          </button>
        </div>
      </div>

      <!-- Compact Setup Buttons when No Audio Sources Yet -->
      <div v-else class="flex flex-wrap gap-2.5">
        <RouterLink
          v-if="authStore.isAdmin"
          to="/music/settings/libraries"
          class="group flex items-center gap-2.5 rounded-xl border border-dashed border-border/80 bg-card/50 px-4 py-3 text-sm font-medium text-muted-foreground transition-colors hover:border-primary/50 hover:bg-muted/50 hover:text-primary"
        >
          <LuPlus class="size-4" aria-hidden="true" />
          <span>{{ t('domainUi.addLibraryBtn') }}</span>
        </RouterLink>
        <RouterLink
          v-if="hasStoreSupport"
          to="/music/settings/store"
          class="group flex items-center gap-2.5 rounded-xl border border-dashed border-border/80 bg-card/50 px-4 py-3 text-sm font-medium text-muted-foreground transition-colors hover:border-primary/50 hover:bg-muted/50 hover:text-primary"
        >
          <LuStore class="size-4" aria-hidden="true" />
          <span>{{ t('settings.navDomainStore') }}</span>
        </RouterLink>
      </div>
    </section>

    <!-- Loading Skeleton -->
    <div v-if="loading && !overview" class="space-y-6">
      <div class="space-y-2.5">
        <Skeleton class="h-5 w-24 rounded-md" />
        <div class="grid grid-cols-1 gap-2 sm:grid-cols-2">
          <Skeleton v-for="i in 6" :key="`sk-qp-${i}`" class="h-15 w-full rounded-xl" />
        </div>
      </div>
      <div class="space-y-2.5">
        <Skeleton class="h-5 w-24 rounded-md" />
        <div class="flex gap-3.5 overflow-hidden">
          <Skeleton v-for="i in 6" :key="`sk-alb-${i}`" class="aspect-square w-32 shrink-0 rounded-xl sm:w-36" />
        </div>
      </div>
    </div>

    <!-- Error State -->
    <div
      v-else-if="error && !overview"
      class="flex flex-col items-center justify-center gap-3 rounded-2xl bg-card/70 px-6 py-10 text-center ring-1 ring-border/50"
    >
      <p class="text-sm text-muted-foreground">{{ error }}</p>
      <Button size="sm" variant="secondary" @click="emit('retry')">
        {{ t('common.retry') }}
      </Button>
    </div>

    <template v-else>
      <!-- 2. Quick Picks — 2-Column Instant-Play Track Grid (YouTube Music / Spotify style) -->
      <section v-if="quickPickItems.length > 0" class="space-y-3">
        <div class="flex items-center justify-between gap-3">
          <div class="flex min-w-0 items-center gap-2">
            <h2 class="truncate text-base font-semibold tracking-tight text-foreground sm:text-lg">
              {{ t('domainUi.exploreMusicQuickPicksTitle') }}
            </h2>
            <RouterLink
              :to="libraryRoute('music', { view: 'tracks' })"
              class="inline-flex shrink-0 items-center gap-0.5 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground"
            >
              <span>{{ t('domainUi.exploreViewAll') }}</span>
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </RouterLink>
          </div>
          <Button
            size="xs"
            variant="secondary"
            class="h-7 rounded-full px-3 text-xs"
            @click="musicPlayer.playQueue(quickPickTracks, 0)"
          >
            <LuPlay class="size-3 fill-current" aria-hidden="true" />
            <span>{{ t('domainUi.explorePlayAll') }}</span>
          </Button>
        </div>

        <div class="grid grid-cols-1 gap-2 sm:grid-cols-2">
          <button
            v-for="(item, idx) in quickPickItems"
            :key="`qp-${item.track.id}`"
            type="button"
            class="group relative flex cursor-pointer items-center gap-3 overflow-hidden rounded-xl bg-card/80 p-2 pr-3 text-left ring-1 ring-border/40 transition-all hover:bg-muted/80 hover:ring-border"
            :class="isCurrentTrack(item.track) ? 'bg-secondary/45 ring-primary/35' : ''"
            @click="playFromList(quickPickTracks, idx)"
          >
            <div class="relative size-11 shrink-0 overflow-hidden rounded-lg bg-muted">
              <MediaCoverImage
                :src="item.track.cover_key ? buildMusicCoverUrl(item.track.id, 128) : null"
                :alt="item.track.title"
                aspect-class="aspect-square h-full w-full"
                rounded="rounded-lg"
                cover-style="plain"
                :fallback-icon="LuDisc3"
                fallback-icon-class="size-4 text-muted-foreground/60"
              />
              <span
                class="absolute inset-0 flex items-center justify-center rounded-lg bg-black/45 text-white transition-opacity"
                :class="
                  isCurrentTrack(item.track)
                    ? 'opacity-100'
                    : 'opacity-0 group-hover:opacity-100'
                "
              >
                <LuPause
                  v-if="isCurrentTrack(item.track) && musicPlayer.isPlaying"
                  class="size-4 fill-current"
                  aria-hidden="true"
                />
                <LuVolume2
                  v-else-if="isCurrentTrack(item.track)"
                  class="size-4"
                  aria-hidden="true"
                />
                <LuPlay v-else class="ml-0.5 size-4 fill-current" aria-hidden="true" />
              </span>
            </div>

            <div class="min-w-0 flex-1">
              <p
                class="truncate text-[13px] font-medium transition-colors group-hover:text-primary"
                :class="isCurrentTrack(item.track) ? 'text-primary' : 'text-foreground'"
              >
                {{ item.track.title }}
              </p>
              <p class="truncate text-[11px] text-muted-foreground">
                {{ [item.track.artist_name, item.track.album_title].filter(Boolean).join(' · ') }}
              </p>
            </div>

            <span
              v-if="item.track.duration_secs > 0"
              class="shrink-0 font-mono text-[11px] tabular-nums text-muted-foreground"
            >
              {{ formatDuration(item.track.duration_secs) }}
            </span>

            <!-- Optional Bookmark Resume Progress Bar -->
            <div
              v-if="item.progressPercent != null"
              class="pointer-events-none absolute right-2 bottom-0 left-2 h-0.5 overflow-hidden rounded-full bg-muted"
            >
              <div
                class="h-full rounded-full bg-primary"
                :style="{ width: `${item.progressPercent}%` }"
              />
            </div>
          </button>
        </div>
      </section>

      <!-- 3. Random Discovery — Square Track Shelf with In-Place Refresh -->
      <section v-if="randomTracks.length > 0" class="space-y-3">
        <div class="flex items-center justify-between gap-3">
          <div class="flex min-w-0 items-center gap-2">
            <h2 class="truncate text-base font-semibold tracking-tight text-foreground sm:text-lg">
              {{ t('domainUi.exploreMusicRandomTitle') }}
            </h2>
          </div>

          <div class="flex shrink-0 items-center gap-1.5">
            <Button
              size="xs"
              variant="ghost"
              class="h-7 rounded-full px-2.5 text-xs"
              :disabled="refreshingRandom"
              @click="emit('refresh-random')"
            >
              <LuRefreshCw
                class="size-3.5"
                :class="refreshingRandom ? 'animate-spin' : ''"
                aria-hidden="true"
              />
              <span>{{ t('domainUi.exploreMusicRefreshRandom') }}</span>
            </Button>
            <Button
              size="xs"
              variant="secondary"
              class="h-7 rounded-full px-2.5 text-xs"
              @click="musicPlayer.shuffleAndPlay(randomTracks)"
            >
              <LuShuffle class="size-3" aria-hidden="true" />
              <span>{{ t('domainUi.explorePlayAll') }}</span>
            </Button>
            <div v-if="randomTracks.length > 4" class="hidden items-center gap-1 sm:flex">
              <button
                type="button"
                :aria-label="t('domainUi.exploreScrollLeft')"
                class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                @click="scrollShelf('music-random', -1)"
              >
                <LuChevronLeft class="size-3.5" aria-hidden="true" />
              </button>
              <button
                type="button"
                :aria-label="t('domainUi.exploreScrollRight')"
                class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                @click="scrollShelf('music-random', 1)"
              >
                <LuChevronRight class="size-3.5" aria-hidden="true" />
              </button>
            </div>
          </div>
        </div>

        <div
          :ref="(el) => setShelfRef('music-random', el)"
          class="-mx-4 flex snap-x snap-mandatory gap-3 overflow-x-auto px-4 pb-1.5 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:gap-3.5 sm:px-0 [&::-webkit-scrollbar]:hidden"
        >
          <button
            v-for="(tr, idx) in randomTracks"
            :key="`rnd-${tr.id}`"
            type="button"
            class="group flex w-32 shrink-0 cursor-pointer snap-start flex-col gap-1.5 text-left outline-none sm:w-36 md:w-40"
            @click="playFromList(randomTracks, idx)"
          >
            <div
              class="relative aspect-square w-full overflow-hidden rounded-xl bg-muted shadow-xs ring-1 ring-border/40 transition-shadow duration-200 group-hover:shadow-md"
            >
              <MediaCoverImage
                :src="tr.cover_key ? buildMusicCoverUrl(tr.id, 360) : null"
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
                <span
                  class="pointer-events-none absolute right-2 bottom-2 flex size-9 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-md transition-all duration-200"
                  :class="
                    isCurrentTrack(tr)
                      ? 'translate-y-0 opacity-100'
                      : 'translate-y-1 opacity-0 group-hover:translate-y-0 group-hover:opacity-100'
                  "
                >
                  <LuPause
                    v-if="isCurrentTrack(tr) && musicPlayer.isPlaying"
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
                {{ tr.artist_name || tr.album_title }}
              </p>
            </div>
          </button>
        </div>
      </section>

      <!-- 4. Latest Albums — 1:1 Record Sleeve Shelf -->
      <section v-if="recentAlbums.length > 0" class="space-y-3">
        <div class="flex items-center justify-between gap-3">
          <div class="flex min-w-0 items-center gap-2">
            <h2 class="truncate text-base font-semibold tracking-tight text-foreground sm:text-lg">
              {{ t('domainUi.exploreMusicLatestAlbumsTitle') }}
            </h2>
            <RouterLink
              :to="libraryRoute('music', { view: 'albums' })"
              class="inline-flex shrink-0 items-center gap-0.5 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground"
            >
              <span>{{ t('domainUi.exploreViewAll') }}</span>
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </RouterLink>
          </div>
          <div v-if="recentAlbums.length > 4" class="hidden items-center gap-1 sm:flex">
            <button
              type="button"
              :aria-label="t('domainUi.exploreScrollLeft')"
              class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
              @click="scrollShelf('music-recent-albums', -1)"
            >
              <LuChevronLeft class="size-3.5" aria-hidden="true" />
            </button>
            <button
              type="button"
              :aria-label="t('domainUi.exploreScrollRight')"
              class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
              @click="scrollShelf('music-recent-albums', 1)"
            >
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </button>
          </div>
        </div>

        <div
          :ref="(el) => setShelfRef('music-recent-albums', el)"
          class="-mx-4 flex snap-x snap-mandatory gap-3 overflow-x-auto px-4 pb-1.5 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:gap-3.5 sm:px-0 [&::-webkit-scrollbar]:hidden"
        >
          <div
            v-for="alb in recentAlbums"
            :key="`alb-${alb.id}`"
            class="group flex w-32 shrink-0 snap-start flex-col gap-1.5 sm:w-36 md:w-40"
          >
            <RouterLink
              :to="{ path: `/music/item/${encodeURIComponent(alb.id)}` }"
              class="relative aspect-square w-full overflow-hidden rounded-xl bg-muted shadow-xs ring-1 ring-border/40 transition-shadow duration-200 group-hover:shadow-md"
            >
              <MediaCoverImage
                :src="alb.cover_key ? buildMusicCoverUrl(alb.id, 400) : null"
                :alt="alb.title"
                aspect-class="aspect-square"
                rounded="rounded-xl"
                cover-style="plain"
                :fallback-icon="LuDisc3"
                class="transition-transform duration-300 group-hover:scale-[1.03]"
              >
                <button
                  type="button"
                  :disabled="playingAlbumId === alb.id"
                  :aria-label="t('domainUi.explorePlayAll')"
                  class="absolute right-2 bottom-2 flex size-9 cursor-pointer items-center justify-center rounded-full bg-primary text-primary-foreground opacity-0 shadow-md transition-all duration-200 group-hover:opacity-100"
                  @click.prevent.stop="playAlbumDirect(alb)"
                >
                  <LuPlay class="ml-0.5 size-4 fill-current" aria-hidden="true" />
                </button>
              </MediaCoverImage>
            </RouterLink>
            <RouterLink
              :to="{ path: `/music/item/${encodeURIComponent(alb.id)}` }"
              class="min-w-0 space-y-0.5 px-0.5"
            >
              <p
                class="truncate text-[13px] font-medium text-foreground transition-colors group-hover:text-primary"
              >
                {{ alb.title }}
              </p>
              <p class="truncate text-[11px] text-muted-foreground">
                {{ [alb.album_artist_name, alb.year ? String(alb.year) : ''].filter(Boolean).join(' · ') }}
              </p>
            </RouterLink>
          </div>
        </div>
      </section>

      <!-- 5. Frequently Played Albums -->
      <section v-if="frequentAlbums.length > 0" class="space-y-3">
        <div class="flex items-center justify-between gap-3">
          <div class="flex min-w-0 items-center gap-2">
            <h2 class="truncate text-base font-semibold tracking-tight text-foreground sm:text-lg">
              {{ t('domainUi.exploreMusicFrequentAlbumsTitle') }}
            </h2>
            <RouterLink
              :to="libraryRoute('music', { view: 'albums', sort: 'frequent' })"
              class="inline-flex shrink-0 items-center gap-0.5 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground"
            >
              <span>{{ t('domainUi.exploreViewAll') }}</span>
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </RouterLink>
          </div>
          <div v-if="frequentAlbums.length > 4" class="hidden items-center gap-1 sm:flex">
            <button
              type="button"
              :aria-label="t('domainUi.exploreScrollLeft')"
              class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
              @click="scrollShelf('music-freq-albums', -1)"
            >
              <LuChevronLeft class="size-3.5" aria-hidden="true" />
            </button>
            <button
              type="button"
              :aria-label="t('domainUi.exploreScrollRight')"
              class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
              @click="scrollShelf('music-freq-albums', 1)"
            >
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </button>
          </div>
        </div>

        <div
          :ref="(el) => setShelfRef('music-freq-albums', el)"
          class="-mx-4 flex snap-x snap-mandatory gap-3 overflow-x-auto px-4 pb-1.5 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:gap-3.5 sm:px-0 [&::-webkit-scrollbar]:hidden"
        >
          <div
            v-for="alb in frequentAlbums"
            :key="`freq-${alb.id}`"
            class="group flex w-32 shrink-0 snap-start flex-col gap-1.5 sm:w-36 md:w-40"
          >
            <RouterLink
              :to="{ path: `/music/item/${encodeURIComponent(alb.id)}` }"
              class="relative aspect-square w-full overflow-hidden rounded-xl bg-muted shadow-xs ring-1 ring-border/40 transition-shadow duration-200 group-hover:shadow-md"
            >
              <MediaCoverImage
                :src="alb.cover_key ? buildMusicCoverUrl(alb.id, 400) : null"
                :alt="alb.title"
                aspect-class="aspect-square"
                rounded="rounded-xl"
                cover-style="plain"
                :fallback-icon="LuDisc3"
                class="transition-transform duration-300 group-hover:scale-[1.03]"
              >
                <button
                  type="button"
                  :disabled="playingAlbumId === alb.id"
                  :aria-label="t('domainUi.explorePlayAll')"
                  class="absolute right-2 bottom-2 flex size-9 cursor-pointer items-center justify-center rounded-full bg-primary text-primary-foreground opacity-0 shadow-md transition-all duration-200 group-hover:opacity-100"
                  @click.prevent.stop="playAlbumDirect(alb)"
                >
                  <LuPlay class="ml-0.5 size-4 fill-current" aria-hidden="true" />
                </button>
              </MediaCoverImage>
            </RouterLink>
            <RouterLink
              :to="{ path: `/music/item/${encodeURIComponent(alb.id)}` }"
              class="min-w-0 space-y-0.5 px-0.5"
            >
              <p
                class="truncate text-[13px] font-medium text-foreground transition-colors group-hover:text-primary"
              >
                {{ alb.title }}
              </p>
              <p class="truncate text-[11px] text-muted-foreground">
                {{ [alb.album_artist_name, alb.year ? String(alb.year) : ''].filter(Boolean).join(' · ') }}
              </p>
            </RouterLink>
          </div>
        </div>
      </section>

      <!-- Compact Empty State -->
      <section
        v-if="!hasContent"
        class="flex flex-col items-center justify-between gap-4 rounded-2xl bg-card/70 px-5 py-6 text-center ring-1 ring-border/50 sm:flex-row sm:text-left"
      >
        <div class="flex flex-col items-center gap-3 sm:flex-row">
          <div class="flex size-11 shrink-0 items-center justify-center rounded-xl bg-emerald-500/12 text-emerald-600 dark:text-emerald-400">
            <LuDisc3 class="size-5" aria-hidden="true" />
          </div>
          <div class="space-y-0.5">
            <h3 class="text-sm font-semibold text-foreground">
              {{ t('domainUi.emptyDomainTitle', { domain: t('app.domains.music') }) }}
            </h3>
            <p class="text-xs text-muted-foreground">
              {{ authStore.isAdmin ? t('domainUi.emptyAdminDesc') : t('domainUi.emptyMemberDesc') }}
            </p>
          </div>
        </div>
        <div class="flex shrink-0 flex-wrap items-center gap-2">
          <Button
            v-if="poolLibraries.length > 0"
            size="sm"
            class="rounded-full px-4"
            @click="emit('enter-pool', null)"
          >
            <LuDatabase class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{{ t('domainUi.browsePoolBtn') }}</span>
          </Button>
          <Button
            v-if="authStore.isAdmin"
            size="sm"
            variant="outline"
            class="rounded-full px-4"
            to="/music/settings/libraries"
          >
            <span>{{ t('domainUi.addLibraryBtn') }}</span>
          </Button>
        </div>
      </section>
    </template>
  </div>
</template>
