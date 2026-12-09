<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  LuDisc3,
  LuListPlus,
  LuMic,
  LuPlay,
  LuRefreshCw,
  LuShuffle,
  LuSparkles,
  LuTag,
  LuTrash2,
  LuUploadCloud,
} from 'vue-icons-plus/lu'
import {
  MediaDetailTemplate,
  type MediaDetailSpec,
  type MediaDetailTag,
} from '@/components/domain'
import { CommentsPanel } from '@/components/interactions'
import MediaScrapeModal from '@/components/scraper/MediaScrapeModal.vue'
import {
  DropdownMenuItem,
} from '@/components/ui'
import { navigateBackOrFallback } from '@/composables/useBrowseSessionCache'
import { usePushMediaToSync } from '@/composables/usePushMediaToSync'
import { useAuthStore } from '@/stores/auth'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import { api, buildCoverUrl } from '../api'
import TrackTable from '../components/TrackTable.vue'
import { useMusicI18n as useI18n } from '../i18n'
import { usePlayerStore } from '../player'
import { useMusicStore } from '../store'
import type { AlbumDetailDto } from '../types'

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const route = useRoute()
const router = useRouter()
const authStore = useAuthStore()
const musicStore = useMusicStore()
const playerStore = usePlayerStore()
const dialogStore = useDialogStore()
const snackbarStore = useSnackbarStore()
const {
  showPushAction,
  canPushMedia,
  pushMenuLabel,
  isPushing: isPushingSync,
  pushMedia: pushMediaToSync,
} = usePushMediaToSync()

const detail = ref<AlbumDetailDto | null>(null)
const scrapeModalOpen = ref(false)
const loading = ref(true)
const error = ref<string | null>(null)
let loadSeq = 0

async function loadAlbum(): Promise<void> {
  const id = String(route.params.id || '')
  if (!id) {
    error.value = t('common.noResults')
    loading.value = false
    return
  }
  const seq = ++loadSeq
  loading.value = true
  error.value = null
  try {
    const res = await api.getAlbum(id)
    if (seq !== loadSeq) return
    detail.value = res
  } catch (err) {
    if (seq !== loadSeq) return
    error.value = err instanceof Error ? err.message : String(err)
  } finally {
    if (seq === loadSeq) {
      loading.value = false
    }
  }
}

const coverSrc = computed(() =>
  detail.value?.album.cover_key ? buildCoverUrl(detail.value.album.id, 480) : null,
)

const totalMins = computed(() =>
  detail.value ? Math.max(1, Math.round(detail.value.album.duration_secs / 60)) : 0,
)

const hasMultipleDiscs = computed(() => {
  if (!detail.value) return false
  const discs = new Set(detail.value.tracks.map((tr) => tr.disc_number ?? 1))
  return discs.size > 1
})

const albumSubtitle = computed(() => {
  const al = detail.value?.album
  if (!al) return ''
  const parts: string[] = [al.album_artist_name]
  if (al.year) parts.push(String(al.year))
  parts.push(t('common.tracksCount', { count: al.track_count }))
  parts.push(t('common.minutesCount', { count: totalMins.value }))
  return parts.filter(Boolean).join(' · ')
})

const albumTags = computed<MediaDetailTag[]>(() => {
  const al = detail.value?.album
  if (!al) return []
  const list: MediaDetailTag[] = []
  if (al.is_compilation) {
    list.push({ label: t('catalog.compilationBadge') })
  }
  if (al.genre) {
    list.push({
      label: al.genre,
      to: { path: '/music/library', query: { view: 'items', genre: al.genre } },
    })
  }
  return list
})

const albumSpecs = computed<MediaDetailSpec[]>(() => {
  const al = detail.value?.album
  if (!al) return []
  const list: MediaDetailSpec[] = [
    { label: t('nav.artists'), value: al.album_artist_name },
    { label: t('catalog.colDuration'), value: t('common.minutesCount', { count: totalMins.value }) },
  ]
  if (al.disc_count > 1) {
    list.push({ label: t('catalog.discCountLabel'), value: String(al.disc_count) })
  }
  if (al.genre) {
    list.push({ label: t('nav.genres'), value: al.genre })
  }
  return list
})

function handleBack(): void {
  navigateBackOrFallback(router, { path: '/music/library', query: { view: 'items' } })
}

function handleAddAlbumToQueue(): void {
  if (!detail.value || detail.value.tracks.length === 0) return
  playerStore.enqueueTracks(detail.value.tracks)
  snackbarStore.show(t('common.addedToQueue'))
}

function handleTagsUpdated(payload: { trackId: string; tags: string[] }): void {
  if (!detail.value) return
  detail.value = {
    ...detail.value,
    tracks: detail.value.tracks.map((tr) =>
      tr.id === payload.trackId ? { ...tr, tags: payload.tags } : tr,
    ),
  }
}

async function handleUnbindAlbum(close?: () => void): Promise<void> {
  close?.()
  const cur = detail.value
  if (!cur || cur.tracks.length === 0) return
  const isOnline = cur.tracks.some((tr) => Boolean(tr.online_tracking))
  const ok = await dialogStore.confirm({
    title: globalT('pool.unbindConfirmTitle'),
    message: isOnline
      ? globalT('pool.unbindOnlineConfirmMessage', { title: cur.album.title })
      : globalT('pool.unbindConfirmMessage', { title: cur.album.title }),
    confirmText: globalT('pool.unbindBtn'),
    danger: true,
  })
  if (!ok) return
  try {
    await Promise.all(cur.tracks.map((tr) => api.unbindItem(tr.id)))
    for (const tr of cur.tracks) {
      playerStore.removeByTrackId(tr.id)
    }
    musicStore.bumpCatalogVersion()
    await musicStore.refreshSidebar()
    snackbarStore.show({ message: globalT('pool.unboundToast') })
    await router.replace({ path: '/music/library', query: { view: 'items' } })
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

onMounted(loadAlbum)
watch(() => route.params.id, loadAlbum)
</script>

<template><div class="px-4 py-6 sm:px-6 lg:px-8">
    <MediaDetailTemplate
      :title="detail?.album.title ?? ''"
      :subtitle="albumSubtitle"
      :cover="coverSrc"
      aspect="square"
      cover-style="album"
      :fallback-icon="LuDisc3"
      :loading="loading && !detail"
      :error="error"
      :primary-action-label="t('common.playAllBtn')"
      :primary-action-icon="LuPlay"
      :primary-action-disabled="!detail || detail.tracks.length === 0"
      :secondary-action-label="t('common.shufflePlayBtn')"
      :secondary-action-icon="LuShuffle"
      :secondary-action-disabled="!detail || detail.tracks.length === 0"
      :tags="albumTags"
      :specs="albumSpecs"
      @back="handleBack"
      @retry="loadAlbum"
      @primary-action="detail && playerStore.playQueue(detail.tracks, 0)"
      @secondary-action="detail && playerStore.shuffleAndPlay(detail.tracks)"
    >
      <template #overflow-menu>
        <DropdownMenuItem
          v-if="showPushAction && detail && detail.tracks.length > 0"
          :disabled="!canPushMedia || isPushingSync(`music_album:${detail.album.id}`)"
          :title="!canPushMedia ? globalT('syncPush.adminOnlyHint') : undefined"
          @select="pushMediaToSync([{ kind: 'music_album', id: detail.album.id }], `music_album:${detail.album.id}`)"
        >
          <component :is="LuUploadCloud" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
          <span class="flex-1 truncate">{{ isPushingSync(`music_album:${detail.album.id}`) ? globalT('syncPush.pushingBtn') : pushMenuLabel }}</span>
        </DropdownMenuItem>
        <DropdownMenuItem v-if="authStore.isAdmin && detail" @select="scrapeModalOpen = true"><component :is="LuSparkles" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ globalT('scraper.actionBtn') }}</span></DropdownMenuItem><DropdownMenuItem v-if="detail && detail.tracks.length > 0" @select="handleAddAlbumToQueue"><component :is="LuListPlus" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.addAlbumToQueue') }}</span></DropdownMenuItem><DropdownMenuItem v-if="detail?.album.album_artist_id"><component :is="LuMic" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.viewArtist') }}</span></DropdownMenuItem><DropdownMenuItem v-if="detail?.album.genre"><component :is="LuTag" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ detail.album.genre }}</span></DropdownMenuItem><DropdownMenuItem @select="loadAlbum"><component :is="LuRefreshCw" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ $t('common.refresh') }}</span></DropdownMenuItem>
      </template><template v-if="detail && detail.tracks.length > 0" #overflow-danger="{ close }">
        <DropdownMenuItem variant="destructive" @select="handleUnbindAlbum(close)"><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ globalT('pool.unbindBtn') }}</span></DropdownMenuItem>
      </template><TrackTable
        v-if="detail && detail.tracks.length > 0"
        :tracks="detail.tracks"
        :show-album="false"
        :show-cover="false"
        :group-by-disc="hasMultipleDiscs"
        @tags-updated="handleTagsUpdated"
      />
      <section v-if="detail" class="mt-8 border-t border-border/60 pt-6">
        <CommentsPanel
          media-kind="music"
          target-scope="local"
          :target-key="`album:${detail.album.id}`"
        />
      </section>
    </MediaDetailTemplate><MediaScrapeModal
      v-if="authStore.isAdmin && detail"
      v-model:open="scrapeModalOpen"
      entity-kind="music_album"
      :entity-id="detail.album.id"
      :initial-title="detail.album.title"
      @applied="
        musicStore.bumpCatalogVersion();
        void loadAlbum()
      "
    />
  </div></template>
