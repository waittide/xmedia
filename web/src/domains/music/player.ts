import { computed, onScopeDispose, ref, watch } from 'vue'
import { defineStore } from 'pinia'
import { appHostApi } from '@/api/appHost'
import { claimMediaFocus, registerMediaFocus, releaseMediaFocus } from '@/composables/useMediaFocus'
import { invalidateHomeCache } from '@/config/homeCache'
import { recordOnlineItemProgress } from '@/sources/useOnlineItemState'
import { useAppClientStore } from '@/stores/appServers'
import { usePreferencesStore } from '@/stores/preferences'
import { useSnackbarStore } from '@/stores/snackbar'
import { api, buildCoverUrl } from './api'
import { useMusicI18n } from './i18n'
import {
  onlineTrackToItemMeta,
  onlineTrackToTrackedRef,
  remoteSongToItemMeta,
  remoteSongToTrackedRef,
} from './onlineTrackRef'
import { createPlayerAudioEngine, type PlayerAudioTarget } from './player/audioEngine'
import { createPlayerCloudSync } from './player/cloudSync'
import { createLyricsSyncController } from './player/lyricsSync'
import {
  buildOnlineTrackKey,
  buildPlayerTrackDisplay,
  buildRemoteSongKey,
  createPlayerQueueAliases,
  createShuffleTracker,
  formatPlayerQualitySummary,
  isOnlineItemExpired,
  resolveOnlineItemCoverUrl,
  resolveOnlineItemStreamUrl,
  saveOnlineQualityPreference,
  shuffleCopy,
  toPlayerQueueItems,
  type EnqueueMode,
  type LocalQueueItem,
  type OnlineQueueItem,
  type PlayableQueueInput,
  type PlayerQueueItem,
  type PlayerTrackDisplay,
  type PlayQueueOptions,
  type RemoteQueueItem,
} from './player/queueHelpers'
import { createPlayerTrackLoader } from './player/trackLoader'
import type { PlayMode, TrackDto, TranscodeProfile } from './types'

export {
  buildOnlineTrackKey,
  buildRemoteSongKey,
  resolveOnlineItemCoverUrl,
  resolveOnlineItemStreamUrl,
}
export type {
  EnqueueMode,
  LocalQueueItem,
  OnlineQueueItem,
  PlayableQueueInput,
  PlayerQueueItem,
  PlayerTrackDisplay,
  PlayQueueOptions,
  RemoteQueueItem,
}

export const usePlayerStore = defineStore('player', () => {
  const preferencesStore = usePreferencesStore()
  const { t: tMusic, ensureLocale: ensureMusicLocale } = useMusicI18n()
  void ensureMusicLocale()

  const queue = ref<PlayerQueueItem[]>([])
  const currentIndex = ref<number>(-1)
  const isPlaying = ref(false)
  const currentTimeSecs = ref(0)
  const rawAudioDuration = ref(0)
  const bufferedRatio = ref(0)
  const streamOffsetSecs = ref(0)
  const currentStreamIsTranscoded = ref(false)
  const activeEffectiveProfile = ref<TranscodeProfile>('raw')
  const fallbackFormats = ref<Set<string>>(new Set())
  const onlineResolving = ref(false)
  const playbackError = ref<string | null>(null)
  const queueOpen = ref(false)
  const trackingCurrentOnline = ref(false)
  const trackedOnlineKeys = ref<Record<string, boolean>>({})

  let scrobbledCurrent = false
  const shuffleTracker = createShuffleTracker()

  const currentItem = computed<PlayerQueueItem | null>(() => {
    const idx = currentIndex.value
    return idx >= 0 && idx < queue.value.length ? (queue.value[idx] ?? null) : null
  })
  const currentLocalTrack = computed<TrackDto | null>(() =>
    currentItem.value?.kind === 'local' ? currentItem.value.track : null,
  )
  const currentOnlineItem = computed<OnlineQueueItem | null>(() =>
    currentItem.value?.kind === 'online' ? currentItem.value : null,
  )
  const currentRemoteItem = computed<RemoteQueueItem | null>(() =>
    currentItem.value?.kind === 'remote' ? currentItem.value : null,
  )
  const isCurrentOnline = computed(() => currentItem.value?.kind === 'online')
  const isCurrentRemote = computed(() => currentItem.value?.kind === 'remote')
  const isCurrentOnlineTracked = computed(() => {
    const item = currentOnlineItem.value
    return item ? Boolean(trackedOnlineKeys.value[item.key]) : false
  })
  const currentTrack = computed<PlayerTrackDisplay | null>(() =>
    buildPlayerTrackDisplay(currentItem.value),
  )

  const durationSecs = computed<number>(() => {
    const metaDur = currentTrack.value?.duration_secs ?? 0
    if (metaDur > 0) return metaDur
    if (Number.isFinite(rawAudioDuration.value) && rawAudioDuration.value > 0) {
      return streamOffsetSecs.value + rawAudioDuration.value
    }
    return 0
  })

  const bufferedPercent = computed(() => Math.round(bufferedRatio.value * 100))
  const transcodeProfile = computed(() => preferencesStore.playback.transcode_profile)
  const playMode = computed<PlayMode>(() => preferencesStore.playback.play_mode)
  const volume = computed(() => preferencesStore.playback.volume)
  const muted = computed(() => preferencesStore.playback.muted)
  const qualitySummary = computed(() =>
    formatPlayerQualitySummary(currentItem.value, activeEffectiveProfile.value),
  )

  const lyricsCtrl = createLyricsSyncController({
    currentItem,
    currentTimeSecs,
    onlineResolving,
  })

  const cloudSync = createPlayerCloudSync({
    queue,
    currentIndex,
    currentItem,
    currentTimeSecs,
    onRestoredQueue: async (resumeSecs) => {
      scrobbledCurrent = false
      await trackLoader.loadAndPlayCurrent(resumeSecs, false)
    },
  })

  const appClientStore = useAppClientStore()
  let lastKnownTimeSecs = 0
  let lastStandaloneMediaKey = ''
  let lastRecordedOnlineMusicKey = ''
  let lastRecordedOnlineMusicAtMs = 0
  let streamRecoveryAtMs = 0
  let streamRecoveryCount = 0
  let stalledTimer: ReturnType<typeof setTimeout> | null = null
  let stalledAtTimeSecs = 0
  let isSwitchingTrack = false

  function clearStalledTimer(): void {
    if (stalledTimer !== null) {
      clearTimeout(stalledTimer)
      stalledTimer = null
    }
  }

  function recordOnlineOrRemoteMusicHistory(
    item: PlayerQueueItem | null,
    posSecs: number,
    completed: boolean,
    force = false,
  ): void {
    if (!item || item.kind === 'local') return
    const now = Date.now()
    const cleanPos = Math.max(0, Math.floor(Number.isFinite(posSecs) ? posSecs : 0))
    const dedupKey = `${item.key}|${completed ? '1' : '0'}`
    if (!force && dedupKey === lastRecordedOnlineMusicKey && now - lastRecordedOnlineMusicAtMs < 5000) {
      return
    }
    lastRecordedOnlineMusicKey = dedupKey
    lastRecordedOnlineMusicAtMs = now
    const duration =
      durationSecs.value > 0 && Number.isFinite(durationSecs.value)
        ? Math.floor(durationSecs.value)
        : undefined
    if (item.kind === 'online') {
      const effectiveTrack = item.resolved?.track
        ? { ...item.track, ...item.resolved.track }
        : item.track
      void recordOnlineItemProgress(
        onlineTrackToTrackedRef(effectiveTrack),
        onlineTrackToItemMeta(effectiveTrack),
        { position: cleanPos, duration, completed },
      )
    } else if (item.kind === 'remote') {
      void recordOnlineItemProgress(
        remoteSongToTrackedRef(item.source_id, item.song),
        remoteSongToItemMeta(item.source_id, item.song),
        { position: cleanPos, duration, completed },
      )
    }
  }

  function recordLocalScrobbleIfNeeded(item: PlayerQueueItem | null, elapsedSecs: number, force = false): void {
    if (item?.kind !== 'local' || scrobbledCurrent) return
    const threshold =
      durationSecs.value > 0 ? Math.min(10, Math.max(2, durationSecs.value * 0.1)) : 3
    if (!force && elapsedSecs < threshold) return
    scrobbledCurrent = true
    item.track.play_count += 1
    void api
      .scrobble(item.track.id, true)
      .then(() => {
        invalidateHomeCache('music')
      })
      .catch(() => {})
  }

  function resolveStandaloneArtworkUrl(track: PlayerTrackDisplay | null): string {
    if (!track || typeof window === 'undefined') return ''
    const relCover =
      track.kind === 'local'
        ? track.cover_key && track.cover_id
          ? buildCoverUrl(track.cover_id, 512)
          : null
        : track.cover_url
    if (!relCover || relCover.startsWith('data:')) return ''
    try {
      return new URL(relCover, window.location.origin).href
    } catch {
      return ''
    }
  }

  function syncStandaloneMediaSession(
    active: boolean,
    playing: boolean,
    track: PlayerTrackDisplay | null,
    force = false,
  ): void {
    if (!appClientStore.isStandaloneApp) return
    const effectiveActive = active && Boolean(track)
    const effectivePlaying = effectiveActive && playing
    const title = track?.title ?? ''
    const artist = track?.artist_name ?? ''
    const album = track?.album_title ?? ''
    const durationMs =
      effectiveActive && Number.isFinite(durationSecs.value) && durationSecs.value > 0
        ? Math.round(durationSecs.value * 1000)
        : 0
    const positionMs = effectiveActive
      ? Math.max(0, Math.round(lastKnownTimeSecs * 1000))
      : 0
    const playbackRate =
      effectivePlaying && Number.isFinite(audio.playbackRate) && audio.playbackRate > 0
        ? audio.playbackRate
        : 1
    const artworkUrl = effectiveActive ? resolveStandaloneArtworkUrl(track) : ''
    const key = `${effectiveActive ? '1' : '0'}|${effectivePlaying ? '1' : '0'}|${title}|${artist}|${album}|${durationMs}|${artworkUrl}`
    if (!force && key === lastStandaloneMediaKey) return
    lastStandaloneMediaKey = key
    void appHostApi.syncMediaSession({
      active: effectiveActive,
      playing: effectivePlaying,
      title,
      artist,
      album,
      duration_ms: durationMs,
      position_ms: positionMs,
      playback_rate: playbackRate,
      artwork_url: artworkUrl,
    })
  }

  function syncPositionToMediaSession(el: PlayerAudioTarget): void {
    const pos = streamOffsetSecs.value + (el.currentTime || 0)
    lastKnownTimeSecs = pos
    audioEngine.setMediaSessionPositionState(pos, durationSecs.value, el.playbackRate || 1)
  }

  function attemptStreamRecovery(el: PlayerAudioTarget): boolean {
    const item = currentItem.value
    if (!item || onlineResolving.value) return false
    const now = Date.now()
    if (now - streamRecoveryAtMs > 20_000) {
      streamRecoveryCount = 0
    }
    if (streamRecoveryCount >= 2) return false
    streamRecoveryAtMs = now
    streamRecoveryCount += 1
    const resumeAt = Math.max(lastKnownTimeSecs, streamOffsetSecs.value + (el.currentTime || 0))
    if (item.kind === 'online') {
      item.resolved = null
      item.resolvedAtMs = null
    }
    void trackLoader.loadAndPlayCurrent(resumeAt, true)
    return true
  }

  const audioEngine = createPlayerAudioEngine({
    onTimeUpdate: (el) => {
      const t = streamOffsetSecs.value + (el.currentTime || 0)
      if (stalledTimer !== null && Math.abs(t - stalledAtTimeSecs) > 0.2) {
        clearStalledTimer()
      }
      lastKnownTimeSecs = t
      const isHidden = typeof document !== 'undefined' && document.hidden
      if (!isHidden) {
        currentTimeSecs.value = t
        if (el.buffered.length > 0 && durationSecs.value > 0) {
          const end = streamOffsetSecs.value + el.buffered.end(el.buffered.length - 1)
          bufferedRatio.value = Math.max(0, Math.min(1, end / durationSecs.value))
        }
      }
      const item = currentItem.value
      recordLocalScrobbleIfNeeded(item, t)
    },
    onDurationChange: (duration) => {
      rawAudioDuration.value = duration
      syncPositionToMediaSession(audio)
      if (currentTrack.value) {
        syncStandaloneMediaSession(true, isPlaying.value, currentTrack.value)
      }
    },
    onPlay: () => {
      clearStalledTimer()
      isSwitchingTrack = false
      isPlaying.value = true
      playbackError.value = null
      streamRecoveryCount = 0
      claimMediaFocus('music')
      syncPositionToMediaSession(audio)
      syncStandaloneMediaSession(true, true, currentTrack.value, true)
      recordOnlineOrRemoteMusicHistory(currentItem.value, lastKnownTimeSecs, false, true)
    },
    onPlaying: () => {
      clearStalledTimer()
      isSwitchingTrack = false
    },
    shouldIgnorePause: () => isSwitchingTrack,
    onPause: () => {
      clearStalledTimer()
      if (isSwitchingTrack) return
      isPlaying.value = false
      currentTimeSecs.value = streamOffsetSecs.value + (audio.currentTime || 0)
      lastKnownTimeSecs = currentTimeSecs.value
      releaseMediaFocus('music')
      syncStandaloneMediaSession(Boolean(currentTrack.value), false, currentTrack.value, true)
      recordOnlineOrRemoteMusicHistory(currentItem.value, lastKnownTimeSecs, false, true)
      cloudSync.scheduleQueueSync()
    },
    onEnded: () => {
      clearStalledTimer()
      recordLocalScrobbleIfNeeded(currentItem.value, lastKnownTimeSecs, true)
      recordOnlineOrRemoteMusicHistory(
        currentItem.value,
        durationSecs.value > 0 ? durationSecs.value : lastKnownTimeSecs,
        true,
        true,
      )
      if (playMode.value === 'loop_one' && currentTrack.value) {
        scrobbledCurrent = false
        void trackLoader.loadAndPlayCurrent(0, true)
        return
      }
      if (queue.value.length > 0) {
        // Keep the foreground media session alive seamlessly across automatic track transitions
        // so Android 12+ never rejects restarting the foreground service in the background.
        playNext()
        return
      }
      releaseMediaFocus('music')
      syncStandaloneMediaSession(false, false, null, true)
    },
    onStalled: (el) => {
      if (!isPlaying.value || el.paused || el.ended || stalledTimer !== null) return
      if (el.readyState > HTMLMediaElement.HAVE_CURRENT_DATA) return
      stalledAtTimeSecs = streamOffsetSecs.value + (el.currentTime || 0)
      const targetKey = currentItem.value?.key
      stalledTimer = setTimeout(() => {
        stalledTimer = null
        if (!isPlaying.value || el.paused || el.ended) return
        if (currentItem.value?.key !== targetKey) return
        const nowPos = streamOffsetSecs.value + (el.currentTime || 0)
        if (
          el.readyState <= HTMLMediaElement.HAVE_CURRENT_DATA &&
          Math.abs(nowPos - stalledAtTimeSecs) < 0.25
        ) {
          attemptStreamRecovery(el)
        }
      }, 5000)
    },
    onError: (el) => {
      clearStalledTimer()
      if (!el.src || !currentItem.value) return
      if (isPlaying.value && attemptStreamRecovery(el)) {
        return
      }
      isPlaying.value = false
      releaseMediaFocus('music')
      syncStandaloneMediaSession(Boolean(currentTrack.value), false, currentTrack.value, true)
      const msg = el.error?.message || tMusic('player.playbackError')
      playbackError.value = msg
      if (currentItem.value.kind !== 'online') {
        useSnackbarStore().show({ message: msg, tone: 'error' })
      }
    },
  })

  const { audio, attachAudioElement, detachAudioElement } = audioEngine
  const unregisterMediaFocus = registerMediaFocus('music', () => pause())

  const handleVisibilityChange = (): void => {
    if (typeof document === 'undefined' || document.hidden) return
    const t = streamOffsetSecs.value + (audio.currentTime || 0)
    lastKnownTimeSecs = t
    currentTimeSecs.value = t
    if (audio.buffered.length > 0 && durationSecs.value > 0) {
      const end = streamOffsetSecs.value + audio.buffered.end(audio.buffered.length - 1)
      bufferedRatio.value = Math.max(0, Math.min(1, end / durationSecs.value))
    }
    syncPositionToMediaSession(audio)
    if (currentTrack.value) {
      syncStandaloneMediaSession(true, isPlaying.value, currentTrack.value, true)
    }
  }
  if (typeof document !== 'undefined') {
    document.addEventListener('visibilitychange', handleVisibilityChange)
  }

  const standaloneMediaControlHandler = (action: string, positionMs = -1): void => {
    switch (action) {
      case 'play':
        void resumePlay()
        break
      case 'pause':
        pause()
        break
      case 'prev':
        playPrev()
        break
      case 'next':
        playNext()
        break
      case 'seek':
        if (typeof positionMs === 'number' && Number.isFinite(positionMs) && positionMs >= 0) {
          seekTo(positionMs / 1000)
        }
        break
    }
  }
  if (typeof window !== 'undefined') {
    ;(
      window as unknown as {
        __xmediaMediaControl?: (action: string, positionMs?: number) => void
      }
    ).__xmediaMediaControl = standaloneMediaControlHandler
  }

  function syncAudioGain(): void {
    audioEngine.syncGain(volume.value, muted.value)
  }

  function refreshMediaSession(track: PlayerTrackDisplay | null): void {
    audioEngine.updateMediaSession(track, {
      onPlay: () => void resumePlay(),
      onPause: () => pause(),
      onPrev: () => playPrev(),
      onNext: () => playNext(),
      onSeekTo: (secs) => seekTo(secs),
    })
    if (track) {
      syncStandaloneMediaSession(true, isPlaying.value, track)
    } else {
      syncStandaloneMediaSession(false, false, null, true)
    }
  }

  const trackLoader = createPlayerTrackLoader({
    audioEngine,
    lyricsCtrl,
    cloudSync,
    currentItem,
    currentOnlineItem,
    currentTrack,
    transcodeProfile,
    isPlaying,
    currentTimeSecs,
    rawAudioDuration,
    bufferedRatio,
    streamOffsetSecs,
    currentStreamIsTranscoded,
    activeEffectiveProfile,
    fallbackFormats,
    onlineResolving,
    playbackError,
    trackingCurrentOnline,
    trackedOnlineKeys,
    syncAudioGain,
    refreshMediaSession,
    onTrackSwitching: (switching, startAtSecs) => {
      clearStalledTimer()
      isSwitchingTrack = switching
      if (switching && typeof startAtSecs === 'number' && Number.isFinite(startAtSecs)) {
        lastKnownTimeSecs = Math.max(0, startAtSecs)
      }
    },
    onLoadFailed: (message) => {
      clearStalledTimer()
      isSwitchingTrack = false
      playbackError.value = message
      isPlaying.value = false
      releaseMediaFocus('music')
      audioEngine.setMediaSessionPlaybackState('paused')
      syncStandaloneMediaSession(Boolean(currentTrack.value), false, currentTrack.value, true)
    },
    tMusic: (key, params) => tMusic(key, params as never),
  })

  watch([volume, muted], syncAudioGain, { immediate: true })
  watch(transcodeProfile, (next, prev) => {
    if (!prev || next === prev) return
    if (currentItem.value?.kind === 'local' && activeEffectiveProfile.value !== next) {
      void trackLoader.loadAndPlayCurrent(currentTimeSecs.value, isPlaying.value)
    }
  })

  function dismissPlaybackError(): void {
    playbackError.value = null
  }

  // Unified queue API collapsing combinatoric local/online/remote variants
  function playItems(input: PlayableQueueInput, options: PlayQueueOptions = {}): void {
    const built = toPlayerQueueItems(input)
    if (built.length === 0) return

    if (options.mode === 'play-or-insert') {
      const item = built[0]!
      const resumeAt = Math.max(0, options.startAtSecs ?? 0)
      const existingIdx = queue.value.findIndex((existing) => existing.key === item.key)
      if (existingIdx >= 0) {
        shuffleTracker.recordJump(currentIndex.value, existingIdx)
        currentIndex.value = existingIdx
        scrobbledCurrent = false
        void trackLoader.loadAndPlayCurrent(resumeAt, true)
        return
      }
      if (queue.value.length > 0) {
        const insertAt = currentIndex.value >= 0 ? currentIndex.value + 1 : queue.value.length
        shuffleTracker.recordInsert(insertAt, currentIndex.value, false)
        queue.value.splice(insertAt, 0, item)
        currentIndex.value = insertAt
        scrobbledCurrent = false
        void trackLoader.loadAndPlayCurrent(resumeAt, true)
        return
      }
    }

    const items = options.shuffle ? shuffleCopy(built) : built
    if (options.shuffle) {
      preferencesStore.updatePlaybackPreferences({ play_mode: 'shuffle' })
    }
    if (options.bumpEpoch ?? true) cloudSync.bumpEpoch()
    cloudSync.resetClearFlag()
    queue.value = items
    currentIndex.value = options.shuffle
      ? 0
      : Math.max(0, Math.min(items.length - 1, options.startIndex ?? 0))
    scrobbledCurrent = false
    shuffleTracker.reset()
    void trackLoader.loadAndPlayCurrent(Math.max(0, options.startAtSecs ?? 0), true)
  }

  function enqueueItems(input: PlayableQueueInput, mode: EnqueueMode = 'end'): void {
    const items = toPlayerQueueItems(input)
    if (items.length === 0) return
    if (queue.value.length === 0) {
      playItems(input, { startIndex: 0 })
      return
    }
    if (mode === 'next') {
      const insertAt = currentIndex.value >= 0 ? currentIndex.value + 1 : queue.value.length
      items.forEach((item, offset) => {
        shuffleTracker.recordInsert(insertAt + offset, currentIndex.value, true)
        queue.value.splice(insertAt + offset, 0, item)
      })
    } else if (mode === 'if-absent') {
      for (const item of items) {
        if (!queue.value.some((existing) => existing.key === item.key)) {
          queue.value.push(item)
        }
      }
    } else {
      queue.value.push(...items)
    }
    if (input.kind === 'local') {
      cloudSync.scheduleQueueSync()
    }
  }

  const queueAliases = createPlayerQueueAliases(playItems, enqueueItems, () => queue.value)

  function playAtIndex(index: number): void {
    if (index < 0 || index >= queue.value.length) return
    if (index === currentIndex.value) {
      void togglePlay()
      return
    }
    shuffleTracker.recordJump(currentIndex.value, index)
    currentIndex.value = index
    scrobbledCurrent = false
    void trackLoader.loadAndPlayCurrent(0, true)
  }

  function pause(): void {
    if (isSwitchingTrack || onlineResolving.value) {
      trackLoader.invalidateLoad()
      isSwitchingTrack = false
      onlineResolving.value = false
      clearStalledTimer()
      audio.pause()
      isPlaying.value = false
      releaseMediaFocus('music')
      audioEngine.setMediaSessionPlaybackState('paused')
      syncStandaloneMediaSession(Boolean(currentTrack.value), false, currentTrack.value, true)
      return
    }
    if (isPlaying.value || !audio.paused) audio.pause()
  }

  async function resumePlay(): Promise<void> {
    const item = currentItem.value
    if (!item || onlineResolving.value || isPlaying.value) return
    if (
      (item.kind === 'online' && (!item.resolved || isOnlineItemExpired(item))) ||
      !audio.src ||
      audio.error
    ) {
      await trackLoader.loadAndPlayCurrent(currentTimeSecs.value, true)
    } else {
      try {
        await audio.play()
      } catch (err) {
        if (err instanceof DOMException && err.name === 'AbortError') return
        if (audio.error) {
          await trackLoader.loadAndPlayCurrent(currentTimeSecs.value, true)
        } else {
          isPlaying.value = false
        }
      }
    }
  }

  async function togglePlay(): Promise<void> {
    const item = currentItem.value
    if (!item || onlineResolving.value) return
    if (isPlaying.value) {
      audio.pause()
    } else {
      await resumePlay()
    }
  }

  async function retryCurrentPlayback(): Promise<void> {
    const item = currentItem.value
    if (!item || onlineResolving.value) return
    if (item.kind === 'online') {
      item.resolved = null
      item.resolvedAtMs = null
    }
    await trackLoader.loadAndPlayCurrent(currentTimeSecs.value, true)
  }

  function playNext(): void {
    const len = queue.value.length
    if (len === 0) return
    currentIndex.value = shuffleTracker.pickNextIndex(
      len,
      currentIndex.value,
      playMode.value === 'shuffle',
    )
    scrobbledCurrent = false
    void trackLoader.loadAndPlayCurrent(0, true)
  }

  function playPrev(): void {
    const len = queue.value.length
    if (len === 0) return
    if (currentTimeSecs.value > 4) {
      seekTo(0)
      return
    }
    currentIndex.value = shuffleTracker.pickPrevIndex(
      len,
      currentIndex.value,
      playMode.value === 'shuffle',
    )
    scrobbledCurrent = false
    void trackLoader.loadAndPlayCurrent(0, true)
  }

  function seekTo(targetSecs: number): void {
    if (!currentTrack.value) return
    const clamped = Math.max(0, Math.min(durationSecs.value || targetSecs, targetSecs))
    lastKnownTimeSecs = clamped
    if (!currentStreamIsTranscoded.value) {
      streamOffsetSecs.value = 0
      audio.currentTime = clamped
      currentTimeSecs.value = clamped
      audioEngine.setMediaSessionPositionState(clamped, durationSecs.value, audio.playbackRate || 1)
      syncStandaloneMediaSession(true, isPlaying.value, currentTrack.value, true)
    } else {
      void trackLoader.loadAndPlayCurrent(clamped, isPlaying.value)
    }
    cloudSync.scheduleQueueSync()
  }

  function setTranscodeProfile(next: TranscodeProfile): void {
    if (next !== transcodeProfile.value) {
      preferencesStore.updatePlaybackPreferences({ transcode_profile: next }, { immediate: true })
    }
  }

  function setOnlineQuality(quality: string): void {
    const item = currentOnlineItem.value
    if (!item || !quality || item.selectedQuality === quality) return
    saveOnlineQualityPreference(item.source_id, quality)
    for (const qItem of queue.value) {
      if (
        qItem.kind === 'online' &&
        qItem.key !== item.key &&
        qItem.source_id === item.source_id &&
        qItem.track.qualities.includes(quality)
      ) {
        qItem.selectedQuality = quality
        qItem.resolved = null
        qItem.resolvedAtMs = null
      }
    }
    void trackLoader.loadAndPlayCurrent(currentTimeSecs.value, isPlaying.value, quality)
  }

  function cyclePlayMode(): void {
    const order: PlayMode[] = ['sequence', 'loop_one', 'shuffle']
    const next = order[(order.indexOf(playMode.value) + 1) % order.length]!
    preferencesStore.updatePlaybackPreferences({ play_mode: next })
  }

  function setVolume(nextVol: number): void {
    const clamped = Math.max(0, Math.min(1, nextVol))
    preferencesStore.updatePlaybackPreferences({ volume: clamped, muted: clamped === 0 })
  }

  function toggleMute(): void {
    preferencesStore.updatePlaybackPreferences({ muted: !muted.value })
  }

  function moveQueueItem(fromIndex: number, toIndex: number): void {
    const len = queue.value.length
    if (
      fromIndex < 0 ||
      fromIndex >= len ||
      toIndex < 0 ||
      toIndex >= len ||
      fromIndex === toIndex
    ) {
      return
    }
    const [moved] = queue.value.splice(fromIndex, 1)
    if (!moved) return
    queue.value.splice(toIndex, 0, moved)
    currentIndex.value = shuffleTracker.remapMove(fromIndex, toIndex, currentIndex.value)
    cloudSync.scheduleQueueSync()
  }

  function clearStoppedRuntimeState(closeOverlays = false): void {
    clearStalledTimer()
    audioEngine.resetSource(closeOverlays)
    currentIndex.value = -1
    currentTimeSecs.value = 0
    rawAudioDuration.value = 0
    bufferedRatio.value = 0
    onlineResolving.value = false
    playbackError.value = null
    lyricsCtrl.resetLyrics(closeOverlays)
    shuffleTracker.reset()
    syncStandaloneMediaSession(false, false, null, true)
  }

  function removeQueueAt(idx: number): void {
    if (idx < 0 || idx >= queue.value.length) return
    const removedItem = queue.value[idx]
    const wasCurrent = idx === currentIndex.value
    queue.value.splice(idx, 1)
    shuffleTracker.remapRemove(idx)
    cloudSync.markRemovedItem(removedItem)
    if (queue.value.length === 0) {
      trackLoader.invalidateLoad()
      clearStoppedRuntimeState(false)
    } else if (wasCurrent) {
      currentIndex.value = Math.min(idx, queue.value.length - 1)
      scrobbledCurrent = false
      void trackLoader.loadAndPlayCurrent(0, isPlaying.value)
    } else if (idx < currentIndex.value) {
      currentIndex.value -= 1
    }
    cloudSync.scheduleQueueSync()
  }

  function removeByTrackId(trackId: string): void {
    for (let i = queue.value.length - 1; i >= 0; i--) {
      const item = queue.value[i]
      if (item?.kind === 'local' && item.track.id === trackId) {
        removeQueueAt(i)
      }
    }
  }

  function clearQueue(): void {
    trackLoader.invalidateLoad()
    cloudSync.markClearedWithLocal(queue.value.some((i) => i.kind === 'local'))
    queue.value = []
    clearStoppedRuntimeState(false)
    cloudSync.scheduleQueueSync()
  }

  function resetForLogout(): void {
    trackLoader.invalidateLoad()
    cloudSync.resetCloudSync()
    queue.value = []
    isPlaying.value = false
    releaseMediaFocus('music')
    streamOffsetSecs.value = 0
    currentStreamIsTranscoded.value = false
    activeEffectiveProfile.value = 'raw'
    fallbackFormats.value.clear()
    queueOpen.value = false
    trackedOnlineKeys.value = {}
    trackingCurrentOnline.value = false
    scrobbledCurrent = false
    clearStoppedRuntimeState(true)
    refreshMediaSession(null)
  }

  onScopeDispose(() => {
    clearStalledTimer()
    if (typeof document !== 'undefined') {
      document.removeEventListener('visibilitychange', handleVisibilityChange)
    }
    if (typeof window !== 'undefined') {
      const win = window as unknown as {
        __xmediaMediaControl?: (action: string, positionMs?: number) => void
      }
      if (win.__xmediaMediaControl === standaloneMediaControlHandler) {
        delete win.__xmediaMediaControl
      }
    }
    syncStandaloneMediaSession(false, false, null, true)
    unregisterMediaFocus()
    cloudSync.dispose()
    trackLoader.abortTrackResolve()
    lyricsCtrl.abortLyricsFetch()
    audioEngine.dispose()
  })

  return {
    queue,
    currentIndex,
    currentItem,
    currentLocalTrack,
    currentOnlineItem,
    currentRemoteItem,
    isCurrentOnline,
    isCurrentRemote,
    currentTrack,
    isPlaying,
    onlineResolving,
    playbackError,
    currentTimeSecs,
    durationSecs,
    bufferedPercent,
    transcodeProfile,
    playMode,
    volume,
    muted,
    qualitySummary,
    lyricsOpen: lyricsCtrl.lyricsOpen,
    queueOpen,
    lyricsLoading: lyricsCtrl.lyricsLoading,
    lyrics: lyricsCtrl.lyrics,
    translatedLyrics: lyricsCtrl.translatedLyrics,
    activeLyricIndex: lyricsCtrl.activeLyricIndex,
    refreshCurrentLyrics: lyricsCtrl.refreshCurrentLyrics,
    isCurrentOnlineTracked,
    trackingCurrentOnline,
    trackCurrentOnlineToLibrary: trackLoader.trackCurrentOnlineToLibrary,
    dismissPlaybackError,
    attachAudioElement,
    detachAudioElement,
    playItems,
    enqueueItems,
    playAtIndex,
    ...queueAliases,
    pause,
    togglePlay,
    retryCurrentPlayback,
    playNext,
    playPrev,
    seekTo,
    setTranscodeProfile,
    setOnlineQuality,
    cyclePlayMode,
    setVolume,
    toggleMute,
    moveQueueItem,
    removeQueueAt,
    removeByTrackId,
    clearQueue,
    resetForLogout,
    restoreRemoteQueue: cloudSync.restoreRemoteQueue,
  }
})
