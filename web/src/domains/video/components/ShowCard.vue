<script setup lang="ts">
import { computed } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { LuTrash2, LuTv, LuUploadCloud } from 'vue-icons-plus/lu'
import { MediaItemCard, type MediaItemCardLayout } from '@/components/domain'
import {
  DropdownMenuItem,
} from '@/components/ui'
import { usePushMediaToSync } from '@/composables/usePushMediaToSync'
import type { MediaItemVM } from '@/sources'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import { api, buildPosterUrl } from '../api'
import { useVideoI18n as useI18n } from '../i18n'
import { useVideoStore } from '../store'
import type { ShowSummaryDto } from '../types'

const props = withDefaults(
  defineProps<{
    show: ShowSummaryDto
    layout?: MediaItemCardLayout
  }>(),
  {
    layout: 'vertical',
  },
)

const emit = defineEmits<{
  unbound: [showId: string]
}>()

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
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
  if (props.show.episode_count <= 0 || props.show.watched_episode_count <= 0) return undefined
  return Math.min(100, Math.round((props.show.watched_episode_count / props.show.episode_count) * 100))
})

const subtitleText = computed(() => {
  const parts: string[] = []
  if (props.show.rating != null) {
    parts.push(`★ ${props.show.rating.toFixed(1)}`)
  }
  if (props.show.year) {
    parts.push(String(props.show.year))
  }
  parts.push(t('common.seasonsCount', { count: props.show.season_count }))
  parts.push(t('common.episodesCount', { count: props.show.episode_count }))
  return parts.join(' · ')
})

const statusText = computed(() => {
  if (props.show.watched_episode_count <= 0) return undefined
  return t('common.watchedProgress', {
    watched: props.show.watched_episode_count,
    total: props.show.episode_count,
  })
})

const cardVM = computed<MediaItemVM>(() => ({
  ref: { scope: 'local', domain: 'video', id: props.show.id },
  title: props.show.title,
  subtitle: subtitleText.value,
  cover: buildPosterUrl(props.show.poster_key, 480) ?? undefined,
  badge: {
    sourceKind: 'local',
    progressPercent: progressPercent.value,
    status: statusText.value,
  },
  to: { path: `/video/item/${encodeURIComponent(props.show.id)}` },
}))

async function handleUnbindShow(close: () => void): Promise<void> {
  close()
  const ok = await dialogStore.confirm({
    title: globalT('pool.unbindConfirmTitle'),
    message: props.show.online_tracking
      ? globalT('pool.unbindOnlineConfirmMessage', { title: props.show.title })
      : globalT('pool.unbindConfirmMessage', { title: props.show.title }),
    confirmText: globalT('pool.unbindBtn'),
    danger: true,
  })
  if (!ok) return
  try {
    await api.unbindItem(props.show.id)
    await videoStore.refreshSidebar(true)
    videoStore.bumpCatalogVersion()
    snackbar.show({ message: globalT('pool.unboundToast') })
    emit('unbound', props.show.id)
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
    aspect="poster"
    :layout="layout"
    cover-style="plain"
    :fallback-icon="LuTv"
  >
    <template #menu="{ close }">
      <DropdownMenuItem
        v-if="showPushAction && show.episode_count > 0"
        :disabled="!canPushMedia || isPushingSync(`video_show:${show.id}`)"
        :title="!canPushMedia ? globalT('syncPush.adminOnlyHint') : undefined"
        @select="
          close();
          pushMediaToSync([{ kind: 'video_show', id: show.id }], `video_show:${show.id}`)
        "
      >
        <component :is="LuUploadCloud" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        <span class="flex-1 truncate">{{ isPushingSync(`video_show:${show.id}`) ? globalT('syncPush.pushingBtn') : pushMenuLabel }}</span>
      </DropdownMenuItem>
      <DropdownMenuItem variant="destructive" @select="handleUnbindShow(close)"><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ globalT('pool.unbindBtn') }}</span></DropdownMenuItem>
    </template>
  </MediaItemCard></template>
