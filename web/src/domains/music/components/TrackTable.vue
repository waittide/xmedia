<script setup lang="ts">
import { computed, ref } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  LuCloud,
  LuDisc3,
  LuDownload,
  LuHeart,
  LuListMusic,
  LuListPlus,
  LuLoader2,
  LuMoreHorizontal,
  LuPause,
  LuPlay,
  LuTag,
  LuTrash2,
  LuUploadCloud,
  LuVolume2,
  LuX,
} from 'vue-icons-plus/lu'
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
  MediaCoverImage,
} from '@/components/ui'
import { usePushMediaToSync } from '@/composables/usePushMediaToSync'
import { useAuthStore } from '@/stores/auth'
import { useClientTransfersStore } from '@/stores/clientTransfers'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import { formatTime as formatDuration } from '@/utils/format'
import { api, buildCoverUrl } from '../api'
import { downloadLocalTrack } from '../download'
import { useMusicI18n as useI18n } from '../i18n'
import { onlineMusicApi } from '../onlineApi'
import { usePlayerStore } from '../player'
import { useMusicStore } from '../store'
import type { TrackDto } from '../types'
import AddToPlaylistSheet from './AddToPlaylistSheet.vue'

const MAX_INLINE_TAGS = 2

const props = withDefaults(
  defineProps<{
    tracks: TrackDto[]
    showAlbum?: boolean
    showCover?: boolean
    /** Render inline disc header rows when tracks span multiple discs while keeping a single unified queue. */
    groupByDisc?: boolean
    /** Show a "Remove from playlist" action inside the row overflow menu. */
    removable?: boolean
  }>(),
  {
    showAlbum: true,
    showCover: true,
    groupByDisc: false,
    removable: false,
  },
)

const emit = defineEmits<{
  'tags-updated': [payload: { trackId: string; tags: string[] }]
  'star-toggled': [payload: { track: TrackDto; starred: boolean }]
  'remove-track': [payload: { track: TrackDto; index: number }]
}>()

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const router = useRouter()
const authStore = useAuthStore()
const playerStore = usePlayerStore()
const musicStore = useMusicStore()
const dialogStore = useDialogStore()
const snackbarStore = useSnackbarStore()
const clientTransfers = useClientTransfersStore()
const {
  showPushAction,
  canPushMedia,
  pushMenuLabel,
  isPushing: isPushingSync,
  pushMedia: pushMediaToSync,
} = usePushMediaToSync()
const cachingTrackIds = ref<Set<string>>(new Set())
const downloadingTrackIds = ref<Set<string>>(new Set())
const starringTrackIds = ref<Set<string>>(new Set())
const cachedTrackOverrides = ref<Record<string, boolean>>({})
const addToPlaylistTarget = ref<TrackDto | null>(null)

async function handleToggleStar(track: TrackDto): Promise<void> {
  if (starringTrackIds.value.has(track.id)) return
  const next = new Set(starringTrackIds.value)
  next.add(track.id)
  starringTrackIds.value = next
  try {
    const starred = await musicStore.toggleTrackStar(track)
    emit('star-toggled', { track, starred })
    snackbarStore.show(starred ? t('playlist.likedToast') : t('playlist.unlikedToast'))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    const done = new Set(starringTrackIds.value)
    done.delete(track.id)
    starringTrackIds.value = done
  }
}

function openAddToPlaylist(track: TrackDto): void {
  addToPlaylistTarget.value = track
}

function isTrackedCached(tr: TrackDto): boolean {
  return Boolean(cachedTrackOverrides.value[tr.id] || tr.online_tracking?.cached)
}

type TableEntry =
  | { kind: 'disc'; disc: number }
  | { kind: 'track'; track: TrackDto; index: number }

const tableEntries = computed<TableEntry[]>(() => {
  if (!props.groupByDisc) {
    return props.tracks.map((track, index) => ({ kind: 'track', track, index }))
  }
  const discNums = new Set(props.tracks.map((tr) => tr.disc_number ?? 1))
  if (discNums.size <= 1) {
    return props.tracks.map((track, index) => ({ kind: 'track', track, index }))
  }
  const out: TableEntry[] = []
  let prevDisc: number | null = null
  props.tracks.forEach((track, index) => {
    const disc = track.disc_number ?? 1
    if (disc !== prevDisc) {
      out.push({ kind: 'disc', disc })
      prevDisc = disc
    }
    out.push({ kind: 'track', track, index })
  })
  return out
})

function isCurrentTrack(tr: TrackDto): boolean {
  return playerStore.currentTrack?.kind === 'local' && playerStore.currentTrack.id === tr.id
}

function formatQuality(tr: TrackDto): string {
  const fmt = tr.format.toUpperCase()
  if (tr.bit_depth && tr.sample_rate_hz) {
    return `${fmt} ${tr.bit_depth}/${Math.round(tr.sample_rate_hz / 1000)}k`
  }
  if (tr.bit_rate_kbps) {
    return `${fmt} ${tr.bit_rate_kbps}k`
  }
  return fmt
}

function visibleTags(tr: TrackDto): string[] {
  return (tr.tags ?? []).slice(0, MAX_INLINE_TAGS)
}

function overflowTagCount(tr: TrackDto): number {
  return Math.max(0, (tr.tags?.length ?? 0) - MAX_INLINE_TAGS)
}

function handlePlayRow(idx: number): void {
  const clicked = props.tracks[idx]
  if (!clicked) return
  if (isCurrentTrack(clicked)) {
    void playerStore.togglePlay()
  } else {
    playerStore.playQueue(props.tracks, idx)
  }
}

function handleEnqueueNext(track: TrackDto): void {
  playerStore.enqueueNext(track)
  snackbarStore.show(t('online.playNextToast'))
}

async function editTrackTags(track: TrackDto): Promise<void> {
  const raw = await dialogStore.prompt({
    title: globalT('musicTags.editPromptTitle'),
    message: globalT('musicTags.editPromptMessage'),
    placeholder: globalT('musicTags.editPlaceholder'),
    initialValue: (track.tags ?? []).join(', '),
  })
  if (raw === null) return
  const nextTags = raw
    .split(/[,，]/)
    .map((s) => s.trim())
    .filter(Boolean)
  try {
    const updated = await api.setTrackTags(track.id, nextTags)
    emit('tags-updated', { trackId: track.id, tags: updated.tags })
    musicStore.bumpCatalogVersion()
    await musicStore.refreshSidebar()
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function confirmUnbindTrack(track: TrackDto): Promise<void> {
  const confirmed = await dialogStore.confirm({
    title: globalT('pool.unbindConfirmTitle'),
    message: track.online_tracking
      ? globalT('pool.unbindOnlineConfirmMessage', { title: track.title })
      : globalT('pool.unbindConfirmMessage', { title: track.title }),
    confirmText: globalT('pool.unbindBtn'),
    danger: true,
  })
  if (!confirmed) return
  try {
    await api.unbindItem(track.id)
    playerStore.removeByTrackId(track.id)
    musicStore.bumpCatalogVersion()
    await musicStore.refreshSidebar()
    snackbarStore.show({ message: globalT('pool.unboundToast') })
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function confirmDeleteTrack(track: TrackDto): Promise<void> {
  const confirmed = await dialogStore.confirm({
    title: t('common.deleteTrackConfirmTitle'),
    message: t('common.deleteTrackConfirm', { title: track.title }),
    danger: true,
  })
  if (!confirmed) return
  try {
    await api.deleteTrack(track.id)
    playerStore.removeByTrackId(track.id)
    musicStore.bumpCatalogVersion()
    await musicStore.refreshSidebar()
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function handleCacheTrackedTrack(track: TrackDto): Promise<void> {
  if (cachingTrackIds.value.has(track.id)) return
  const next = new Set(cachingTrackIds.value)
  next.add(track.id)
  cachingTrackIds.value = next
  snackbarStore.show(t('online.cachingTrackToast', { title: track.title }))
  try {
    await clientTransfers.trackAsyncTask({
      domain: 'music',
      kind: 'cache',
      title: track.title,
      stageText: globalT('transfers.statusCaching'),
      run: async () => {
        await onlineMusicApi.cacheTrackedTrack(track.id)
      },
    })
    cachedTrackOverrides.value = { ...cachedTrackOverrides.value, [track.id]: true }
    musicStore.bumpCatalogVersion()
    void musicStore.refreshSidebar()
    snackbarStore.show(t('online.trackCachedToast', { title: track.title }))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    const done = new Set(cachingTrackIds.value)
    done.delete(track.id)
    cachingTrackIds.value = done
  }
}

async function handleDownloadLocalTrack(track: TrackDto): Promise<void> {
  if (downloadingTrackIds.value.has(track.id)) return
  const next = new Set(downloadingTrackIds.value)
  next.add(track.id)
  downloadingTrackIds.value = next
  snackbarStore.show(t('online.downloadStartedToast', { title: track.title }))
  try {
    await downloadLocalTrack(track.id, {
      title: track.title,
      artist: track.artist_name,
      format: track.format,
    })
    snackbarStore.show(globalT('transfers.downloadCompletedToast', { title: track.title }))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    const done = new Set(downloadingTrackIds.value)
    done.delete(track.id)
    downloadingTrackIds.value = done
  }
}
</script>

<template><div class="divide-y divide-border/20 overflow-hidden rounded-lg bg-card">
    <template
      v-for="entry in tableEntries"
      :key="entry.kind === 'disc' ? `disc-${entry.disc}` : `${entry.track.id}-${entry.index}`"
    >
      <div
        v-if="entry.kind === 'disc'"
        class="text-xs font-medium bg-muted/60 px-4 py-2 text-primary"
      >
        {{ t('catalog.discHeader', { disc: entry.disc }) }}
      </div><div
        v-else
        class="group flex cursor-pointer items-center gap-2 px-2 py-2.5 transition-colors duration-150 hover:bg-muted sm:gap-3 sm:px-3.5"
        :class="isCurrentTrack(entry.track) ? 'bg-secondary/45' : ''"
        @click="handlePlayRow(entry.index)"
      >
        <!-- Leading Cover with Overlay Play Indicator (or Track Number inside Album Detail) --><button
          v-if="showCover"
          type="button"
          :aria-label="
            isCurrentTrack(entry.track) && playerStore.isPlaying
              ? t('player.pause')
              : t('player.play')
          "
          class="relative h-11 w-11 shrink-0 cursor-pointer overflow-hidden rounded-md bg-muted outline-none focus-visible:ring-2 focus-visible:ring-primary"
          @click.stop="handlePlayRow(entry.index)"
        >
          <MediaCoverImage
            :src="entry.track.cover_key ? buildCoverUrl(entry.track.id, 96) : null"
            :alt="entry.track.title"
            aspect-class="h-full w-full"
            rounded="rounded-md"
            bg-class="bg-muted"
            :fallback-icon="LuDisc3"
            fallback-icon-class="h-4 w-4 text-muted-foreground/60"
          /><span
            class="absolute inset-0 flex items-center justify-center rounded-md bg-black/45 text-white transition-opacity duration-150"
            :class="isCurrentTrack(entry.track) ? 'opacity-100' : 'opacity-0 group-focus-within:opacity-100 group-hover:opacity-100'"
          >
            <LuPause
              v-if="isCurrentTrack(entry.track) && playerStore.isPlaying"
              class="h-4 w-4"
              aria-hidden="true"
            /><LuVolume2
              v-else-if="isCurrentTrack(entry.track)"
              class="h-4 w-4"
              aria-hidden="true"
            /><LuPlay v-else class="ml-0.5 h-4 w-4 fill-current" aria-hidden="true" />
          </span>
        </button><button
          v-else
          type="button"
          :aria-label="
            isCurrentTrack(entry.track) && playerStore.isPlaying
              ? t('player.pause')
              : t('player.play')
          "
          class="inline-flex size-8 pointer-coarse:size-10 shrink-0 cursor-pointer items-center justify-center rounded-full"
          @click.stop="handlePlayRow(entry.index)"
        >
          <LuPause
            v-if="isCurrentTrack(entry.track) && playerStore.isPlaying"
            class="h-4 w-4 text-primary"
            aria-hidden="true"
          /><LuVolume2
            v-else-if="isCurrentTrack(entry.track)"
            class="h-4 w-4 text-primary"
            aria-hidden="true"
          /><template v-else>
            <span
              class="text-xs tabular-nums text-muted-foreground group-focus-within:hidden group-hover:hidden"
            >
              {{ entry.track.track_number ?? entry.index + 1 }}
            </span><LuPlay
              class="hidden h-4 w-4 fill-current text-foreground group-focus-within:block group-hover:block"
              aria-hidden="true"
            />
          </template>
        </button><!-- Two-Line Song Title + Artist · Album Metadata --><div class="min-w-0 flex-1 overflow-hidden">
          <div class="flex min-w-0 items-center gap-1.5">
            <button
              type="button"
              class="text-sm min-w-0 cursor-pointer truncate text-left font-medium transition-colors duration-150 hover:text-primary"
              :class="isCurrentTrack(entry.track) ? 'text-primary' : 'text-foreground'"
              :title="entry.track.title"
              @click.stop="handlePlayRow(entry.index)"
            >
              {{ entry.track.title }}
            </button><span
              v-if="entry.track.has_lyrics"
              class="text-[11px] font-medium shrink-0 rounded-sm bg-primary px-1.5 py-0.25 text-primary-foreground"
            >
              LRC
            </span><span
              v-if="cachingTrackIds.has(entry.track.id)"
              class="text-[11px] font-medium inline-flex shrink-0 items-center gap-1 rounded-sm bg-primary px-1.5 py-0.25 text-primary-foreground"
            >
              <LuLoader2 class="h-3 w-3 animate-spin" aria-hidden="true" />
              {{ t('online.badgeCaching') }}
            </span><span
              v-else-if="downloadingTrackIds.has(entry.track.id)"
              class="text-[11px] font-medium inline-flex shrink-0 items-center gap-1 rounded-sm bg-primary px-1.5 py-0.25 text-primary-foreground"
            >
              <LuLoader2 class="h-3 w-3 animate-spin" aria-hidden="true" />
              {{ t('online.badgeDownloading') }}
            </span><span
              v-else-if="entry.track.online_tracking"
              class="text-[11px] font-medium shrink-0 rounded-sm px-1.5 py-0.25"
              :class="isTrackedCached(entry.track) ? 'bg-secondary text-secondary-foreground' : 'bg-muted text-foreground'"
            >
              {{
                isTrackedCached(entry.track)
                  ? t('online.badgeTrackedCached')
                  : t('online.badgeTrackedOnline')
              }}
            </span>
          </div><div class="text-xs font-medium mt-0.5 flex min-w-0 items-center gap-1.5 text-muted-foreground">
            <button
              type="button"
              class="min-w-0 shrink cursor-pointer truncate text-left hover:text-primary hover:underline"
              @click.stop="
                router.push({ path: '/music/library', query: { artist: entry.track.artist_id } })
              "
            >
              {{ entry.track.artist_name }}
            </button><template v-if="showAlbum && entry.track.album_title">
              <span class="hidden shrink-0 sm:inline" aria-hidden="true">·</span><button
                type="button"
                class="hidden min-w-0 max-w-48 cursor-pointer truncate text-left hover:text-primary hover:underline sm:inline"
                :title="entry.track.album_title"
                @click.stop="router.push(`/music/item/${encodeURIComponent(entry.track.album_id)}`)"
              >
                {{ entry.track.album_title }}
              </button>
            </template><button
              v-for="tg in visibleTags(entry.track)"
              :key="tg"
              type="button"
              class="text-[11px] font-medium hidden shrink-0 cursor-pointer rounded-sm bg-muted px-1.5 py-0.25 text-muted-foreground transition-colors hover:bg-secondary hover:text-secondary-foreground md:inline-flex"
              @click.stop="
                router.push({ path: '/music/library', query: { view: 'tracks', tag: tg } })
              "
            >
              #{{ tg }}
            </button><span
              v-if="overflowTagCount(entry.track) > 0"
              class="text-[11px] font-medium hidden shrink-0 text-muted-foreground md:inline"
            >
              +{{ overflowTagCount(entry.track) }}
            </span>
          </div>
        </div><!-- Trailing Quality + Heart + Duration + Overflow Menu --><div class="flex shrink-0 items-center gap-1.5 sm:gap-2" @click.stop>
          <span
            class="text-[11px] font-medium hidden items-center truncate rounded-sm px-1.5 py-0.5 font-mono xl:inline-flex"
            :class="entry.track.is_lossless ? 'bg-primary text-primary-foreground' : 'bg-muted text-muted-foreground'"
          >
            {{ formatQuality(entry.track) }}
          </span><Button
            variant="ghost"
            size="icon-sm"
            :disabled="starringTrackIds.has(entry.track.id)"
            :title="entry.track.starred_at ? t('common.unfavorite') : t('common.favorite')"
            :aria-label="entry.track.starred_at ? t('common.unfavorite') : t('common.favorite')"
            class="transition-opacity duration-150"
            :class="
              entry.track.starred_at
                ? 'text-rose-500 hover:text-rose-600'
                : 'text-muted-foreground/70 opacity-100 hover:text-rose-500 sm:opacity-0 sm:group-focus-within:opacity-100 sm:group-hover:opacity-100'
            "
            @click="handleToggleStar(entry.track)"
          ><LuHeart class="size-4" :class="entry.track.starred_at ? 'fill-current' : ''" aria-hidden="true" /></Button><span class="text-xs font-medium hidden w-10 text-right font-mono tabular-nums text-muted-foreground sm:inline">
            {{ formatDuration(entry.track.duration_secs) }}
          </span><DropdownMenu><DropdownMenuTrigger as-child><Button variant="ghost" size="icon-sm" :aria-label="t('common.moreActions')"><component :is="LuMoreHorizontal" class="size-4" aria-hidden="true" /></Button></DropdownMenuTrigger><DropdownMenuContent align="end" side="bottom"><DropdownMenuItem @select="handleEnqueueNext(entry.track)"><component :is="LuListPlus" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.addToQueue') }}</span></DropdownMenuItem><DropdownMenuItem @select="openAddToPlaylist(entry.track)"><component :is="LuListMusic" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('playlist.addToPlaylist') }}</span></DropdownMenuItem><DropdownMenuItem @select="handleToggleStar(entry.track)"><component :is="LuHeart" class="size-4 shrink-0" :class="entry.track.starred_at ? 'fill-current text-rose-500' : 'text-muted-foreground'" aria-hidden="true" /><span class="flex-1 truncate">{{ entry.track.starred_at ? t('common.unfavorite') : t('common.favorite') }}</span></DropdownMenuItem><DropdownMenuItem v-if="removable" @select="emit('remove-track', { track: entry.track, index: entry.index })"><component :is="LuX" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('playlist.removeTrack') }}</span></DropdownMenuItem><DropdownMenuItem v-if="authStore.isAdmin" @select="editTrackTags(entry.track)"><component :is="LuTag" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ globalT('musicTags.editTags') }}</span></DropdownMenuItem><DropdownMenuItem v-if="entry.track.online_tracking && !isTrackedCached(entry.track)" :disabled="cachingTrackIds.has(entry.track.id)" @select="handleCacheTrackedTrack(entry.track)"><component :is="LuCloud" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('online.cacheTrackBtn') }}</span></DropdownMenuItem><DropdownMenuItem v-if="showPushAction && (!entry.track.online_tracking || isTrackedCached(entry.track))" :disabled="!canPushMedia || isPushingSync(`music_track:${entry.track.id}`)" :title="!canPushMedia ? globalT('syncPush.adminOnlyHint') : undefined" @select="pushMediaToSync([{ kind: 'music_track', id: entry.track.id }], `music_track:${entry.track.id}`)"><component :is="LuUploadCloud" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ isPushingSync(`music_track:${entry.track.id}`) ? globalT('syncPush.pushingBtn') : pushMenuLabel }}</span></DropdownMenuItem><DropdownMenuItem :disabled="downloadingTrackIds.has(entry.track.id)" @select="handleDownloadLocalTrack(entry.track)"><component :is="LuDownload" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.download') }}</span></DropdownMenuItem><div class="my-1 border-t border-border/40 pt-1">
              <DropdownMenuItem variant="destructive" @select="confirmUnbindTrack(entry.track)"><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ globalT('pool.unbindBtn') }}</span></DropdownMenuItem><DropdownMenuItem variant="destructive" v-if="authStore.isAdmin" @select="confirmDeleteTrack(entry.track)"><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.delete') }}</span></DropdownMenuItem>
            </div></DropdownMenuContent></DropdownMenu>
        </div>
      </div>
    </template>
  </div>
  <AddToPlaylistSheet
    :open="addToPlaylistTarget !== null"
    :track-ids="addToPlaylistTarget ? [addToPlaylistTarget.id] : []"
    :track-title="addToPlaylistTarget ? `${addToPlaylistTarget.title} · ${addToPlaylistTarget.artist_name}` : ''"
    @update:open="(v) => { if (!v) addToPlaylistTarget = null }"
  /></template>
