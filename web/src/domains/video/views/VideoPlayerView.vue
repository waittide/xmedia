<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import type { DanmakuMode } from '@/api/interactions'
import { CommentsPanel, VideoDanmakuMatchPanel } from '@/components/interactions'
import {
  type SelectOption,
} from '@/components/ui'
import { navigateBackOrFallback } from '@/composables/useBrowseSessionCache'
import { mpvCapabilities, probeMpvCapabilities, type MpvSubtitleInput } from '@/lib/mpvBridge'
import { usePreferencesStore } from '@/stores/preferences'
import { formatDuration } from '@/utils/format'
import {
  api,
  buildPosterUrl,
  buildSubtitleRawUrl,
  buildSubtitleVttUrl,
  buildVideoDirectStreamUrl,
  buildVideoDownloadUrl,
  buildVideoStreamUrl,
} from '../api'
import VideoPlayerShell, { type VideoPlayerEpisodeItem } from '../components/VideoPlayerShell.vue'
import {
  claimVideoAudioFocus,
  clearVideoMediaSession,
  updateVideoMediaSession,
  useVideoPlaybackCore,
  type VideoSubtitleTrackSpec,
} from '../composables/useVideoPlayerCore'
import { useVideoInteractions } from '../composables/useVideoInteractions'
import { useVideoI18n as useI18n } from '../i18n'
import {
  getSavedOnlineVideoQuality,
  onlineVideoApi,
  resolveOnlineVideoSubtitleUrl,
  saveOnlineVideoQualityPreference,
  type OnlineVideoSubtitle,
  type TrackedVideoPlayResponseDto,
} from '../onlineApi'
import { useVideoStore } from '../store'
import type { VideoDetailDto, VideoQualityProfile, VideoSummaryDto } from '../types'

interface ResolvedTrackedSubtitle extends OnlineVideoSubtitle {
  resolvedUrl: string
}

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const preferencesStore = usePreferencesStore()
const videoStore = useVideoStore()

const shellRef = ref<InstanceType<typeof VideoPlayerShell> | null>(null)

const detail = ref<VideoDetailDto | null>(null)
const trackedPlayResult = ref<TrackedVideoPlayResponseDto | null>(null)
const trackedStreamType = ref<'hls' | 'mp4'>('mp4')
const selectedTrackedQuality = ref<string>('')
const siblingVideos = ref<VideoSummaryDto[]>([])
const quality = ref<VideoQualityProfile>(preferencesStore.video.default_quality || 'auto')
const selectedAudioStream = ref<number | null>(null)
const selectedSubtitleId = ref<string>('off')
const loadingVideo = ref(true)
const commentsCount = ref<number | null>(null)

let activeAbort: AbortController | null = null
let progressSaveTimer: ReturnType<typeof setInterval> | null = null
let exitPersisted = false
let initRequestSeq = 0

const isUncachedTracked = computed(() =>
  Boolean(detail.value?.video.online_tracking && !detail.value.video.online_tracking.cached),
)

const {
  videoEl,
  mpvActive,
  mpvTracks,
  mpvAid,
  mpvSid,
  hlsLevels,
  hlsSelectedLevel,
  hlsActiveLevel,
  setHlsLevel,
  isPlaying,
  isBuffering,
  loadError,
  muted,
  volume,
  playbackRate,
  streamOffsetSecs,
  currentTimeSecs,
  rawDurationSecs,
  mediaController,
  videoBindings,
  loadMpvVideo,
  pausePlayback,
  seekPlayback,
  selectMpvAudioTrack,
  selectMpvSubtitleTrack,
  syncAudioGainToElement,
  stopAndClearVideoElement,
  toggleElementPlay,
  resumeFromMediaSession,
  onPlaybackRateChange,
  setVolume,
  adjustVolume,
  toggleMute,
  attachResolvedOnlineStream,
} = useVideoPlaybackCore({
  onAfterPause: () => {
    if (exitPersisted || videoEl.value?.ended) return
    void persistProgress()
  },
  onEnded: () => {
    void persistProgress(true, { bumpCatalog: true })
    if (preferencesStore.video.autoplay_next && nextEpisodeId.value) {
      navigateToVideo(nextEpisodeId.value)
    }
  },
  canReportError: () => Boolean(detail.value),
  getErrorMessage: () =>
    isUncachedTracked.value ? t('online.streamLoadFailed') : t('player.loadErrorDesc'),
})

watch(
  () => preferencesStore.video.default_quality,
  (next) => {
    const resolved = next || 'auto'
    if (resolved === quality.value) return
    quality.value = resolved
    if (detail.value && !isUncachedTracked.value) {
      loadStreamAt(currentTimeSecs.value, isPlaying.value)
    }
  },
)

const trackedOnlineInfo = computed(() => detail.value?.video.online_tracking ?? null)
const interactionTargetScope = computed<'local' | 'online'>(() =>
  trackedOnlineInfo.value ? 'online' : 'local',
)
const interactionTargetKey = computed(() => {
  const tracked = trackedOnlineInfo.value
  if (tracked) {
    const refKey = tracked.video_id || tracked.detail_url || tracked.play_url
    if (tracked.source_id && refKey) return `${tracked.source_id}::${refKey}`
  }
  return detail.value?.video.id ?? ''
})
const interactionSubKey = computed(() => trackedOnlineInfo.value?.play_url ?? '')

const interactions = useVideoInteractions({
  targetScope: interactionTargetScope,
  targetKey: interactionTargetKey,
  subKey: interactionSubKey,
  localVideoId: computed(() => detail.value?.video.id ?? null),
  onlineSourceId: computed(() => trackedOnlineInfo.value?.source_id ?? null),
  onlinePlayUrl: computed(() => trackedOnlineInfo.value?.play_url ?? null),
  onlineDetailUrl: computed(() => trackedOnlineInfo.value?.detail_url ?? null),
  onlineTargetId: computed(() => trackedOnlineInfo.value?.video_id ?? null),
  onlineGroupName: computed(() => trackedOnlineInfo.value?.group_name ?? null),
  currentTimeSecs,
})

async function handleSendDanmaku(payload: { text: string; mode: DanmakuMode; color: string }): Promise<void> {
  const created = await interactions.sendDanmaku(payload)
  if (created) {
    shellRef.value?.injectDanmaku(created)
  }
}

const activeShelfId = computed(() => {
  const raw = route.query.shelf
  return typeof raw === 'string' && raw.trim() ? raw.trim() : null
})

const isTranscodedStream = computed(() => {
  if (!detail.value || isUncachedTracked.value) return false
  if (quality.value === 'direct') return false
  if (quality.value !== 'auto') return true
  const defaultAudioIdx = detail.value.audio_streams[0]?.stream_index ?? null
  if (selectedAudioStream.value !== null && selectedAudioStream.value !== defaultAudioIdx) {
    return true
  }
  return !detail.value.video.can_direct_play
})

const resolvedTrackedSubtitles = computed<ResolvedTrackedSubtitle[]>(() => {
  const srcId =
    trackedPlayResult.value?.source_id ?? detail.value?.video.online_tracking?.source_id ?? null
  return (trackedPlayResult.value?.subtitles ?? [])
    .map((s) => ({
      ...s,
      resolvedUrl: resolveOnlineVideoSubtitleUrl(s.proxy_url, s.url, srcId),
    }))
    .filter((s) => Boolean(s.resolvedUrl))
})

const totalDurationSecs = computed(() => {
  const metaDur = detail.value?.video.duration_secs ?? 0
  if (metaDur > 0) return metaDur
  if (Number.isFinite(rawDurationSecs.value) && rawDurationSecs.value > 0) {
    return streamOffsetSecs.value + rawDurationSecs.value
  }
  return 0
})

const activeSubtitleTrack = computed<VideoSubtitleTrackSpec | null>(() => {
  if (!detail.value || !selectedSubtitleId.value || selectedSubtitleId.value === 'off') {
    return null
  }
  if (isUncachedTracked.value) {
    const match = /^online-(\d+)$/.exec(selectedSubtitleId.value)
    if (!match) return null
    const idx = Number.parseInt(match[1]!, 10)
    const sub = resolvedTrackedSubtitles.value[idx]
    if (!sub?.resolvedUrl) return null
    return {
      src: sub.resolvedUrl,
      srclang: sub.lang || 'und',
      label: sub.label || 'Subtitles',
    }
  }
  const matchedSub = detail.value.subtitles.find((s) => s.id === selectedSubtitleId.value)
  return {
    src: buildSubtitleVttUrl(
      detail.value.video.id,
      selectedSubtitleId.value,
      isTranscodedStream.value ? streamOffsetSecs.value : 0,
    ),
    srclang: matchedSub?.language || 'und',
    label: matchedSub?.label || 'Subtitles',
  }
})

const headerTitle = computed(() => detail.value?.video.title || '')

const headerSubtitle = computed(() => {
  const v = detail.value?.video
  if (!v) return ''
  const parts: string[] = []
  if (v.show_title) parts.push(v.show_title)
  if (v.season_number != null && v.episode_number != null) {
    parts.push(
      `S${String(v.season_number).padStart(2, '0')}E${String(v.episode_number).padStart(2, '0')}`,
    )
  }
  if (isUncachedTracked.value && trackedPlayResult.value) {
    parts.push(
      trackedStreamType.value === 'hls' ? t('online.streamTypeHls') : t('online.streamTypeMp4'),
    )
  }
  return parts.join(' · ')
})

const qualityOptions = computed<SelectOption[]>(() => [
  { value: 'auto', label: t('player.qualityAuto') },
  { value: 'direct', label: t('player.qualityDirect') },
  { value: 'p1080', label: t('player.quality1080p') },
  { value: 'p720', label: t('player.quality720p') },
  { value: 'p480', label: t('player.quality480p') },
])

const trackedPluginQualities = computed(() => trackedPlayResult.value?.qualities ?? [])

const useTrackedPluginQualities = computed(
  () =>
    isUncachedTracked.value &&
    trackedPluginQualities.value.length > 0 &&
    (trackedPluginQualities.value.length > 1 || hlsLevels.value.length <= 1),
)

const effectiveQualityOptions = computed<SelectOption[]>(() => {
  if (!detail.value) return []
  if (!isUncachedTracked.value) {
    return mpvActive.value ? [] : qualityOptions.value
  }
  if (useTrackedPluginQualities.value) {
    return trackedPluginQualities.value.map((q) => ({
      value: `plugin:${q.id}`,
      label: q.label,
    }))
  }
  if (trackedStreamType.value === 'hls' && hlsLevels.value.length > 1 && !mpvActive.value) {
    const activeLvl = hlsLevels.value.find((lvl) => lvl.index === hlsActiveLevel.value)
    const autoLabel =
      hlsSelectedLevel.value < 0 && activeLvl
        ? `${t('player.qualityAutoHls')} (${activeLvl.label})`
        : t('player.qualityAutoHls')
    return [
      { value: 'hls:-1', label: autoLabel },
      ...hlsLevels.value.map((lvl) => ({
        value: `hls:${lvl.index}`,
        label: lvl.label,
      })),
    ]
  }
  return []
})

const effectiveQualityValue = computed(() => {
  if (!detail.value) return ''
  if (!isUncachedTracked.value) {
    return mpvActive.value ? '' : quality.value
  }
  if (useTrackedPluginQualities.value) {
    const activeId =
      trackedPlayResult.value?.quality ||
      selectedTrackedQuality.value ||
      trackedPluginQualities.value[0]?.id ||
      ''
    return activeId ? `plugin:${activeId}` : ''
  }
  if (trackedStreamType.value === 'hls' && hlsLevels.value.length > 1 && !mpvActive.value) {
    return `hls:${hlsSelectedLevel.value}`
  }
  return ''
})

const mpvAudioTracks = computed(() => mpvTracks.value.filter((tr) => tr.type === 'audio'))
const mpvSubTracks = computed(() => mpvTracks.value.filter((tr) => tr.type === 'sub'))

const audioOptions = computed<SelectOption[]>(() => {
  if (mpvActive.value && mpvAudioTracks.value.length > 0) {
    return mpvAudioTracks.value.map((tr, idx) => {
      const parts = [
        tr.title || tr.lang?.toUpperCase() || `${t('player.audioTrack')} #${idx + 1}`,
        tr.codec ? tr.codec.toUpperCase() : '',
      ].filter(Boolean)
      return {
        value: `mpv-a-${tr.id}`,
        label: parts.join(' · '),
      }
    })
  }
  const streams = detail.value?.audio_streams ?? []
  return streams.map((s, idx) => {
    const parts = [
      s.title || s.language?.toUpperCase() || `${t('player.audioTrack')} #${idx + 1}`,
      s.codec.toUpperCase(),
      s.channels ? `${s.channels}ch` : '',
    ].filter(Boolean)
    return {
      value: String(s.stream_index),
      label: parts.join(' · '),
    }
  })
})

const effectiveAudioValue = computed(() => {
  if (mpvActive.value && mpvAudioTracks.value.length > 0) {
    const activeId = mpvAid.value ?? mpvAudioTracks.value[0]?.id
    return activeId != null ? `mpv-a-${activeId}` : ''
  }
  return String(selectedAudioStream.value ?? detail.value?.audio_streams[0]?.stream_index ?? 0)
})

const subtitleOptions = computed<SelectOption[]>(() => {
  if (mpvActive.value && mpvSubTracks.value.length > 0) {
    return [
      { value: 'off', label: t('player.subtitleOff') },
      ...mpvSubTracks.value.map((tr, idx) => {
        const parts = [
          tr.title || tr.lang?.toUpperCase() || `Sub #${idx + 1}`,
          tr.codec ? tr.codec.toUpperCase() : '',
        ].filter(Boolean)
        return {
          value: `mpv-s-${tr.id}`,
          label: parts.join(' · '),
        }
      }),
    ]
  }
  if (isUncachedTracked.value) {
    return [
      { value: 'off', label: t('player.subtitleOff') },
      ...resolvedTrackedSubtitles.value.map((sub, idx) => ({
        value: `online-${idx}`,
        label: sub.label || sub.lang || `Sub #${idx + 1}`,
      })),
    ]
  }
  return [
    { value: 'off', label: t('player.subtitleOff') },
    ...(detail.value?.subtitles ?? []).map((sub) => {
      const baseLabel =
        sub.source_kind === 'external' && sub.label.toLowerCase() === 'external'
          ? t('player.subtitleExternal')
          : sub.label
      const fmt = sub.codec_or_format ? sub.codec_or_format.toUpperCase() : ''
      const label = fmt && !baseLabel.toUpperCase().includes(fmt) ? `${baseLabel} · ${fmt}` : baseLabel
      return {
        value: sub.id,
        label,
      }
    }),
  ]
})

const effectiveSubtitleValue = computed(() => {
  if (mpvActive.value && mpvSubTracks.value.length > 0) {
    return mpvSid.value != null ? `mpv-s-${mpvSid.value}` : 'off'
  }
  return selectedSubtitleId.value
})

const currentSiblingIndex = computed(() => {
  const curId = detail.value?.video.id
  if (!curId || siblingVideos.value.length === 0) return -1
  return siblingVideos.value.findIndex((v) => v.id === curId)
})

const prevEpisodeId = computed<string | null>(() => {
  if (activeShelfId.value && currentSiblingIndex.value > 0) {
    return siblingVideos.value[currentSiblingIndex.value - 1]?.id ?? null
  }
  return detail.value?.prev_episode_id ?? null
})

const nextEpisodeId = computed<string | null>(() => {
  if (
    activeShelfId.value &&
    currentSiblingIndex.value >= 0 &&
    currentSiblingIndex.value + 1 < siblingVideos.value.length
  ) {
    return siblingVideos.value[currentSiblingIndex.value + 1]?.id ?? null
  }
  return detail.value?.next_episode_id ?? null
})

const episodeDrawerItems = computed<VideoPlayerEpisodeItem[]>(() => {
  const curId = detail.value?.video.id
  return siblingVideos.value.map((v) => {
    const epCode =
      v.season_number != null && v.episode_number != null
        ? `S${String(v.season_number).padStart(2, '0')}E${String(v.episode_number).padStart(2, '0')}`
        : ''
    const dur = v.duration_secs > 0 ? formatDuration(v.duration_secs) : ''
    return {
      id: v.id,
      label: epCode ? `${epCode} · ${v.title}` : v.title,
      subtitle: dur || undefined,
      active: v.id === curId,
      watched: Boolean(v.progress?.completed),
    }
  })
})

const downloadUrl = computed(() =>
  detail.value && !isUncachedTracked.value ? buildVideoDownloadUrl(detail.value.video.id) : null,
)

function syncMediaSession(d: VideoDetailDto): void {
  updateVideoMediaSession({
    title: d.video.title,
    artist: d.video.show_title || undefined,
    album:
      d.video.season_number != null
        ? t('catalog.seasonHeader', { season: d.video.season_number })
        : undefined,
    posterUrl: buildPosterUrl(d.video.poster_key, 512),
    onPlay: resumeFromMediaSession,
    onPause: pausePlayback,
    onSeekBy: (delta) => seekTo(currentTimeSecs.value + delta),
    onSeekTo: (target) => seekTo(target),
    onPrev: prevEpisodeId.value ? () => goToPrevEpisode() : null,
    onNext: nextEpisodeId.value ? () => goToNextEpisode() : null,
  })
}

async function loadSiblingQueue(d: VideoDetailDto, reqSeq: number): Promise<void> {
  try {
    if (activeShelfId.value) {
      const shelf = await api.getShelf(activeShelfId.value)
      if (reqSeq !== initRequestSeq) return
      siblingVideos.value = shelf.videos
      syncMediaSession(d)
      return
    }
    if (d.video.show_id) {
      const show = await api.getShow(d.video.show_id)
      if (reqSeq !== initRequestSeq) return
      siblingVideos.value = show.seasons.flatMap((sg) => sg.episodes)
      syncMediaSession(d)
      return
    }
    siblingVideos.value = []
  } catch {
    // ignore non-fatal sidebar queue errors
  }
}

function loadStreamAt(startSecs: number, autoPlay = true): void {
  const d = detail.value
  if (!d) return

  if (mpvCapabilities.value.videoAvailable) {
    const reqSeq = initRequestSeq
    const extSubs: MpvSubtitleInput[] = d.subtitles
      .filter((s) => s.id.startsWith('ext-'))
      .map((s) => ({
        id: s.id,
        url: buildSubtitleRawUrl(d.video.id, s.id),
        title: s.label,
        lang: s.language ?? null,
        select: s.id === selectedSubtitleId.value,
      }))
    const initialSubFf = selectedSubtitleId.value.startsWith('emb-')
      ? Number.parseInt(selectedSubtitleId.value.slice(4), 10)
      : Number.NaN
    void loadMpvVideo({
      url: buildVideoDirectStreamUrl(d.video.id),
      startSecs,
      autoPlay,
      subtitles: extSubs,
      initialAudioFfIndex: selectedAudioStream.value,
      initialSubtitleFfIndex: Number.isFinite(initialSubFf) ? initialSubFf : null,
      disableSubtitles: selectedSubtitleId.value === 'off',
      isStale: () => reqSeq !== initRequestSeq,
      errorMessage: t('player.loadErrorDesc'),
    })
    return
  }

  const el = videoEl.value
  if (!el) return

  claimVideoAudioFocus()
  loadError.value = null
  isBuffering.value = true

  const useServerOffset = isTranscodedStream.value && startSecs > 0
  streamOffsetSecs.value = useServerOffset ? Math.floor(startSecs) : 0
  currentTimeSecs.value = startSecs
  syncAudioGainToElement()

  mediaController.attachDirectWithSeek(
    buildVideoStreamUrl(
      d.video.id,
      quality.value,
      selectedAudioStream.value,
      streamOffsetSecs.value,
    ),
    {
      startSecs,
      playbackRate: playbackRate.value,
      applySeekOnMetadata: !useServerOffset,
      autoPlay,
      onPlayRejected: () => {
        isPlaying.value = false
        isBuffering.value = false
      },
    },
  )
}

async function loadTrackedOnlineStream(
  videoId: string,
  startSecs: number,
  reqSeq: number,
  signal: AbortSignal,
  qualityOverride?: string,
): Promise<void> {
  const trackedSourceId = detail.value?.video.online_tracking?.source_id ?? null
  const requestedQuality =
    qualityOverride ??
    (selectedTrackedQuality.value || getSavedOnlineVideoQuality(trackedSourceId) || null)
  const res = await onlineVideoApi.resolveTrackedPlay(videoId, {
    signal,
    quality: requestedQuality,
  })
  if (reqSeq !== initRequestSeq) return

  if (res.cached) {
    if (detail.value?.video.online_tracking) {
      detail.value = {
        ...detail.value,
        video: {
          ...detail.value.video,
          online_tracking: { ...detail.value.video.online_tracking, cached: true },
        },
      }
    }
    loadStreamAt(startSecs, true)
    return
  }

  trackedPlayResult.value = res
  if (res.quality) {
    selectedTrackedQuality.value = res.quality
  }
  const srcId = res.source_id ?? detail.value?.video.online_tracking?.source_id ?? null
  const onlineSubs: MpvSubtitleInput[] = (res.subtitles ?? [])
    .map((s, idx) => ({
      id: `online-${idx}`,
      url: resolveOnlineVideoSubtitleUrl(s.proxy_url, s.url, srcId),
      title: s.label || s.lang || `Sub #${idx + 1}`,
      lang: s.lang ?? null,
      select: selectedSubtitleId.value === `online-${idx}`,
    }))
    .filter((s) => Boolean(s.url))
  const kind = await attachResolvedOnlineStream({
    streamType: res.stream_type,
    streamUrl: res.stream_url || '',
    proxyStreamUrl: res.proxy_stream_url,
    sourceId: srcId,
    startSecs,
    subtitles: onlineSubs,
    isStale: () => reqSeq !== initRequestSeq,
    unsupportedHlsMessage: t('player.unsupportedHls'),
    defaultErrorMessage: t('online.streamLoadFailed'),
  })
  if (kind) {
    trackedStreamType.value = kind
  }
}

async function initVideo(): Promise<void> {
  const reqSeq = ++initRequestSeq
  activeAbort?.abort()
  const controller = new AbortController()
  activeAbort = controller
  exitPersisted = false
  stopAndClearVideoElement()
  trackedPlayResult.value = null
  selectedTrackedQuality.value = ''
  isPlaying.value = false
  loadingVideo.value = true
  isBuffering.value = false
  loadError.value = null
  rawDurationSecs.value = 0
  streamOffsetSecs.value = 0
  claimVideoAudioFocus()

  const id = String(route.params.id || '').trim()
  if (!id) {
    loadError.value = t('player.loadErrorDesc')
    loadingVideo.value = false
    return
  }

  try {
    await probeMpvCapabilities()
    const d = await api.getVideo(id)
    if (reqSeq !== initRequestSeq) return
    detail.value = d
    syncMediaSession(d)
    void loadSiblingQueue(d, reqSeq)

    const savedProg = d.video.progress
    if (savedProg?.selected_audio_stream != null) {
      selectedAudioStream.value = savedProg.selected_audio_stream
    } else {
      const defAudio = d.audio_streams.find((a) => a.is_default) ?? d.audio_streams[0]
      selectedAudioStream.value = defAudio ? defAudio.stream_index : null
    }

    if (d.video.online_tracking && !d.video.online_tracking.cached) {
      selectedSubtitleId.value = 'off'
    } else if (savedProg?.selected_subtitle) {
      selectedSubtitleId.value = savedProg.selected_subtitle
    } else {
      const defSub = d.subtitles.find((s) => s.is_default)
      selectedSubtitleId.value = defSub ? defSub.id : 'off'
    }

    const qStartRaw =
      typeof route.query.t === 'string' ? Number.parseFloat(route.query.t) : Number.NaN
    const resumePos =
      Number.isFinite(qStartRaw) && qStartRaw > 0
        ? qStartRaw
        : savedProg && !savedProg.completed && savedProg.position_secs > 3
          ? savedProg.position_secs
          : 0

    if (d.video.online_tracking && !d.video.online_tracking.cached) {
      await loadTrackedOnlineStream(d.video.id, resumePos, reqSeq, controller.signal)
    } else {
      loadStreamAt(resumePos, true)
    }
    shellRef.value?.showHud()
  } catch (err) {
    if (reqSeq !== initRequestSeq) return
    if (err instanceof Error && err.name === 'AbortError') return
    isPlaying.value = false
    isBuffering.value = false
    loadError.value = err instanceof Error && err.message ? err.message : t('player.loadErrorDesc')
  } finally {
    if (reqSeq === initRequestSeq) {
      loadingVideo.value = false
    }
  }
}

async function persistProgress(
  completedOverride?: boolean,
  options?: { bumpCatalog?: boolean },
): Promise<void> {
  const d = detail.value
  if (!d) return
  const roundedDur = Math.round(totalDurationSecs.value)
  const completedPayload =
    completedOverride !== undefined
      ? completedOverride
      : roundedDur > 0
        ? undefined
        : false
  try {
    await api.saveProgress(d.video.id, {
      position_secs: currentTimeSecs.value,
      duration_secs: roundedDur > 0 ? roundedDur : undefined,
      completed: completedPayload,
      selected_audio_stream: selectedAudioStream.value,
      selected_subtitle: selectedSubtitleId.value,
    })
    if (options?.bumpCatalog) {
      videoStore.bumpCatalogVersion()
    }
  } catch {
    // ignore transient network errors
  }
}

function togglePlay(): void {
  toggleElementPlay(Boolean(detail.value))
}

function seekTo(targetSecs: number): void {
  if (!detail.value) return
  const clamped = Math.max(0, Math.min(totalDurationSecs.value || targetSecs, targetSecs))
  if (mpvActive.value) {
    seekPlayback(clamped)
    void persistProgress()
    return
  }
  const el = videoEl.value
  if (!el) return
  if (!isTranscodedStream.value) {
    streamOffsetSecs.value = 0
    el.currentTime = clamped
    currentTimeSecs.value = clamped
  } else {
    loadStreamAt(clamped, !el.paused)
  }
  void persistProgress()
}

async function switchTrackedOnlineQuality(nextQuality: string): Promise<void> {
  const d = detail.value
  if (!d) return
  const reqSeq = ++initRequestSeq
  activeAbort?.abort()
  const controller = new AbortController()
  activeAbort = controller
  const resumeAt = currentTimeSecs.value
  stopAndClearVideoElement()
  isPlaying.value = false
  isBuffering.value = true
  loadError.value = null
  try {
    await loadTrackedOnlineStream(d.video.id, resumeAt, reqSeq, controller.signal, nextQuality)
  } catch (err) {
    if (reqSeq !== initRequestSeq) return
    if (err instanceof Error && err.name === 'AbortError') return
    isPlaying.value = false
    isBuffering.value = false
    loadError.value =
      err instanceof Error && err.message ? err.message : t('online.streamLoadFailed')
  }
}

function onQualityChange(val: string): void {
  const matchedOption = effectiveQualityOptions.value.find((opt) => opt.value === val)
  if (val.startsWith('hls:')) {
    const levelIdx = Number.parseInt(val.slice(4), 10)
    if (!Number.isFinite(levelIdx) || levelIdx === hlsSelectedLevel.value) return
    setHlsLevel(levelIdx)
    if (matchedOption) shellRef.value?.showOsd(matchedOption.label)
    return
  }
  if (val.startsWith('plugin:')) {
    const nextQuality = val.slice(7).trim()
    const currentActive = trackedPlayResult.value?.quality || selectedTrackedQuality.value
    if (!nextQuality || nextQuality === currentActive) return
    selectedTrackedQuality.value = nextQuality
    const srcId =
      trackedPlayResult.value?.source_id ?? detail.value?.video.online_tracking?.source_id ?? null
    saveOnlineVideoQualityPreference(srcId, nextQuality)
    if (matchedOption) shellRef.value?.showOsd(matchedOption.label)
    void switchTrackedOnlineQuality(nextQuality)
    return
  }
  const next = val as VideoQualityProfile
  if (next === quality.value) return
  quality.value = next
  preferencesStore.updateVideoPreferences({ default_quality: next })
  if (matchedOption) shellRef.value?.showOsd(matchedOption.label)
  if (!mpvActive.value) {
    loadStreamAt(currentTimeSecs.value, isPlaying.value)
  }
}

function onAudioStreamChange(val: string): void {
  if (mpvActive.value && val.startsWith('mpv-a-')) {
    const id = Number.parseInt(val.slice(6), 10)
    if (!Number.isFinite(id)) return
    selectMpvAudioTrack(id)
    const matched = mpvAudioTracks.value.find((tr) => tr.id === id)
    if (matched?.ffIndex != null) {
      selectedAudioStream.value = matched.ffIndex
    }
    void persistProgress()
    return
  }
  const nextIdx = Number.parseInt(val, 10)
  if (!Number.isFinite(nextIdx) || nextIdx === selectedAudioStream.value) return
  selectedAudioStream.value = nextIdx
  loadStreamAt(currentTimeSecs.value, isPlaying.value)
  void persistProgress()
}

function onSubtitleChange(val: string): void {
  if (mpvActive.value) {
    if (val === 'off') {
      selectedSubtitleId.value = 'off'
      selectMpvSubtitleTrack(null)
    } else if (val.startsWith('mpv-s-')) {
      const id = Number.parseInt(val.slice(6), 10)
      if (Number.isFinite(id)) {
        selectMpvSubtitleTrack(id)
        const matched = mpvSubTracks.value.find((tr) => tr.id === id)
        selectedSubtitleId.value = matched?.ffIndex != null ? `emb-${matched.ffIndex}` : val
      }
    }
    void persistProgress()
    return
  }
  selectedSubtitleId.value = val
  void persistProgress()
}

function navigateToVideo(videoId: string): void {
  if (!videoId || videoId === detail.value?.video.id) return
  void persistProgress()
  const query = activeShelfId.value ? { shelf: activeShelfId.value } : undefined
  void router.replace({ path: `/video/play/${encodeURIComponent(videoId)}`, query })
}

function goToPrevEpisode(): void {
  if (prevEpisodeId.value) navigateToVideo(prevEpisodeId.value)
}

function goToNextEpisode(): void {
  if (nextEpisodeId.value) navigateToVideo(nextEpisodeId.value)
}

function goBack(): void {
  if (!exitPersisted) {
    exitPersisted = true
    void persistProgress(undefined, { bumpCatalog: true })
  }
  const fallback = detail.value?.video.show_id
    ? `/video/item/${encodeURIComponent(detail.value.video.show_id)}`
    : detail.value?.video.id
      ? {
          path: `/video/item/${encodeURIComponent(detail.value.video.id)}`,
          query: { kind: 'movie' },
        }
      : '/video'
  navigateBackOrFallback(router, fallback, { replaceFallback: true })
}

function flushVideoProgressOnPageHide(): void {
  const d = detail.value
  if (!d || exitPersisted) return
  exitPersisted = true
  const roundedDur = Math.round(totalDurationSecs.value)
  api.saveProgressKeepalive(d.video.id, {
    position_secs: currentTimeSecs.value,
    duration_secs: roundedDur > 0 ? roundedDur : undefined,
    selected_audio_stream: selectedAudioStream.value,
    selected_subtitle: selectedSubtitleId.value === 'off' ? null : selectedSubtitleId.value,
  })
}

onMounted(() => {
  claimVideoAudioFocus()
  syncAudioGainToElement()
  void initVideo()
  window.addEventListener('pagehide', flushVideoProgressOnPageHide)
  progressSaveTimer = setInterval(() => {
    if (isPlaying.value) {
      void persistProgress()
    }
  }, 8000)
})

onBeforeUnmount(() => {
  initRequestSeq += 1
  activeAbort?.abort()
  activeAbort = null
  if (!exitPersisted) {
    exitPersisted = true
    void persistProgress(undefined, { bumpCatalog: true })
  }
  stopAndClearVideoElement()
  clearVideoMediaSession()
  if (progressSaveTimer) clearInterval(progressSaveTimer)
  window.removeEventListener('pagehide', flushVideoProgressOnPageHide)
})

watch(
  () => route.params.id,
  () => {
    void initVideo()
  },
)
</script>

<template><VideoPlayerShell
    ref="shellRef"
    :title="headerTitle"
    :subtitle="headerSubtitle"
    :description="detail?.video.summary ?? ''"
    :back-label="t('player.back')"
    :loading="loadingVideo"
    :loading-text="t('player.loading')"
    :buffering="isBuffering"
    :error="loadError"
    :error-title="t('player.loadErrorTitle')"
    :show-retry="true"
    :is-playing="isPlaying"
    :current-time="currentTimeSecs"
    :duration="totalDurationSecs"
    :volume="volume"
    :muted="muted"
    :playback-rate="playbackRate"
    :has-prev="Boolean(prevEpisodeId)"
    :has-next="Boolean(nextEpisodeId)"
    :show-footer="Boolean(detail)"
    :header-select-value="isUncachedTracked || mpvActive ? '' : quality"
    :header-select-options="detail && !isUncachedTracked && !mpvActive ? qualityOptions : []"
    :header-select-aria-label="t('player.quality')"
    :quality-value="effectiveQualityValue"
    :quality-options="effectiveQualityOptions"
    :audio-value="effectiveAudioValue"
    :audio-options="isUncachedTracked && !mpvActive ? [] : audioOptions"
    :subtitle-value="effectiveSubtitleValue"
    :subtitle-options="subtitleOptions"
    :download-url="downloadUrl"
    :episodes="episodeDrawerItems"
    :video-element="videoEl"
    :video-bindings="videoBindings"
    :subtitle-track="activeSubtitleTrack"
    :native-mpv-active="mpvActive"
    :enable-interactions="Boolean(interactionTargetKey)"
    :danmaku-items="interactions.mergedDanmaku.value"
    :danmaku-settings="interactions.danmakuSettings.value"
    :danmaku-sending="interactions.sendingDanmaku.value"
    :comments-count="commentsCount"
    @update:danmaku-settings="interactions.danmakuSettings.value = $event"
    @send-danmaku="handleSendDanmaku"
    @back="goBack"
    @retry="initVideo"
    @toggle-play="togglePlay"
    @seek="seekTo"
    @seek-delta="seekTo(currentTimeSecs + $event)"
    @prev="goToPrevEpisode"
    @next="goToNextEpisode"
    @update:volume="setVolume"
    @adjust-volume="adjustVolume"
    @toggle-mute="toggleMute"
    @update:playback-rate="onPlaybackRateChange"
    @header-select-change="onQualityChange"
    @update:quality="onQualityChange"
    @update:audio="onAudioStreamChange"
    @update:subtitle="onSubtitleChange"
    @select-episode="navigateToVideo"
  >
    <template #comments-sheet>
      <CommentsPanel
        media-kind="video"
        :target-scope="interactionTargetScope"
        :target-key="interactionTargetKey"
        :sub-key="interactionSubKey"
        :plugin-loader="interactions.pluginCommentsLoader.value"
        compact
        @total-count-change="commentsCount = $event"
      />
    </template>
    <template #danmaku-match-sheet>
      <VideoDanmakuMatchPanel
        :default-query="detail?.video.show_title || detail?.video.title || headerTitle"
        :episode-label="detail?.video.show_title ? detail.video.title : ''"
        :local-video-id="detail?.video.id ?? null"
        :has-uploaded-xml="interactions.hasUploadedXml.value"
        :active-external-label="interactions.activeExternalLabel.value"
        @loaded-external="interactions.applyExternalDanmaku"
        @clear-external="interactions.clearExternalDanmaku"
        @xml-updated="interactions.applyLocalXmlDanmaku"
        @xml-deleted="interactions.clearLocalXmlDanmaku"
      />
    </template>
  </VideoPlayerShell></template>
