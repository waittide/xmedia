<script setup lang="ts">
import { ref } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  LuCheck,
  LuDisc3,
  LuDownload,
  LuLibrary,
  LuListPlus,
  LuLoader2,
  LuMoreHorizontal,
  LuPause,
  LuPlay,
  LuVolume2,
} from 'vue-icons-plus/lu'
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
  MediaCoverImage,
} from '@/components/ui'
import { useSnackbarStore } from '@/stores/snackbar'
import { formatTime as formatDuration } from '@/utils/format'
import { downloadOnlineTrack } from '../download'
import { useMusicI18n as useI18n } from '../i18n'
import {
  onlineMusicApi,
  resolveOnlineMusicCoverUrl,
  type OnlineMusicTrackDto,
  type TrackOnlineMusicInput,
} from '../onlineApi'
import { buildOnlineTrackKey, usePlayerStore } from '../player'
import { useMusicStore } from '../store'

const props = withDefaults(
  defineProps<{
    tracks: OnlineMusicTrackDto[]
    showSource?: boolean
    showAlbum?: boolean
  }>(),
  {
    showSource: true,
    showAlbum: true,
  },
)

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const playerStore = usePlayerStore()
const musicStore = useMusicStore()
const snackbarStore = useSnackbarStore()

const trackingBusy = ref<Record<string, boolean>>({})
const downloadingKeys = ref<Record<string, boolean>>({})
const trackedKeys = ref<Record<string, boolean>>({})
const batchTracking = ref(false)

function trackKey(tr: OnlineMusicTrackDto): string {
  return buildOnlineTrackKey(tr)
}

function isCurrentTrack(tr: OnlineMusicTrackDto): boolean {
  return playerStore.currentTrack?.kind === 'online' && playerStore.currentTrack.id === trackKey(tr)
}

function resolveCoverSrc(tr: OnlineMusicTrackDto): string | null {
  const resolved = resolveOnlineMusicCoverUrl(
    tr.proxy_cover_url,
    tr.cover_url,
    tr.source_id,
    tr.cover_id,
    tr.track_id,
  )
  return resolved || null
}

function formatOnlineQuality(tr: OnlineMusicTrackDto): string {
  if (tr.format && tr.format.trim()) return tr.format.trim().toUpperCase()
  const qs = tr.qualities ?? []
  if (qs.includes('flac') || qs.includes('999') || qs.includes('740')) return 'FLAC'
  if (qs.includes('320')) return '320k'
  if (qs.length > 0) {
    const first = qs[0]!
    return /^\d+$/.test(first) ? `${first}k` : first.toUpperCase()
  }
  return t('online.badgeOnline')
}

function handlePlayRow(idx: number): void {
  const clicked = props.tracks[idx]
  if (!clicked) return
  if (isCurrentTrack(clicked)) {
    void playerStore.togglePlay()
  } else {
    playerStore.playOnlineTracks(props.tracks, idx)
  }
}

function handleEnqueueTrack(tr: OnlineMusicTrackDto): void {
  if (playerStore.isOnlineTrackInQueue(tr)) return
  playerStore.enqueueOnlineTrack(tr)
  snackbarStore.show(t('online.queuedToast'))
}

function handlePlayNext(tr: OnlineMusicTrackDto): void {
  playerStore.enqueueOnlineTrackNext(tr)
  snackbarStore.show(t('online.playNextToast'))
}

async function handleDownloadTrack(tr: OnlineMusicTrackDto): Promise<void> {
  const key = trackKey(tr)
  if (downloadingKeys.value[key]) return
  downloadingKeys.value = { ...downloadingKeys.value, [key]: true }
  snackbarStore.show(t('online.downloadStartedToast', { title: tr.title }))
  try {
    const activeItem =
      playerStore.currentOnlineItem?.key === key ? playerStore.currentOnlineItem : null
    await downloadOnlineTrack(tr, {
      resolved: activeItem?.resolved,
      resolvedAtMs: activeItem?.resolvedAtMs,
      quality: activeItem?.selectedQuality,
    })
    snackbarStore.show(globalT('transfers.downloadCompletedToast', { title: tr.title }))
  } catch (err) {
    snackbarStore.show({
      message: t('online.downloadFailedToast', {
        message: err instanceof Error ? err.message : String(err),
      }),
      tone: 'error',
    })
  } finally {
    const next = { ...downloadingKeys.value }
    delete next[key]
    downloadingKeys.value = next
  }
}

function toTrackOnlineInput(tr: OnlineMusicTrackDto): TrackOnlineMusicInput {
  return {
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
  }
}

async function handleTrackToLibrary(tr: OnlineMusicTrackDto): Promise<void> {
  const key = trackKey(tr)
  if (trackingBusy.value[key]) return
  trackingBusy.value = { ...trackingBusy.value, [key]: true }
  try {
    await onlineMusicApi.trackOnlineTrack(toTrackOnlineInput(tr))
    trackedKeys.value = { ...trackedKeys.value, [key]: true }
    musicStore.bumpCatalogVersion()
    void musicStore.refreshSidebar()
    snackbarStore.show(t('online.trackedToast', { title: tr.title }))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    const next = { ...trackingBusy.value }
    delete next[key]
    trackingBusy.value = next
  }
}

async function handleTrackAllToLibrary(): Promise<void> {
  if (batchTracking.value || props.tracks.length === 0) return
  batchTracking.value = true
  try {
    const created = await onlineMusicApi.trackOnlineTracksBatch(
      props.tracks.map((tr) => toTrackOnlineInput(tr)),
    )
    const nextTracked = { ...trackedKeys.value }
    for (const tr of props.tracks) {
      nextTracked[trackKey(tr)] = true
    }
    trackedKeys.value = nextTracked
    musicStore.bumpCatalogVersion()
    void musicStore.refreshSidebar()
    snackbarStore.show(t('online.trackedBatchToast', { count: created.length }))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    batchTracking.value = false
  }
}
</script>

<template><div class="space-y-2.5">
    <div v-if="tracks.length > 1" class="flex items-center justify-end">
      <Button variant="secondary" size="sm" :loading="batchTracking" :disabled="batchTracking" @click="handleTrackAllToLibrary"><component :is="LuLibrary" v-if="!(batchTracking)" class="size-4 shrink-0" aria-hidden="true" />{{
          batchTracking
            ? t('online.trackingAllToLibrary')
            : t('online.trackAllToLibrary', { count: tracks.length })
        }}</Button>
    </div><div class="divide-y divide-border/20 overflow-hidden rounded-lg bg-card">
      <div
        v-for="(tr, idx) in tracks"
        :key="`${trackKey(tr)}-${idx}`"
        class="group flex cursor-pointer items-center gap-3 px-3.5 py-2.5 transition-colors duration-150 hover:bg-muted"
        :class="isCurrentTrack(tr) ? 'bg-secondary/45' : ''"
        @click="handlePlayRow(idx)"
      >
        <!-- Leading Cover with Play State Overlay --><button
          type="button"
          :title="
            isCurrentTrack(tr) && playerStore.isPlaying ? t('player.pause') : t('player.play')
          "
          :aria-label="
            isCurrentTrack(tr) && playerStore.isPlaying ? t('player.pause') : t('player.play')
          "
          class="relative h-11 w-11 shrink-0 cursor-pointer overflow-hidden rounded-md bg-muted outline-none focus-visible:ring-2 focus-visible:ring-primary"
          @click.stop="handlePlayRow(idx)"
        >
          <MediaCoverImage
            :src="resolveCoverSrc(tr)"
            :alt="tr.title"
            aspect-class="h-full w-full"
            rounded="rounded-md"
            bg-class="bg-muted"
            :fallback-icon="LuDisc3"
            fallback-icon-class="h-4 w-4 text-muted-foreground/60"
          /><span
            class="absolute inset-0 flex items-center justify-center rounded-md bg-black/45 text-white transition-opacity duration-150"
            :class="isCurrentTrack(tr) ? 'opacity-100' : 'opacity-0 group-focus-within:opacity-100 group-hover:opacity-100'"
          >
            <LuPause
              v-if="isCurrentTrack(tr) && playerStore.isPlaying"
              class="h-4 w-4"
              aria-hidden="true"
            /><LuVolume2
              v-else-if="isCurrentTrack(tr)"
              class="h-4 w-4"
              aria-hidden="true"
            /><LuPlay v-else class="ml-0.5 h-4 w-4 fill-current" aria-hidden="true" />
          </span>
        </button><!-- Two-Line Song Title + Artist · Album · Source --><div class="min-w-0 flex-1 overflow-hidden">
          <div class="flex min-w-0 items-center gap-1.5">
            <button
              type="button"
              class="text-sm min-w-0 cursor-pointer truncate text-left font-medium transition-colors duration-150 hover:text-primary"
              :class="isCurrentTrack(tr) ? 'text-primary' : 'text-foreground'"
              :title="tr.title"
              @click.stop="handlePlayRow(idx)"
            >
              {{ tr.title }}
            </button><span
              v-if="downloadingKeys[trackKey(tr)]"
              class="text-[11px] font-medium inline-flex shrink-0 items-center gap-1 rounded-sm bg-primary px-1.5 py-0.25 text-primary-foreground"
            >
              <LuLoader2 class="h-3 w-3 animate-spin" aria-hidden="true" />
              {{ t('online.badgeDownloading') }}
            </span><span
              v-if="tr.lyric_id"
              class="text-[11px] font-medium shrink-0 rounded-sm bg-primary px-1.5 py-0.25 text-primary-foreground"
            >
              LRC
            </span>
          </div><div class="text-xs font-medium mt-0.5 flex min-w-0 items-center gap-1.5 text-muted-foreground">
            <span class="min-w-0 truncate">{{ tr.artist || t('online.unknownArtist') }}</span><template v-if="showAlbum && tr.album">
              <span class="hidden shrink-0 sm:inline" aria-hidden="true">·</span><span class="hidden max-w-44 truncate sm:inline" :title="tr.album">{{ tr.album }}</span>
            </template><span
              v-if="showSource && tr.source_name"
              class="text-[11px] font-medium max-w-28 shrink-0 truncate rounded-sm bg-muted px-1.5 py-0.25"
              :title="tr.source_name"
            >
              {{ tr.source_name }}
            </span>
          </div>
        </div><!-- Trailing Quality + Duration + Actions --><div class="flex shrink-0 items-center gap-1.5" @click.stop>
          <span
            class="text-[11px] font-medium hidden items-center truncate rounded-sm bg-muted px-1.5 py-0.5 font-mono text-muted-foreground xl:inline-flex"
          >
            {{ formatOnlineQuality(tr) }}
          </span><span
            v-if="tr.duration_secs != null && tr.duration_secs > 0"
            class="text-xs font-medium hidden font-mono tabular-nums text-muted-foreground sm:inline"
          >
            {{ formatDuration(tr.duration_secs) }}
          </span><span class="hidden sm:inline-flex">
            <Button variant="ghost" size="icon-sm" :title="
                trackedKeys[trackKey(tr)] ? t('online.trackedInLibrary') : t('online.trackToLibrary')
              " :loading="Boolean(trackingBusy[trackKey(tr)])" :aria-label="
                trackedKeys[trackKey(tr)] ? t('online.trackedInLibrary') : t('online.trackToLibrary')
              " @click="handleTrackToLibrary(tr)" :class="(Boolean(trackedKeys[trackKey(tr)])) ? 'bg-accent text-accent-foreground' : ''"><LuCheck v-if="trackedKeys[trackKey(tr)]" class="h-4 w-4 text-primary" /><LuLibrary v-else class="h-4 w-4" /></Button>
          </span><span class="hidden sm:inline-flex">
            <Button variant="ghost" size="icon-sm" :title="
                playerStore.isOnlineTrackInQueue(tr) ? t('online.enqueued') : t('online.enqueue')
              " :aria-label="
                playerStore.isOnlineTrackInQueue(tr) ? t('online.enqueued') : t('online.enqueue')
              " @click="handleEnqueueTrack(tr)" :class="(playerStore.isOnlineTrackInQueue(tr)) ? 'bg-accent text-accent-foreground' : ''"><LuCheck v-if="playerStore.isOnlineTrackInQueue(tr)" class="h-4 w-4" /><LuListPlus v-else class="h-4 w-4" /></Button>
          </span><DropdownMenu><DropdownMenuTrigger as-child><Button variant="ghost" size="icon-sm" :aria-label="t('common.moreActions')"><component :is="LuMoreHorizontal" class="size-4" aria-hidden="true" /></Button></DropdownMenuTrigger><DropdownMenuContent align="end" side="bottom"><div class="sm:hidden">
              <DropdownMenuItem :disabled="Boolean(trackingBusy[trackKey(tr)])" @select="handleTrackToLibrary(tr)"><component :is="trackedKeys[trackKey(tr)] ? LuCheck : LuLibrary" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ 
                  trackedKeys[trackKey(tr)]
                    ? t('online.trackedInLibrary')
                    : t('online.trackToLibrary')
                 }}</span></DropdownMenuItem><DropdownMenuItem :disabled="playerStore.isOnlineTrackInQueue(tr)" @select="handleEnqueueTrack(tr)"><component :is="playerStore.isOnlineTrackInQueue(tr) ? LuCheck : LuListPlus" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ 
                  playerStore.isOnlineTrackInQueue(tr)
                    ? t('online.enqueued')
                    : t('online.enqueue')
                 }}</span></DropdownMenuItem>
            </div><DropdownMenuItem @select="handlePlayNext(tr)"><component :is="LuPlay" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('online.playNext') }}</span></DropdownMenuItem><DropdownMenuItem :disabled="Boolean(downloadingKeys[trackKey(tr)])" @select="handleDownloadTrack(tr)"><component :is="LuDownload" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.download') }}</span></DropdownMenuItem></DropdownMenuContent></DropdownMenu>
        </div>
      </div>
    </div>
  </div></template>
