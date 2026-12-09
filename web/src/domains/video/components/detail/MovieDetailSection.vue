<script setup lang="ts">
import { computed } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import type { RouteLocationRaw } from 'vue-router'
import {
  LuCheck,
  LuCloud,
  LuDownload,
  LuFilm,
  LuPencil,
  LuPlay,
  LuRefreshCw,
  LuSparkles,
  LuStar,
  LuTrash2,
  LuUploadCloud,
} from 'vue-icons-plus/lu'
import {
  MediaDetailTemplate,
  type MediaDetailSpec,
  type MediaDetailTag,
} from '@/components/domain'
import {
  DropdownMenuItem,
} from '@/components/ui'
import { usePushMediaToSync } from '@/composables/usePushMediaToSync'
import { buildPosterUrl } from '@/domains/video/api'
import { useVideoI18n as useI18n } from '@/domains/video/i18n'
import type { VideoDetailDto, VideoSummaryDto } from '@/domains/video/types'
import { libraryRoute } from '@/sources'
import { formatBytes, formatDuration, formatTime } from '@/utils/format'

const props = defineProps<{
  detail: VideoDetailDto | null
  loading: boolean
  error: string | null
  isAdmin: boolean
  cachingVideoIds: Set<string>
}>()

const emit = defineEmits<{
  back: []
  retry: []
  'cache-video': [video: VideoSummaryDto]
  'toggle-watched': [video: VideoSummaryDto]
  'download-video': [videoId: string]
  'edit-video': [video: VideoSummaryDto]
  'scrape-movie': []
  refresh: []
  unbind: []
  'delete-video': [video: VideoSummaryDto]
}>()

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const {
  showPushAction,
  canPushMedia,
  pushMenuLabel,
  isPushing: isPushingSync,
  pushMedia: pushMediaToSync,
} = usePushMediaToSync()

const video = computed(() => props.detail?.video ?? null)
const movieTracking = computed(() => video.value?.online_tracking ?? null)

const displayCover = computed(() => buildPosterUrl(video.value?.poster_key, 720))

const displaySubtitle = computed(() => {
  const v = video.value
  if (!v) return ''
  return [
    v.year ? String(v.year) : '',
    v.studio ?? '',
    v.duration_secs > 0 ? formatDuration(v.duration_secs) : '',
    v.resolution || '',
  ]
    .filter(Boolean)
    .join(' · ')
})

const hasHeroMeta = computed(
  () =>
    Boolean(movieTracking.value) ||
    video.value?.rating != null ||
    Boolean(video.value?.content_rating) ||
    Boolean(video.value?.original_title && video.value.original_title !== video.value.title),
)

const displayProgress = computed<{ percent: number | null; label: string }>(() => {
  const v = video.value
  const p = v?.progress
  if (!v || !p || p.completed || p.position_secs <= 0) {
    return { percent: null, label: '' }
  }
  const dur = p.duration_secs || v.duration_secs || 0
  if (dur <= 0) return { percent: null, label: '' }
  const pct = Math.min(100, Math.round((p.position_secs / dur) * 100))
  return {
    percent: pct > 0 ? pct : null,
    label: `${formatTime(p.position_secs)} / ${formatTime(dur)}`,
  }
})

const primaryActionLabel = computed(() => {
  const p = video.value?.progress
  return p && !p.completed && p.position_secs > 3 ? t('common.resume') : t('common.play')
})

const primaryActionTo = computed<RouteLocationRaw | undefined>(() =>
  video.value ? { path: `/video/play/${encodeURIComponent(video.value.id)}` } : undefined,
)

const displayTags = computed<MediaDetailTag[]>(() => {
  const genres = video.value?.genres ?? []
  const tags = video.value?.tags ?? []
  return [
    ...genres.map((g) => ({
      label: g,
      value: `genre:${g}`,
      to: libraryRoute('video', { genre: g }),
    })),
    ...tags.map((tg) => ({
      label: `#${tg}`,
      value: `tag:${tg}`,
      to: libraryRoute('video', { tag: tg }),
    })),
  ]
})

const movieSpecs = computed<MediaDetailSpec[]>(() => {
  if (!props.detail) return []
  const d = props.detail
  const v = d.video
  const specs: MediaDetailSpec[] = []
  if (v.original_title && v.original_title !== v.title) {
    specs.push({ label: t('detail.originalTitle'), value: v.original_title })
  }
  if (v.rating != null) {
    specs.push({ label: t('detail.rating'), value: `${v.rating.toFixed(1)} / 10` })
  }
  if (v.studio) {
    specs.push({ label: t('detail.studio'), value: v.studio })
  }
  if (v.premiered) {
    specs.push({ label: t('detail.premiered'), value: v.premiered })
  }
  if (v.content_rating) {
    specs.push({ label: t('detail.contentRating'), value: v.content_rating })
  }
  if (v.resolution) {
    const dims = v.width && v.height ? ` (${v.width}×${v.height})` : ''
    specs.push({ label: t('detail.resolution'), value: `${v.resolution}${dims}` })
  }
  if (v.video_codec) {
    specs.push({ label: t('detail.codec'), value: v.video_codec.toUpperCase(), mono: true })
  }
  if (d.bit_rate_kbps) {
    specs.push({ label: t('detail.bitrate'), value: `${d.bit_rate_kbps} kbps`, mono: true })
  }
  if (v.container) {
    specs.push({ label: t('detail.container'), value: v.container.toUpperCase(), mono: true })
  }
  if (v.file_size > 0) {
    specs.push({ label: t('detail.fileSize'), value: formatBytes(v.file_size) })
  }
  if (v.duration_secs > 0) {
    specs.push({ label: t('detail.duration'), value: formatDuration(v.duration_secs) })
  }
  if (d.audio_streams.length > 0) {
    specs.push({
      label: t('detail.audioTracks'),
      value: d.audio_streams
        .map((a) =>
          [
            a.title || a.language?.toUpperCase(),
            a.codec.toUpperCase(),
            a.channels ? `${a.channels}ch` : '',
          ]
            .filter(Boolean)
            .join(' '),
        )
        .join(' / '),
    })
  }
  specs.push({
    label: t('detail.subtitles'),
    value:
      d.subtitles.length > 0
        ? d.subtitles.map((s) => s.label).join(', ')
        : t('detail.noSubtitles'),
  })
  if (props.isAdmin && d.path) {
    specs.push({ label: t('detail.filePath'), value: d.path, mono: true })
  }
  return specs
})
</script>

<template><MediaDetailTemplate
    :title="video?.title ?? ''"
    :subtitle="displaySubtitle"
    :cover="displayCover"
    aspect="video"
    cover-style="plain"
    :fallback-icon="LuFilm"
    :back-label="t('common.back')"
    :progress-percent="displayProgress.percent"
    :progress-label="displayProgress.label"
    :primary-action-label="primaryActionLabel"
    :primary-action-icon="LuPlay"
    :primary-action-to="primaryActionTo"
    :description="video?.summary ?? null"
    :tags="displayTags"
    :specs="movieSpecs"
    :specs-title="t('detail.specsTitle')"
    :loading="loading"
    :error="error"
    @back="emit('back')"
    @retry="emit('retry')"
  >
    <template v-if="hasHeroMeta" #hero-meta>
      <div class="mt-1.5 flex flex-wrap items-center gap-2">
        <span
          v-if="video?.rating != null"
          class="inline-flex items-center gap-1 rounded-full bg-amber-500/15 px-2.5 py-0.5 text-xs font-semibold tabular-nums text-amber-500"
        >
          <LuStar class="size-3.5 shrink-0 fill-current" aria-hidden="true" />
          <span>{{ video.rating.toFixed(1) }}</span>
        </span>
        <span
          v-if="video?.content_rating"
          class="inline-flex items-center rounded-full border border-border/80 bg-muted/60 px-2 py-0.5 text-[11px] font-medium text-muted-foreground"
        >
          {{ video.content_rating }}
        </span>
        <span
          v-if="video?.original_title && video.original_title !== video.title"
          class="truncate text-xs text-muted-foreground"
        >
          {{ video.original_title }}
        </span>
        <span
          v-if="movieTracking"
          class="text-xs font-medium inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5"
          :class="movieTracking.cached ? 'bg-secondary text-secondary-foreground' : 'bg-muted text-foreground'"
        >
          <LuCloud class="h-3.5 w-3.5 shrink-0" aria-hidden="true" /><span>
            {{
              movieTracking.cached
                ? t('online.trackedVideoCachedBadge')
                : t('online.trackedVideoOnlineBadge')
            }}
          </span>
        </span>
      </div>
    </template><template v-if="video" #overflow-menu="{ close }">
      <DropdownMenuItem
        v-if="showPushAction && (!movieTracking || movieTracking.cached)"
        :disabled="!canPushMedia || isPushingSync(`video:${video.id}`)"
        :title="!canPushMedia ? globalT('syncPush.adminOnlyHint') : undefined"
        @select="
          close();
          pushMediaToSync([{ kind: 'video', id: video.id }], `video:${video.id}`)
        "
      >
        <component :is="LuUploadCloud" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        <span class="flex-1 truncate">{{ isPushingSync(`video:${video.id}`) ? globalT('syncPush.pushingBtn') : pushMenuLabel }}</span>
      </DropdownMenuItem>
      <DropdownMenuItem v-if="movieTracking && !movieTracking.cached" :disabled="cachingVideoIds.has(video.id)" @select="
          close();
          emit('cache-video', video)
        "><component :is="LuCloud" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('online.cacheVideoBtn') }}</span></DropdownMenuItem><DropdownMenuItem @select="
          close();
          emit('toggle-watched', video)
        "><component :is="LuCheck" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ video.progress?.completed ? t('common.markUnwatched') : t('common.markWatched') }}</span></DropdownMenuItem><DropdownMenuItem v-if="!movieTracking || movieTracking.cached" @select="
          close();
          emit('download-video', video.id)
        "><component :is="LuDownload" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.download') }}</span></DropdownMenuItem><DropdownMenuItem v-if="isAdmin" @select="
          close();
          emit('scrape-movie')
        "><component :is="LuSparkles" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ globalT('scraper.actionBtn') }}</span></DropdownMenuItem><DropdownMenuItem v-if="isAdmin" @select="
          close();
          emit('edit-video', video)
        "><component :is="LuPencil" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.editMetadata') }}</span></DropdownMenuItem><DropdownMenuItem @select="
          close();
          emit('refresh')
        "><component :is="LuRefreshCw" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.refresh') }}</span></DropdownMenuItem>
    </template><template v-if="video" #overflow-danger="{ close }">
      <DropdownMenuItem variant="destructive" @select="
          close();
          emit('unbind')
        "><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ globalT('pool.unbindBtn') }}</span></DropdownMenuItem><DropdownMenuItem variant="destructive" v-if="isAdmin" @select="
          close();
          emit('delete-video', video)
        "><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.delete') }}</span></DropdownMenuItem>
    </template>
  </MediaDetailTemplate></template>
