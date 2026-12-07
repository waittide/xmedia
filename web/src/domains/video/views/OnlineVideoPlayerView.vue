<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { LuLibrary } from 'vue-icons-plus/lu'
import type { DanmakuMode } from '@/api/interactions'
import { CommentsPanel, VideoDanmakuMatchPanel } from '@/components/interactions'
import {
  Button,
  type SelectOption,
} from '@/components/ui'
import { navigateBackOrFallback } from '@/composables/useBrowseSessionCache'
import type { MpvSubtitleInput } from '@/lib/mpvBridge'
import {
  libraryRoute,
  useOnlineItemState,
  type OnlineItemMetadataInput,
  type PlayPosition,
} from '@/sources'
import { usePreferencesStore } from '@/stores/preferences'
import { useSnackbarStore } from '@/stores/snackbar'
import { api as videoApi } from '../api'
import VideoPlayerShell, { type VideoPlayerEpisodeItem } from '../components/VideoPlayerShell.vue'
import {
  buildOnlineVideoDetailRoute,
  buildOnlineVideoPlayRoute,
  buildOnlineVideoTrackedRef,
  hydrateOnlineVideoPlayerContext,
  readQueryString,
  writeStoredPlayerContext,
} from '../composables/useOnlineVideoContext'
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
  resolveOnlineVideoPosterUrl,
  resolveOnlineVideoSubtitleUrl,
  saveOnlineVideoQualityPreference,
  type OnlineVideoEpisode,
  type OnlineVideoPlayGroup,
  type OnlineVideoPlayResponseDto,
  type OnlineVideoSubtitle,
} from '../onlineApi'
import { useVideoStore } from '../store'

interface ResolvedOnlineVideoSubtitle extends OnlineVideoSubtitle {
  resolvedUrl: string
}

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const preferencesStore = usePreferencesStore()
const videoStore = useVideoStore()
const snackbar = useSnackbarStore()
const trackingToLibrary = ref(false)

const shellRef = ref<InstanceType<typeof VideoPlayerShell> | null>(null)

const sourceId = ref('')
const sourceName = ref('')
const videoId = ref('')
const detailUrl = ref('')
const title = ref('')
const coverUrl = ref<string | null>(null)
const proxyCoverUrl = ref<string | null>(null)

const playGroups = ref<OnlineVideoPlayGroup[]>([])
const activeGroupName = ref('')
const currentEpisodeIndex = ref(0)
const currentPlayUrl = ref('')

const playResult = ref<OnlineVideoPlayResponseDto | null>(null)
const activeStreamType = ref<'hls' | 'mp4'>('mp4')
const selectedOnlineQuality = ref<string>('')
const selectedSubtitleIdx = ref<string>('off')
const loadingStream = ref(true)
const commentsCount = ref<number | null>(null)

let playSeq = 0
let detailSeq = 0
let syncUrlSeq = 0
let syncingUrl = false
let unmounted = false
let detailAbortController: AbortController | null = null
let playAbortController: AbortController | null = null

const {
  videoEl,
  mpvActive,
  mpvTracks,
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
  currentTimeSecs,
  rawDurationSecs: durationSecs,
  videoBindings,
  pausePlayback,
  seekPlayback,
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
  onEnded: () => {
    commitOnlineVideoProgress({ immediate: true, completed: !hasNextEpisode.value })
    if (preferencesStore.video.autoplay_next && hasNextEpisode.value) {
      goToNextEpisode()
    }
  },
  getErrorMessage: () => t('online.streamLoadFailed'),
})

const onlineTrackedRef = computed(() =>
  buildOnlineVideoTrackedRef({
    sourceId: sourceId.value,
    detailUrl: detailUrl.value,
    videoId: videoId.value,
    ref: currentPlayUrl.value,
    title: title.value,
    cover: coverUrl.value,
    sourceName: sourceName.value,
  }),
)

const onlineItemMeta = computed<OnlineItemMetadataInput | null>(() => {
  if (!sourceId.value) return null
  return {
    title: title.value || currentEpisode.value?.name || sourceName.value || 'Video',
    subtitle: currentEpisode.value?.name || sourceName.value || null,
    coverUrl: coverUrl.value || null,
    extra: {
      ...(videoId.value ? { vid: videoId.value } : {}),
      ...(detailUrl.value ? { detail_url: detailUrl.value } : {}),
      ...(currentPlayUrl.value ? { play_url: currentPlayUrl.value } : {}),
      ...(activeGroupName.value ? { group_name: activeGroupName.value } : {}),
    },
  }
})

const onlineItemState = useOnlineItemState(onlineTrackedRef, onlineItemMeta)
let lastRecordedVideoPosAtMs = 0

function buildOnlineVideoPlayPosition(completed = false): PlayPosition {
  return {
    unitIndex: currentEpisodeIndex.value,
    unitKey: currentPlayUrl.value || undefined,
    unitTitle: currentEpisode.value?.name || undefined,
    unitGroup: activeGroupName.value || undefined,
    position: Math.max(0, Math.floor(currentTimeSecs.value || 0)),
    duration: durationSecs.value > 0 ? Math.floor(durationSecs.value) : undefined,
    totalUnits: activeEpisodes.value.length > 0 ? activeEpisodes.value.length : undefined,
    completed,
  }
}

function commitOnlineVideoProgress(opts?: {
  immediate?: boolean
  keepalive?: boolean
  completed?: boolean
}): void {
  if (!onlineTrackedRef.value) return
  const pos = buildOnlineVideoPlayPosition(opts?.completed ?? false)
  if (opts?.keepalive) {
    onlineItemState.flushProgressKeepalive(pos)
  } else {
    onlineItemState.saveProgress(pos, { immediate: opts?.immediate })
  }
}

watch(currentTimeSecs, () => {
  if (!isPlaying.value || !onlineTrackedRef.value) return
  const now = Date.now()
  if (now - lastRecordedVideoPosAtMs < 5000) return
  lastRecordedVideoPosAtMs = now
  commitOnlineVideoProgress()
})

watch(isPlaying, (playing, prev) => {
  if (!onlineTrackedRef.value) return
  if (playing) {
    lastRecordedVideoPosAtMs = Date.now()
    commitOnlineVideoProgress({ immediate: true })
  } else if (prev) {
    commitOnlineVideoProgress({ immediate: true })
  }
})

const activeGroup = computed<OnlineVideoPlayGroup | null>(() => {
  if (playGroups.value.length === 0) return null
  return (
    playGroups.value.find((g) => g.name === activeGroupName.value) ??
    playGroups.value[0] ??
    null
  )
})

const activeEpisodes = computed<OnlineVideoEpisode[]>(() => activeGroup.value?.episodes ?? [])

const currentEpisode = computed<OnlineVideoEpisode | null>(
  () => activeEpisodes.value[currentEpisodeIndex.value] ?? null,
)

const hasPrevEpisode = computed(() => currentEpisodeIndex.value > 0)
const hasNextEpisode = computed(
  () => currentEpisodeIndex.value >= 0 && currentEpisodeIndex.value + 1 < activeEpisodes.value.length,
)

const groupOptions = computed<SelectOption[]>(() =>
  playGroups.value.map((g) => ({
    value: g.name,
    label: g.name,
    badge: g.episodes.length,
  })),
)

const safeSubtitles = computed<ResolvedOnlineVideoSubtitle[]>(() =>
  (playResult.value?.subtitles ?? [])
    .map((s) => ({
      ...s,
      resolvedUrl: resolveOnlineVideoSubtitleUrl(s.proxy_url, s.url, sourceId.value),
    }))
    .filter((s) => Boolean(s.resolvedUrl)),
)

const mpvSubTracks = computed(() => mpvTracks.value.filter((tr) => tr.type === 'sub'))

const subtitleOptions = computed<SelectOption[]>(() => {
  if (mpvActive.value && mpvSubTracks.value.length > 0) {
    return [
      { value: 'off', label: t('player.subtitleOff') },
      ...mpvSubTracks.value.map((tr, idx) => ({
        value: `mpv-s-${tr.id}`,
        label: tr.title || tr.lang?.toUpperCase() || `Sub #${idx + 1}`,
      })),
    ]
  }
  return [
    { value: 'off', label: t('player.subtitleOff') },
    ...safeSubtitles.value.map((sub, idx) => ({
      value: String(idx),
      label: sub.label || sub.lang || `Sub #${idx + 1}`,
    })),
  ]
})

const effectiveSubtitleValue = computed(() => {
  if (mpvActive.value && mpvSubTracks.value.length > 0) {
    return mpvSid.value != null ? `mpv-s-${mpvSid.value}` : 'off'
  }
  return selectedSubtitleIdx.value
})

const activeSubtitleTrack = computed<VideoSubtitleTrackSpec | null>(() => {
  if (selectedSubtitleIdx.value === 'off') return null
  const idx = Number.parseInt(selectedSubtitleIdx.value, 10)
  if (!Number.isFinite(idx) || idx < 0) return null
  const sub = safeSubtitles.value[idx]
  if (!sub?.resolvedUrl) return null
  return {
    src: sub.resolvedUrl,
    srclang: sub.lang || 'und',
    label: sub.label || 'Subtitles',
  }
})

// Single top-bar combobox: Play Line (when multiple lines), or Subtitle (when 1 line + subtitles available)
const headerSelectMode = computed<'line' | 'subtitle' | 'none'>(() => {
  if (playGroups.value.length > 1) return 'line'
  if (safeSubtitles.value.length > 0) return 'subtitle'
  return 'none'
})

const headerSelectOptions = computed<SelectOption[]>(() => {
  if (headerSelectMode.value === 'line') return groupOptions.value
  if (headerSelectMode.value === 'subtitle') return subtitleOptions.value
  return []
})

const headerSelectValue = computed(() => {
  if (headerSelectMode.value === 'line') return activeGroupName.value
  if (headerSelectMode.value === 'subtitle') return selectedSubtitleIdx.value
  return ''
})

const headerSelectAriaLabel = computed(() =>
  headerSelectMode.value === 'line' ? t('player.lineLabel') : t('player.subtitles'),
)

const pluginQualities = computed(() => playResult.value?.qualities ?? [])

const usePluginQualities = computed(
  () =>
    pluginQualities.value.length > 0 &&
    (pluginQualities.value.length > 1 || hlsLevels.value.length <= 1),
)

const qualityOptions = computed<SelectOption[]>(() => {
  if (usePluginQualities.value) {
    return pluginQualities.value.map((q) => ({
      value: `plugin:${q.id}`,
      label: q.label,
    }))
  }
  if (activeStreamType.value === 'hls' && hlsLevels.value.length > 1 && !mpvActive.value) {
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

const qualityValue = computed(() => {
  if (usePluginQualities.value) {
    const activeId =
      playResult.value?.quality ||
      selectedOnlineQuality.value ||
      pluginQualities.value[0]?.id ||
      ''
    return activeId ? `plugin:${activeId}` : ''
  }
  if (activeStreamType.value === 'hls' && hlsLevels.value.length > 1 && !mpvActive.value) {
    return `hls:${hlsSelectedLevel.value}`
  }
  return ''
})

const interactionTargetKey = computed(() => {
  const refKey = videoId.value || detailUrl.value || currentPlayUrl.value
  return sourceId.value && refKey ? `${sourceId.value}::${refKey}` : ''
})

const interactions = useVideoInteractions({
  targetScope: computed(() => 'online'),
  targetKey: interactionTargetKey,
  subKey: computed(() => currentPlayUrl.value || ''),
  localVideoId: computed(() => null),
  onlineSourceId: computed(() => sourceId.value || null),
  onlinePlayUrl: computed(() => currentPlayUrl.value || null),
  onlineDetailUrl: computed(() => detailUrl.value || null),
  onlineTargetId: computed(() => videoId.value || null),
  onlineGroupName: computed(() => activeGroupName.value || null),
  currentTimeSecs,
})

async function handleSendDanmaku(payload: { text: string; mode: DanmakuMode; color: string }): Promise<void> {
  const created = await interactions.sendDanmaku(payload)
  if (created) {
    shellRef.value?.injectDanmaku(created)
  }
}

const headerTitle = computed(() => title.value || sourceName.value || 'Online Video')

const headerSubtitle = computed(() => {
  const parts: string[] = []
  if (currentEpisode.value?.name) parts.push(currentEpisode.value.name)
  if (activeGroupName.value) parts.push(t('online.switchLine', { name: activeGroupName.value }))
  if (playResult.value) {
    parts.push(
      activeStreamType.value === 'hls' ? t('online.streamTypeHls') : t('online.streamTypeMp4'),
    )
  }
  return parts.join(' · ')
})

const episodeDrawerItems = computed<VideoPlayerEpisodeItem[]>(() =>
  activeEpisodes.value.map((ep, idx) => ({
    id: String(idx),
    label: ep.name,
    active: idx === currentEpisodeIndex.value,
    disabled: !ep.play_url,
  })),
)

function persistPlayerContext(): void {
  if (!sourceId.value || !currentPlayUrl.value) return
  writeStoredPlayerContext({
    sourceId: sourceId.value,
    sourceName: sourceName.value || undefined,
    videoId: videoId.value || undefined,
    detailUrl: detailUrl.value || undefined,
    title: title.value || undefined,
    coverUrl: coverUrl.value,
    proxyCoverUrl: proxyCoverUrl.value,
    groupName: activeGroupName.value || undefined,
    episodeIndex: currentEpisodeIndex.value,
    episodeName: currentEpisode.value?.name,
    playUrl: currentPlayUrl.value,
    playGroups: playGroups.value,
  })
}

function applyHydratedContext(): void {
  const ctx = hydrateOnlineVideoPlayerContext(route)
  sourceId.value = ctx.sourceId
  selectedOnlineQuality.value = getSavedOnlineVideoQuality(ctx.sourceId) ?? ''
  sourceName.value = ctx.sourceName
  videoId.value = ctx.videoId
  detailUrl.value = ctx.detailUrl
  title.value = ctx.title
  coverUrl.value = ctx.coverUrl
  proxyCoverUrl.value = ctx.proxyCoverUrl
  playGroups.value = ctx.playGroups
  activeGroupName.value = ctx.activeGroupName
  currentEpisodeIndex.value = ctx.currentEpisodeIndex
  currentPlayUrl.value = ctx.currentPlayUrl
}

async function handleTrackToLibrary(): Promise<void> {
  if (
    trackingToLibrary.value ||
    !sourceId.value ||
    (!videoId.value && !detailUrl.value)
  ) {
    return
  }
  trackingToLibrary.value = true
  try {
    const res = await onlineVideoApi.trackOnlineVideo({
      source_id: sourceId.value,
      video_id: videoId.value || null,
      detail_url: detailUrl.value || null,
      group_name: activeGroupName.value || null,
    })

    let targetVideoId: string | null = null
    if (res.kind === 'show' && res.show) {
      const allEps = res.show.seasons.flatMap((s) => s.episodes)
      const curEp = currentEpisode.value
      const matched =
        (curEp
          ? allEps.find(
              (ep) =>
                ep.episode_number === currentEpisodeIndex.value + 1 ||
                ep.title === curEp.name,
            )
          : undefined) ??
        allEps[currentEpisodeIndex.value] ??
        allEps[0]
      targetVideoId = matched?.id ?? null
    } else if (res.video) {
      targetVideoId = res.video.id
    }

    if (targetVideoId && currentTimeSecs.value > 1) {
      try {
        await videoApi.saveProgress(targetVideoId, {
          position_secs: Math.round(currentTimeSecs.value),
          duration_secs: durationSecs.value > 0 ? Math.round(durationSecs.value) : undefined,
          completed: false,
        })
      } catch {
        // Non-fatal: still transition to local player even if initial progress transfer fails
      }
    }

    videoStore.bumpCatalogVersion()
    void videoStore.refreshSidebar(true)
    snackbar.show({ message: t('online.trackedToLibraryToast') })

    if (targetVideoId) {
      stopAndClearVideoElement()
      clearVideoMediaSession()
      await router.replace(`/video/play/${encodeURIComponent(targetVideoId)}`)
    }
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    trackingToLibrary.value = false
  }
}

async function fetchDetailFallbackIfNeeded(): Promise<boolean> {
  if (playGroups.value.length > 0 && currentPlayUrl.value) return false
  if (!sourceId.value || (!videoId.value && !detailUrl.value)) return false

  detailAbortController?.abort()
  const controller = new AbortController()
  detailAbortController = controller
  const seq = ++detailSeq
  try {
    const res = await onlineVideoApi.detail(
      sourceId.value,
      {
        video_id: videoId.value || null,
        detail_url: detailUrl.value || null,
      },
      { signal: controller.signal },
    )
    if (unmounted || controller.signal.aborted || seq !== detailSeq) return false

    if (!title.value && res.title) title.value = res.title
    if (!sourceName.value && res.source_name) sourceName.value = res.source_name
    if (!coverUrl.value && res.cover_url) coverUrl.value = res.cover_url
    if (!proxyCoverUrl.value && res.proxy_cover_url) proxyCoverUrl.value = res.proxy_cover_url
    if (res.id && !videoId.value) videoId.value = res.id

    const groups = res.play_groups ?? []
    if (groups.length > 0) {
      playGroups.value = groups
      if (!groups.some((g) => g.name === activeGroupName.value)) {
        activeGroupName.value = groups[0]!.name
      }
      const grp = groups.find((g) => g.name === activeGroupName.value) ?? groups[0]!
      if (currentPlayUrl.value) {
        const idx = grp.episodes.findIndex((e) => e.play_url === currentPlayUrl.value)
        if (idx >= 0) currentEpisodeIndex.value = idx
      } else if (grp.episodes[currentEpisodeIndex.value]) {
        currentPlayUrl.value = grp.episodes[currentEpisodeIndex.value]!.play_url
      } else if (grp.episodes[0]) {
        currentEpisodeIndex.value = 0
        currentPlayUrl.value = grp.episodes[0].play_url
      }
    }
    persistPlayerContext()
    return true
  } catch {
    return false
  }
}

function syncMediaSession(): void {
  updateVideoMediaSession({
    title: currentEpisode.value?.name
      ? `${title.value || sourceName.value || 'Video'} · ${currentEpisode.value.name}`
      : title.value || 'Online Video',
    artist: sourceName.value || undefined,
    posterUrl:
      resolveOnlineVideoPosterUrl(proxyCoverUrl.value, coverUrl.value, sourceId.value) || null,
    onPlay: resumeFromMediaSession,
    onPause: pausePlayback,
    onSeekBy: (delta) => seekTo(currentTimeSecs.value + delta),
    onSeekTo: (target) => seekTo(target),
    onPrev: hasPrevEpisode.value ? () => goToPrevEpisode() : null,
    onNext: hasNextEpisode.value ? () => goToNextEpisode() : null,
  })
}

async function loadPlay(options?: {
  preserveTimeSecs?: number
  qualityOverride?: string
}): Promise<void> {
  playAbortController?.abort()
  const controller = new AbortController()
  playAbortController = controller
  const seq = ++playSeq
  const requestedPreserve = options?.preserveTimeSecs ?? 0
  const requestedQuality =
    options?.qualityOverride ??
    (selectedOnlineQuality.value || getSavedOnlineVideoQuality(sourceId.value) || null)

  // Immediately clear stale stream badge, subtitle track, and previous stream (E2E T2-F16-10)
  stopAndClearVideoElement()
  playResult.value = null
  selectedSubtitleIdx.value = 'off'
  claimVideoAudioFocus()
  isPlaying.value = false
  loadingStream.value = true
  isBuffering.value = false
  loadError.value = null
  currentTimeSecs.value = requestedPreserve > 0 ? requestedPreserve : 0
  durationSecs.value = 0

  if (!sourceId.value) {
    loadingStream.value = false
    loadError.value = t('online.missingPlayerContext')
    return
  }

  if (!currentPlayUrl.value) {
    await fetchDetailFallbackIfNeeded()
    if (unmounted || controller.signal.aborted || seq !== playSeq) return
  }

  if (!currentPlayUrl.value) {
    loadingStream.value = false
    loadError.value = t('online.missingPlayerContext')
    return
  }

  persistPlayerContext()
  syncMediaSession()

  try {
    const res = await onlineVideoApi.play(
      sourceId.value,
      currentPlayUrl.value,
      activeGroupName.value || null,
      { signal: controller.signal, quality: requestedQuality },
    )
    if (unmounted || controller.signal.aborted || seq !== playSeq) return
    playResult.value = res

    const onlineSubs: MpvSubtitleInput[] = (res.subtitles ?? [])
      .map((s, idx) => ({
        id: `online-${idx}`,
        url: resolveOnlineVideoSubtitleUrl(s.proxy_url, s.url, sourceId.value),
        title: s.label || s.lang || `Sub #${idx + 1}`,
        lang: s.lang ?? null,
        select: idx === 0 && selectedSubtitleIdx.value !== 'off',
      }))
      .filter((s) => Boolean(s.url))

    const kind = await attachResolvedOnlineStream({
      streamType: res.stream_type,
      streamUrl: res.stream_url,
      proxyStreamUrl: res.proxy_stream_url,
      sourceId: sourceId.value,
      startSecs: requestedPreserve,
      subtitles: onlineSubs,
      isStale: () => unmounted || controller.signal.aborted || seq !== playSeq,
      unsupportedHlsMessage: t('player.unsupportedHls'),
      defaultErrorMessage: t('online.streamLoadFailed'),
    })
    if (!kind) return
    activeStreamType.value = kind
    commitOnlineVideoProgress({ immediate: true })

    shellRef.value?.showHud()
  } catch (err) {
    if (
      unmounted ||
      controller.signal.aborted ||
      seq !== playSeq ||
      (err instanceof Error && err.name === 'AbortError')
    ) {
      return
    }
    isPlaying.value = false
    isBuffering.value = false
    loadError.value = err instanceof Error && err.message ? err.message : t('online.streamLoadFailed')
  } finally {
    if (!unmounted && !controller.signal.aborted && seq === playSeq) {
      loadingStream.value = false
    }
  }
}

function selectEpisode(
  epIndex: number,
  groupNameOverride?: string,
  opts?: { preserveTimeSecs?: number },
): void {
  const targetGroupName = groupNameOverride || activeGroupName.value
  const targetGroup = playGroups.value.find((g) => g.name === targetGroupName) ?? activeGroup.value
  if (!targetGroup || !targetGroup.episodes[epIndex]) return

  const ep = targetGroup.episodes[epIndex]!
  activeGroupName.value = targetGroup.name
  currentEpisodeIndex.value = epIndex
  currentPlayUrl.value = ep.play_url
  persistPlayerContext()

  const targetRoute = buildOnlineVideoPlayRoute({
    sourceId: sourceId.value,
    detailUrl: detailUrl.value,
    videoId: videoId.value,
    playUrl: ep.play_url,
    groupName: targetGroup.name,
    episodeIndex: epIndex,
    title: title.value,
    cover: coverUrl.value,
    sourceName: sourceName.value,
  })

  const seq = ++syncUrlSeq
  syncingUrl = true
  void router.replace(targetRoute).finally(() =>
    nextTick(() => {
      if (seq === syncUrlSeq) {
        syncingUrl = false
      }
    }),
  )
  void loadPlay({ preserveTimeSecs: opts?.preserveTimeSecs ?? 0 })
}

function onGroupChange(nextGroupName: string): void {
  const grp = playGroups.value.find((g) => g.name === nextGroupName)
  if (!grp || grp.episodes.length === 0) return
  const preserveSecs = currentTimeSecs.value
  const targetIdx = grp.episodes[currentEpisodeIndex.value] ? currentEpisodeIndex.value : 0
  selectEpisode(targetIdx, grp.name, { preserveTimeSecs: preserveSecs })
}

function onSubtitleChange(val: string): void {
  if (mpvActive.value) {
    if (val === 'off') {
      selectedSubtitleIdx.value = 'off'
      selectMpvSubtitleTrack(null)
    } else if (val.startsWith('mpv-s-')) {
      const id = Number.parseInt(val.slice(6), 10)
      if (Number.isFinite(id)) {
        selectMpvSubtitleTrack(id)
        selectedSubtitleIdx.value = val
      }
    }
    return
  }
  selectedSubtitleIdx.value = val
}

function onQualityChange(val: string): void {
  const matchedOption = qualityOptions.value.find((opt) => opt.value === val)
  if (val.startsWith('hls:')) {
    const levelIdx = Number.parseInt(val.slice(4), 10)
    if (!Number.isFinite(levelIdx) || levelIdx === hlsSelectedLevel.value) return
    setHlsLevel(levelIdx)
    if (matchedOption) shellRef.value?.showOsd(matchedOption.label)
    return
  }
  if (val.startsWith('plugin:')) {
    const nextQuality = val.slice(7).trim()
    const currentActive = playResult.value?.quality || selectedOnlineQuality.value
    if (!nextQuality || nextQuality === currentActive) return
    selectedOnlineQuality.value = nextQuality
    saveOnlineVideoQualityPreference(sourceId.value, nextQuality)
    if (matchedOption) shellRef.value?.showOsd(matchedOption.label)
    void loadPlay({ preserveTimeSecs: currentTimeSecs.value, qualityOverride: nextQuality })
  }
}

function handleHeaderSelectChange(val: string): void {
  if (headerSelectMode.value === 'line') {
    onGroupChange(val)
  } else if (headerSelectMode.value === 'subtitle') {
    onSubtitleChange(val)
  }
}

function handleSelectEpisodeById(id: string): void {
  const idx = Number.parseInt(id, 10)
  if (Number.isFinite(idx) && idx >= 0) {
    selectEpisode(idx)
  }
}

function goToPrevEpisode(): void {
  if (!hasPrevEpisode.value) return
  selectEpisode(currentEpisodeIndex.value - 1)
}

function goToNextEpisode(): void {
  if (!hasNextEpisode.value) return
  selectEpisode(currentEpisodeIndex.value + 1)
}

function togglePlay(): void {
  toggleElementPlay(Boolean(currentPlayUrl.value))
}

function seekTo(targetSecs: number): void {
  const maxDur =
    Number.isFinite(durationSecs.value) && durationSecs.value > 0 ? durationSecs.value : targetSecs
  const clamped = Math.max(0, Math.min(maxDur, targetSecs))
  if (mpvActive.value) {
    seekPlayback(clamped)
    return
  }
  const el = videoEl.value
  if (!el) return
  el.currentTime = clamped
  currentTimeSecs.value = clamped
}

function goBack(): void {
  stopAndClearVideoElement()
  clearVideoMediaSession()

  const fallback =
    sourceId.value && (videoId.value || detailUrl.value)
      ? buildOnlineVideoDetailRoute({
          sourceId: sourceId.value,
          detailUrl: detailUrl.value,
          videoId: videoId.value,
          title: title.value,
          cover: coverUrl.value,
          sourceName: sourceName.value,
        })
      : libraryRoute('video', { scope: 'online' })

  navigateBackOrFallback(router, fallback, { replaceFallback: true })
}

onMounted(() => {
  unmounted = false
  claimVideoAudioFocus()
  syncAudioGainToElement()
  applyHydratedContext()
  void loadPlay()
  if (playGroups.value.length === 0 && currentPlayUrl.value) {
    void fetchDetailFallbackIfNeeded()
  }
})

onBeforeUnmount(() => {
  commitOnlineVideoProgress({ keepalive: true })
  unmounted = true
  playSeq += 1
  detailSeq += 1
  playAbortController?.abort()
  playAbortController = null
  detailAbortController?.abort()
  detailAbortController = null
  stopAndClearVideoElement()
  clearVideoMediaSession()
})

watch(
  () => [
    route.query.source,
    route.query.sourceId,
    route.query.source_id,
    route.query.play,
    route.query.playUrl,
    route.query.play_url,
    route.query.group,
    route.query.groupName,
    route.query.group_name,
    route.query.episodeIndex,
    route.query.episode_index,
  ],
  () => {
    if (syncingUrl) return
    const qSourceId = readQueryString(route.query, ['source', 'sourceId', 'source_id'])
    const qPlayUrl = readQueryString(route.query, ['play', 'playUrl', 'play_url'])
    const qGroupName = readQueryString(route.query, ['group', 'groupName', 'group_name'])
    const qEpIdx = readQueryString(route.query, ['episodeIndex', 'episode_index'])
    if (
      qSourceId === sourceId.value &&
      qPlayUrl === currentPlayUrl.value &&
      qGroupName === activeGroupName.value &&
      qEpIdx === String(currentEpisodeIndex.value)
    ) {
      return
    }
    applyHydratedContext()
    void loadPlay()
    if (playGroups.value.length === 0 && currentPlayUrl.value) {
      void fetchDetailFallbackIfNeeded()
    }
  },
)
</script>

<template><VideoPlayerShell
    ref="shellRef"
    :title="headerTitle"
    :subtitle="headerSubtitle"
    :back-label="t('player.backToDetail')"
    :loading="loadingStream"
    :loading-text="loadingStream ? t('online.resolvingStream') : t('player.loading')"
    :buffering="isBuffering"
    :error="loadError"
    :error-title="t('online.streamLoadFailed')"
    :show-retry="Boolean(sourceId && currentPlayUrl)"
    :is-playing="isPlaying"
    :current-time="currentTimeSecs"
    :duration="durationSecs"
    :volume="volume"
    :muted="muted"
    :playback-rate="playbackRate"
    :has-prev="hasPrevEpisode"
    :has-next="hasNextEpisode"
    :show-footer="Boolean(playResult)"
    :header-select-value="headerSelectValue"
    :header-select-options="headerSelectOptions"
    :header-select-aria-label="headerSelectAriaLabel"
    :quality-value="qualityValue"
    :quality-options="qualityOptions"
    :line-value="activeGroupName"
    :line-options="groupOptions"
    :subtitle-value="effectiveSubtitleValue"
    :subtitle-options="subtitleOptions"
    :episodes="episodeDrawerItems"
    :episode-group-value="activeGroupName"
    :episode-group-options="groupOptions"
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
    @retry="loadPlay({ preserveTimeSecs: currentTimeSecs })"
    @toggle-play="togglePlay"
    @seek="seekTo"
    @seek-delta="seekTo(currentTimeSecs + $event)"
    @prev="goToPrevEpisode"
    @next="goToNextEpisode"
    @update:volume="setVolume"
    @adjust-volume="adjustVolume"
    @toggle-mute="toggleMute"
    @update:playback-rate="onPlaybackRateChange"
    @header-select-change="handleHeaderSelectChange"
    @update:quality="onQualityChange"
    @update:line="onGroupChange"
    @update:subtitle="onSubtitleChange"
    @select-episode="handleSelectEpisodeById"
  >
    <template v-if="sourceId && (videoId || detailUrl)" #header-actions>
      <Button variant="secondary" size="sm" :loading="trackingToLibrary" :disabled="trackingToLibrary" :aria-label="trackingToLibrary ? t('online.trackingBtn') : t('online.trackToLibraryBtn')" :title="trackingToLibrary ? t('online.trackingBtn') : t('online.trackToLibraryBtn')" @click="handleTrackToLibrary" class="px-2.5 sm:px-4"><component :is="LuLibrary" v-if="!(trackingToLibrary)" class="size-4 shrink-0" aria-hidden="true" /><span class="hidden sm:inline">
          {{ trackingToLibrary ? t('online.trackingBtn') : t('online.trackToLibraryBtn') }}
        </span></Button>
    </template>
    <template #comments-sheet>
      <CommentsPanel
        media-kind="video"
        target-scope="online"
        :target-key="interactionTargetKey"
        :sub-key="currentPlayUrl || ''"
        :plugin-loader="interactions.pluginCommentsLoader.value"
        :plugin-source-name="sourceName"
        compact
        @total-count-change="commentsCount = $event"
      />
    </template>
    <template #danmaku-match-sheet>
      <VideoDanmakuMatchPanel
        :default-query="title || headerTitle"
        :episode-label="currentEpisode?.name || ''"
        :active-external-label="interactions.activeExternalLabel.value"
        @loaded-external="interactions.applyExternalDanmaku"
        @clear-external="interactions.clearExternalDanmaku"
      />
    </template>
  </VideoPlayerShell></template>
