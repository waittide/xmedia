<script setup lang="ts">
import { computed } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  LuCheck,
  LuDownload,
  LuFilm,
  LuPencil,
  LuPlay,
  LuTrash2,
  LuTv,
  LuUploadCloud,
} from 'vue-icons-plus/lu'
import { MediaItemCard, type MediaItemCardLayout } from '@/components/domain'
import {
  DropdownMenuItem,
} from '@/components/ui'
import { usePushMediaToSync } from '@/composables/usePushMediaToSync'
import type { MediaItemVM } from '@/sources'
import { useAuthStore } from '@/stores/auth'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import { formatDuration } from '@/utils/format'
import { api, buildPosterUrl, buildVideoDownloadUrl } from '../api'
import { useVideoI18n as useI18n } from '../i18n'
import { useVideoStore } from '../store'
import type { VideoSummaryDto } from '../types'

const props = withDefaults(
  defineProps<{
    video: VideoSummaryDto
    /** When true (e.g. Continue Watching), primary click jumps straight to playback. */
    preferPlay?: boolean
    layout?: MediaItemCardLayout
    aspect?: 'video' | 'poster'
  }>(),
  {
    preferPlay: false,
    layout: 'vertical',
    aspect: 'video',
  },
)

const emit = defineEmits<{
  edit: [video: VideoSummaryDto]
  deleted: [videoId: string]
  updated: [video: VideoSummaryDto]
}>()

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const authStore = useAuthStore()
const videoStore = useVideoStore()
const dialogStore = useDialogStore()
const snackbar = useSnackbarStore()
const {
  showPushAction,
  canPushMedia,
  pushMenuLabel,
  isPushing: isPushingSync,
  pushMedia: pushMediaToSync,
} = usePushMediaToSync()

const progressPercent = computed<number | undefined>(() => {
  const p = props.video.progress
  if (!p) return undefined
  if (p.completed) return 100
  const dur = Math.max(1, props.video.duration_secs || p.duration_secs || 1)
  const pct = Math.min(100, Math.round((p.position_secs / dur) * 100))
  return pct > 0 ? pct : undefined
})

const episodeTag = computed(() => {
  if (props.video.season_number != null && props.video.episode_number != null) {
    return `S${String(props.video.season_number).padStart(2, '0')}E${String(props.video.episode_number).padStart(2, '0')}`
  }
  if (props.video.episode_number != null) {
    return `E${String(props.video.episode_number).padStart(2, '0')}`
  }
  return ''
})

const subtitleText = computed(() => {
  const parts: string[] = []
  if (props.video.rating != null && !props.video.show_id) {
    parts.push(`★ ${props.video.rating.toFixed(1)}`)
  }
  if (props.video.show_title) {
    parts.push(episodeTag.value ? `${props.video.show_title} ${episodeTag.value}` : props.video.show_title)
  } else if (episodeTag.value) {
    parts.push(episodeTag.value)
  }
  if (props.video.year) {
    parts.push(String(props.video.year))
  }
  return parts.join(' · ') || undefined
})

const durationLabel = computed(() =>
  props.video.duration_secs > 0 ? formatDuration(props.video.duration_secs) : '',
)

const cardVM = computed<MediaItemVM>(() => {
  const encodedId = encodeURIComponent(props.video.id)
  const playTarget = { path: `/video/play/${encodedId}` }
  const detailTarget = !props.video.show_id
    ? { path: `/video/item/${encodedId}`, query: { kind: 'movie' } }
    : playTarget

  return {
    ref: { scope: 'local', domain: 'video', id: props.video.id },
    title: props.video.title,
    subtitle: subtitleText.value,
    cover: buildPosterUrl(props.video.poster_key, 560) ?? undefined,
    badge: {
      sourceKind: 'local',
      progressPercent: progressPercent.value,
      status: props.video.progress?.completed ? t('common.watched') : undefined,
    },
    to: detailTarget,
    playTo: playTarget,
  }
})

async function handleToggleWatched(close: () => void): Promise<void> {
  close()
  try {
    const nextWatched = !(props.video.progress?.completed ?? false)
    const prog = await api.setWatched(props.video.id, nextWatched)
    const copy: VideoSummaryDto = { ...props.video, progress: prog }
    emit('updated', copy)
    videoStore.bumpCatalogVersion()
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

function handleDownload(close: () => void): void {
  close()
  const a = document.createElement('a')
  a.href = buildVideoDownloadUrl(props.video.id)
  a.download = ''
  a.rel = 'noopener'
  document.body.appendChild(a)
  a.click()
  a.remove()
}

async function handleConfirmUnbind(close: () => void): Promise<void> {
  close()
  const targetId = props.video.show_id || props.video.id
  const title = props.video.show_title || props.video.title
  const isOnline = Boolean(props.video.online_tracking)
  const ok = await dialogStore.confirm({
    title: globalT('pool.unbindConfirmTitle'),
    message: isOnline
      ? globalT('pool.unbindOnlineConfirmMessage', { title })
      : globalT('pool.unbindConfirmMessage', { title }),
    confirmText: globalT('pool.unbindBtn'),
    danger: true,
  })
  if (!ok) return
  try {
    await api.unbindItem(targetId)
    await videoStore.refreshSidebar(true)
    videoStore.bumpCatalogVersion()
    snackbar.show({ message: globalT('pool.unboundToast') })
    emit('deleted', props.video.id)
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function handleConfirmDelete(close: () => void): Promise<void> {
  close()
  const ok = await dialogStore.confirm({
    title: t('common.delete'),
    message: t('metadata.deleteVideoConfirm', { title: props.video.title }),
    danger: true,
  })
  if (!ok) return
  try {
    await api.deleteVideo(props.video.id)
    await videoStore.refreshSidebar(true)
    videoStore.bumpCatalogVersion()
    emit('deleted', props.video.id)
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}
</script>

<template><MediaItemCard
    :item="cardVM"
    :aspect="aspect"
    :layout="layout"
    cover-style="plain"
    :fallback-icon="LuFilm"
    :duration-label="durationLabel"
    :prefer-play-route="preferPlay"
  >
    <template #menu="{ close }">
      <DropdownMenuItem :to="`/video/play/${encodeURIComponent(video.id)}`" @select="close()"><component :is="LuPlay" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.play') }}</span></DropdownMenuItem><DropdownMenuItem v-if="video.show_id" :to="`/video/item/${encodeURIComponent(video.show_id)}`" @select="close()"><component :is="LuTv" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.viewSeries') }}</span></DropdownMenuItem><DropdownMenuItem @select="handleToggleWatched(close)"><component :is="LuCheck" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ video.progress?.completed ? t('common.markUnwatched') : t('common.markWatched') }}</span></DropdownMenuItem><DropdownMenuItem v-if="authStore.isAdmin" @select="
          close();
          emit('edit', video)
        "><component :is="LuPencil" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.editMetadata') }}</span></DropdownMenuItem><DropdownMenuItem @select="handleDownload(close)"><component :is="LuDownload" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.download') }}</span></DropdownMenuItem><DropdownMenuItem v-if="showPushAction && (!video.online_tracking || video.online_tracking.cached)" :disabled="!canPushMedia || isPushingSync(`video:${video.id}`)" :title="!canPushMedia ? globalT('syncPush.adminOnlyHint') : undefined" @select="close(); pushMediaToSync([{ kind: 'video', id: video.id }], `video:${video.id}`)"><component :is="LuUploadCloud" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ isPushingSync(`video:${video.id}`) ? globalT('syncPush.pushingBtn') : pushMenuLabel }}</span></DropdownMenuItem><div
        class="my-1 border-t border-border pt-1"
        role="separator"
      >
        <DropdownMenuItem variant="destructive" @select="handleConfirmUnbind(close)"><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ globalT('pool.unbindBtn') }}</span></DropdownMenuItem><DropdownMenuItem variant="destructive" v-if="authStore.isAdmin" @select="handleConfirmDelete(close)"><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.delete') }}</span></DropdownMenuItem>
      </div>
    </template>
  </MediaItemCard></template>
