<script setup lang="ts">
import { computed } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { RouterLink, type RouteLocationRaw } from 'vue-router'
import {
  LuArrowLeft,
  LuCheck,
  LuCloud,
  LuDownload,
  LuFilm,
  LuMoreVertical,
  LuPencil,
  LuPlay,
  LuRefreshCw,
  LuSparkles,
  LuStar,
  LuTrash2,
  LuTv,
  LuUploadCloud,
} from 'vue-icons-plus/lu'
import {
  MediaDetailTemplate,
  type MediaDetailSpec,
  type MediaDetailTag,
} from '@/components/domain'
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
  MdEmptyState,
  MediaCoverImage,
  Progress,
} from '@/components/ui'
import { usePushMediaToSync } from '@/composables/usePushMediaToSync'
import { buildPosterUrl } from '@/domains/video/api'
import { useVideoI18n as useI18n } from '@/domains/video/i18n'
import type { SeasonGroupDto, ShowDetailDto, VideoSummaryDto } from '@/domains/video/types'
import { libraryRoute } from '@/sources'
import { formatDuration, formatTime } from '@/utils/format'

const props = defineProps<{
  detail: ShowDetailDto | null
  selectedSeason: string
  loading: boolean
  error: string | null
  isAdmin: boolean
  refreshingTrackedShow: boolean
  cachingShow: boolean
  cachingVideoIds: Set<string>
}>()

const emit = defineEmits<{
  back: []
  retry: []
  'update:selectedSeason': [season: string]
  'refresh-tracked-show': []
  'cache-tracked-show': []
  'cache-video': [video: VideoSummaryDto]
  'toggle-watched': [video: VideoSummaryDto]
  'download-video': [videoId: string]
  'edit-show': []
  'scrape-show': []
  'edit-video': [video: VideoSummaryDto]
  refresh: []
  unbind: []
  'delete-video': [video: VideoSummaryDto]
}>()

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()

const show = computed(() => props.detail?.show ?? null)

function formatSeasonLabel(seasonNumber: number): string {
  return seasonNumber === 0
    ? t('catalog.specialsHeader')
    : t('catalog.seasonHeader', { season: seasonNumber })
}

function seasonPosterUrl(sg: SeasonGroupDto): string | null {
  const epPoster = sg.episodes.find((ep) => ep.poster_key)?.poster_key ?? null
  return buildPosterUrl(epPoster ?? show.value?.poster_key ?? null, 480)
}

function seasonWatchedCount(sg: SeasonGroupDto): number {
  return sg.episodes.filter((ep) => ep.progress?.completed).length
}

function seasonProgressPercent(sg: SeasonGroupDto): number {
  if (sg.episodes.length <= 0) return 0
  const watched = seasonWatchedCount(sg)
  if (watched <= 0) return 0
  return Math.min(100, Math.round((watched / sg.episodes.length) * 100))
}

const activeSeasonGroup = computed<SeasonGroupDto | null>(() => {
  if (!props.detail || !props.selectedSeason) return null
  return (
    props.detail.seasons.find((s) => String(s.season_number) === props.selectedSeason) ?? null
  )
})

const primaryPlayEpisode = computed<VideoSummaryDto | null>(() => {
  if (!props.detail) return null
  if (props.detail.continue_episode) return props.detail.continue_episode
  return props.detail.seasons[0]?.episodes[0] ?? null
})

const showTrackedStats = computed(() => {
  if (!props.detail) {
    return { isTracked: false, cached: 0, total: 0, uncached: 0 }
  }
  const allEps = props.detail.seasons.flatMap((sg) => sg.episodes)
  const trackedEps = allEps.filter((ep) => Boolean(ep.online_tracking))
  const isTracked = Boolean(props.detail.show.online_tracking || trackedEps.length > 0)
  const cached = trackedEps.filter((ep) => Boolean(ep.online_tracking?.cached)).length
  const total = trackedEps.length || allEps.length
  return {
    isTracked,
    cached,
    total,
    uncached: Math.max(0, trackedEps.length - cached),
  }
})

const displayCover = computed(() => buildPosterUrl(show.value?.poster_key, 540))

const displaySubtitle = computed(() => {
  const sh = show.value
  if (!sh) return ''
  return [
    sh.year ? String(sh.year) : '',
    sh.studio ?? '',
    t('common.seasonsCount', { count: sh.season_count }),
    t('common.watchedProgress', {
      watched: sh.watched_episode_count,
      total: sh.episode_count,
    }),
  ]
    .filter(Boolean)
    .join(' · ')
})

const showSpecs = computed<MediaDetailSpec[]>(() => {
  const sh = show.value
  if (!sh) return []
  const specs: MediaDetailSpec[] = []
  if (sh.original_title && sh.original_title !== sh.title) {
    specs.push({ label: t('detail.originalTitle'), value: sh.original_title })
  }
  if (sh.rating != null) {
    specs.push({ label: t('detail.rating'), value: `${sh.rating.toFixed(1)} / 10` })
  }
  if (sh.studio) {
    specs.push({ label: t('detail.studio'), value: sh.studio })
  }
  if (sh.premiered) {
    specs.push({ label: t('detail.premiered'), value: sh.premiered })
  }
  if (sh.content_rating) {
    specs.push({ label: t('detail.contentRating'), value: sh.content_rating })
  }
  return specs
})

const hasHeroMeta = computed(
  () =>
    showTrackedStats.value.isTracked ||
    show.value?.rating != null ||
    Boolean(show.value?.content_rating) ||
    Boolean(show.value?.original_title && show.value.original_title !== show.value.title),
)

const displayProgress = computed<{ percent: number | null; label: string }>(() => {
  const sh = show.value
  if (!sh || sh.episode_count <= 0 || sh.watched_episode_count <= 0) {
    return { percent: null, label: '' }
  }
  return {
    percent: Math.min(100, Math.round((sh.watched_episode_count / sh.episode_count) * 100)),
    label: t('common.watchedProgress', {
      watched: sh.watched_episode_count,
      total: sh.episode_count,
    }),
  }
})

const primaryActionLabel = computed(() => {
  const ep = props.detail?.continue_episode
  if (ep && ep.season_number != null && ep.episode_number != null) {
    return t('catalog.continueEpisodeBtn', {
      s: String(ep.season_number).padStart(2, '0'),
      e: String(ep.episode_number).padStart(2, '0'),
    })
  }
  return primaryPlayEpisode.value ? t('catalog.startFirstEpisodeBtn') : ''
})

const primaryActionTo = computed<RouteLocationRaw | undefined>(() =>
  primaryPlayEpisode.value
    ? { path: `/video/play/${encodeURIComponent(primaryPlayEpisode.value.id)}` }
    : undefined,
)

const displayTags = computed<MediaDetailTag[]>(() => {
  const genres = show.value?.genres ?? []
  const tags = show.value?.tags ?? []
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

function formatEpisodeCode(ep: VideoSummaryDto): string {
  if (ep.season_number != null && ep.episode_number != null) {
    return `S${String(ep.season_number).padStart(2, '0')}E${String(ep.episode_number).padStart(2, '0')}`
  }
  if (ep.episode_number != null) {
    return `E${String(ep.episode_number).padStart(2, '0')}`
  }
  return ''
}

function episodeProgressPercent(ep: VideoSummaryDto): number {
  const p = ep.progress
  if (!p) return 0
  if (p.completed) return 100
  const dur = Math.max(1, ep.duration_secs || p.duration_secs || 1)
  return Math.min(100, Math.round((p.position_secs / dur) * 100))
}
const {
  showPushAction,
  canPushMedia,
  pushMenuLabel,
  isPushing: isPushingSync,
  pushMedia: pushMediaToSync,
} = usePushMediaToSync()
</script>

<template><MediaDetailTemplate
    :title="show?.title ?? ''"
    :subtitle="displaySubtitle"
    :cover="displayCover"
    aspect="poster"
    cover-style="plain"
    :fallback-icon="LuTv"
    :back-label="t('common.back')"
    :progress-percent="displayProgress.percent"
    :progress-label="displayProgress.label"
    :primary-action-label="primaryActionLabel"
    :primary-action-icon="LuPlay"
    :primary-action-to="primaryActionTo"
    :description="show?.summary ?? null"
    :tags="displayTags"
    :specs="showSpecs"
    :specs-title="t('detail.specsTitle')"
    :loading="loading"
    :error="error"
    @back="emit('back')"
    @retry="emit('retry')"
  >
    <template v-if="hasHeroMeta" #hero-meta>
      <div class="mt-1.5 flex flex-wrap items-center gap-2">
        <span
          v-if="show?.rating != null"
          class="inline-flex items-center gap-1 rounded-full bg-amber-500/15 px-2.5 py-0.5 text-xs font-semibold tabular-nums text-amber-500"
        >
          <LuStar class="size-3.5 shrink-0 fill-current" aria-hidden="true" />
          <span>{{ show.rating.toFixed(1) }}</span>
        </span>
        <span
          v-if="show?.content_rating"
          class="inline-flex items-center rounded-full border border-border/80 bg-muted/60 px-2 py-0.5 text-[11px] font-medium text-muted-foreground"
        >
          {{ show.content_rating }}
        </span>
        <span
          v-if="show?.original_title && show.original_title !== show.title"
          class="truncate text-xs text-muted-foreground"
        >
          {{ show.original_title }}
        </span>
        <span
          v-if="showTrackedStats.isTracked"
          class="text-xs font-medium inline-flex items-center gap-1.5 rounded-full bg-secondary px-2.5 py-0.5 text-secondary-foreground"
        >
          <LuCloud class="h-3.5 w-3.5 shrink-0" aria-hidden="true" /><span>
            {{
              t('online.trackedShowBadgeStatus', {
                cached: showTrackedStats.cached,
                total: showTrackedStats.total,
              })
            }}
          </span>
        </span>
      </div>
    </template><template v-if="detail" #overflow-menu="{ close }">
      <DropdownMenuItem
        v-if="showPushAction && detail.show.episode_count > 0"
        :disabled="!canPushMedia || isPushingSync(`video_show:${detail.show.id}`)"
        :title="!canPushMedia ? globalT('syncPush.adminOnlyHint') : undefined"
        @select="
          close();
          pushMediaToSync([{ kind: 'video_show', id: detail.show.id }], `video_show:${detail.show.id}`)
        "
      >
        <component :is="LuUploadCloud" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        <span class="flex-1 truncate">{{ isPushingSync(`video_show:${detail.show.id}`) ? globalT('syncPush.pushingBtn') : pushMenuLabel }}</span>
      </DropdownMenuItem>
      <template v-if="showTrackedStats.isTracked">
        <DropdownMenuItem :disabled="refreshingTrackedShow" @select="
            close();
            emit('refresh-tracked-show')
          "><component :is="LuRefreshCw" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ 
            refreshingTrackedShow
              ? t('online.refreshingTrackedShow')
              : t('online.refreshTrackedShow')
           }}</span></DropdownMenuItem><DropdownMenuItem v-if="showTrackedStats.uncached > 0" :disabled="cachingShow" @select="
            close();
            emit('cache-tracked-show')
          "><component :is="LuCloud" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ cachingShow ? t('online.cachingAllEpisodes') : t('online.cacheAllEpisodes') }}</span></DropdownMenuItem>
      </template><DropdownMenuItem v-if="isAdmin" @select="
          close();
          emit('scrape-show')
        "><component :is="LuSparkles" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ globalT('scraper.actionBtn') }}</span></DropdownMenuItem><DropdownMenuItem v-if="isAdmin" @select="
          close();
          emit('edit-show')
        "><component :is="LuPencil" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.editMetadata') }}</span></DropdownMenuItem><DropdownMenuItem @select="
          close();
          emit('refresh')
        "><component :is="LuRefreshCw" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.refresh') }}</span></DropdownMenuItem>
    </template><template v-if="detail" #overflow-danger="{ close }">
      <DropdownMenuItem variant="destructive" @select="
          close();
          emit('unbind')
        "><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ globalT('pool.unbindBtn') }}</span></DropdownMenuItem>
    </template><template v-if="detail">
      <!-- Level 1: Seasons Grid (always shown first, even for single-season shows) -->
      <section v-if="!activeSeasonGroup && detail.seasons.length > 0" class="space-y-3">
        <div class="flex items-center justify-between gap-2">
          <h2 class="text-base font-semibold tracking-tight text-foreground">
            {{ t('catalog.seasonsTitle') }}
            <span class="ml-1.5 text-xs font-normal text-muted-foreground tabular-nums">
              {{ detail.seasons.length }}
            </span>
          </h2>
        </div>
        <div class="grid grid-cols-2 gap-3.5 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5">
          <button
            v-for="sg in detail.seasons"
            :key="sg.season_number"
            type="button"
            class="group flex flex-col overflow-hidden rounded-lg bg-card text-left transition-colors duration-150 hover:bg-muted/80 focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-secondary cursor-pointer"
            @click="emit('update:selectedSeason', String(sg.season_number))"
          >
            <div class="relative w-full overflow-hidden">
              <MediaCoverImage
                :src="seasonPosterUrl(sg)"
                :alt="formatSeasonLabel(sg.season_number)"
                aspect="poster"
                cover-style="plain"
                :fallback-icon="LuTv"
                icon-size="md"
              >
                <span
                  class="pointer-events-none absolute right-2 bottom-2 rounded-sm bg-black/75 px-1.5 py-0.5 text-[11px] font-medium tabular-nums text-white"
                >
                  {{ t('common.episodesCount', { count: sg.episodes.length }) }}
                </span>
                <div
                  v-if="seasonProgressPercent(sg) > 0"
                  class="pointer-events-none absolute right-0 bottom-0 left-0"
                >
                  <Progress
                    :model-value="seasonProgressPercent(sg)"
                    :aria-label="`${formatSeasonLabel(sg.season_number)} ${seasonProgressPercent(sg)}%`"
                  />
                </div>
              </MediaCoverImage>
            </div>
            <div class="flex flex-col gap-0.5 p-2.5">
              <span class="truncate text-sm font-medium text-foreground">
                {{ formatSeasonLabel(sg.season_number) }}
              </span>
              <span class="truncate text-xs text-muted-foreground tabular-nums">
                {{
                  seasonWatchedCount(sg) > 0
                    ? t('common.watchedProgress', {
                        watched: seasonWatchedCount(sg),
                        total: sg.episodes.length,
                      })
                    : t('common.episodesCount', { count: sg.episodes.length })
                }}
              </span>
            </div>
          </button>
        </div>
      </section>

      <!-- Level 2: Episodes inside Selected Season -->
      <section v-else-if="activeSeasonGroup" class="space-y-3">
        <div class="flex flex-wrap items-center justify-between gap-2 border-b border-border/60 pb-2.5">
          <div class="flex items-center gap-2">
            <Button
              size="xs"
              variant="ghost"
              class="gap-1 px-2 text-muted-foreground hover:text-foreground"
              @click="emit('update:selectedSeason', '')"
            >
              <LuArrowLeft class="size-3.5 shrink-0" aria-hidden="true" />
              <span>{{ t('catalog.backToSeasons') }}</span>
            </Button>
            <span class="text-border">/</span>
            <h2 class="text-sm font-semibold text-foreground">
              {{ formatSeasonLabel(activeSeasonGroup.season_number) }}
            </h2>
            <span class="text-xs text-muted-foreground tabular-nums">
              {{ t('common.episodesCount', { count: activeSeasonGroup.episodes.length }) }}
            </span>
          </div>
          <div v-if="detail.seasons.length > 1" class="flex flex-wrap items-center gap-1">
            <Button
              v-for="sg in detail.seasons"
              :key="sg.season_number"
              size="xs"
              :variant="sg.season_number === activeSeasonGroup.season_number ? 'default' : 'outline'"
              class="h-7 rounded-md text-xs"
              @click="emit('update:selectedSeason', String(sg.season_number))"
            >
              {{ formatSeasonLabel(sg.season_number) }}
            </Button>
          </div>
        </div>

        <div v-if="activeSeasonGroup.episodes.length > 0" class="space-y-2">
        <div
          v-for="ep in activeSeasonGroup.episodes"
          :key="ep.id"
          class="group relative flex items-center gap-3.5 rounded-md bg-card p-2.5 transition-colors duration-150 hover:bg-muted"
        >
          <RouterLink
            :to="`/video/play/${encodeURIComponent(ep.id)}`"
            class="flex min-w-0 flex-1 items-center gap-3.5 outline-none focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-secondary"
          >
            <div class="relative w-32 shrink-0 overflow-hidden rounded-md bg-muted sm:w-40">
              <MediaCoverImage
                :src="buildPosterUrl(ep.poster_key, 360)"
                :alt="ep.title"
                aspect-class="aspect-video"
                rounded="rounded-md"
                :fallback-icon="LuFilm"
                fallback-icon-class="h-6 w-6 text-muted-foreground/50"
              >
                <span
                  v-if="ep.duration_secs > 0"
                  class="text-[11px] font-medium pointer-events-none absolute right-1.5 bottom-1.5 rounded-sm bg-black/75 px-1.5 py-0.5 tabular-nums text-white"
                >
                  {{ formatDuration(ep.duration_secs) }}
                </span><div
                  v-if="episodeProgressPercent(ep) > 0"
                  class="pointer-events-none absolute right-0 bottom-0 left-0"
                >
                  <Progress :model-value="episodeProgressPercent(ep)" :aria-label="`${ep.title} ${episodeProgressPercent(ep)}%`" />
                </div>
              </MediaCoverImage>
            </div><div class="min-w-0 flex-1 space-y-1">
              <div class="flex items-center gap-2">
                <span
                  v-if="formatEpisodeCode(ep)"
                  class="text-[11px] font-medium shrink-0 rounded-sm bg-muted px-1.5 py-0.5 font-mono text-muted-foreground"
                >
                  {{ formatEpisodeCode(ep) }}
                </span><h3 class="text-sm font-medium truncate text-foreground">
                  {{ ep.title }}
                </h3><span
                  v-if="ep.online_tracking"
                  class="text-[11px] font-medium shrink-0 rounded-sm px-1.5 py-0.5"
                  :class="ep.online_tracking.cached ? 'bg-secondary text-secondary-foreground' : 'bg-muted text-foreground'"
                >
                  {{
                    ep.online_tracking.cached
                      ? t('online.badgeCached')
                      : t('online.badgeOnlineStream')
                  }}
                </span><LuCheck
                  v-if="ep.progress?.completed"
                  class="h-4 w-4 shrink-0 text-success"
                  :aria-label="t('common.watched')"
                />
              </div><p
                v-if="ep.summary"
                class="text-xs line-clamp-2 text-muted-foreground"
              >
                {{ ep.summary }}
              </p><p
                v-else-if="ep.progress && !ep.progress.completed && ep.progress.position_secs > 0"
                class="text-xs tabular-nums text-muted-foreground"
              >
                {{ formatTime(ep.progress.position_secs) }} /
                {{ formatTime(ep.progress.duration_secs || ep.duration_secs) }}
              </p>
            </div>
          </RouterLink><div class="shrink-0">
            <DropdownMenu><DropdownMenuTrigger as-child><Button variant="ghost" size="icon-sm" :aria-label="t('common.moreActions')"><component :is="LuMoreVertical" class="size-4" aria-hidden="true" /></Button></DropdownMenuTrigger><DropdownMenuContent align="end" side="bottom"><DropdownMenuItem v-if="ep.online_tracking && !ep.online_tracking.cached" :disabled="cachingVideoIds.has(ep.id)" @select="
                    emit('cache-video', ep)
                  "><component :is="LuCloud" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('online.cacheVideoBtn') }}</span></DropdownMenuItem><DropdownMenuItem @select="
                    emit('toggle-watched', ep)
                  "><component :is="LuCheck" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ ep.progress?.completed ? t('common.markUnwatched') : t('common.markWatched') }}</span></DropdownMenuItem><DropdownMenuItem v-if="isAdmin" @select="
                    emit('edit-video', ep)
                  "><component :is="LuPencil" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.editMetadata') }}</span></DropdownMenuItem><DropdownMenuItem v-if="!ep.online_tracking || ep.online_tracking.cached" @select="
                    emit('download-video', ep.id)
                  "><component :is="LuDownload" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.download') }}</span></DropdownMenuItem><DropdownMenuItem v-if="showPushAction && (!ep.online_tracking || ep.online_tracking.cached)" :disabled="!canPushMedia || isPushingSync(`video:${ep.id}`)" :title="!canPushMedia ? globalT('syncPush.adminOnlyHint') : undefined" @select="pushMediaToSync([{ kind: 'video', id: ep.id }], `video:${ep.id}`)"><component :is="LuUploadCloud" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ isPushingSync(`video:${ep.id}`) ? globalT('syncPush.pushingBtn') : pushMenuLabel }}</span></DropdownMenuItem><div
                  v-if="isAdmin"
                  class="my-1 border-t border-border pt-1"
                  role="separator"
                >
                  <DropdownMenuItem variant="destructive" @select="
                      emit('delete-video', ep)
                    "><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.delete') }}</span></DropdownMenuItem>
                </div></DropdownMenuContent></DropdownMenu>
          </div>
        </div>
        </div>
        <MdEmptyState
          v-else
          compact
          :icon="LuFilm"
          :title="t('common.noResults')"
        />
      </section>
      <MdEmptyState
        v-else
        compact
        :icon="LuFilm"
        :title="t('common.noResults')"
      />
    </template>
  </MediaDetailTemplate></template>
