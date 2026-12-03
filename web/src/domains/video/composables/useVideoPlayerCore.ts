import { onBeforeUnmount, ref, watch, type Ref } from 'vue'
import type Hls from 'hls.js'
import type { SelectOption } from '@/components/ui'
import { claimMediaFocus, registerMediaFocus, releaseMediaFocus } from '@/composables/useMediaFocus'
import {
  mpvBridge,
  probeMpvCapabilities,
  setMpvVideoSurfaceCssActive,
  type MpvLoadVideoRequest,
  type MpvSubtitleInput,
  type MpvTrack,
  type MpvVideoStateEvent,
} from '@/lib/mpvBridge'
import { usePreferencesStore } from '@/stores/preferences'
import { resolveOnlineVideoStreamUrl } from '../onlineApi'

const VOLUME_STORAGE_KEY = 'xmedia.video.volume'
const MUTED_STORAGE_KEY = 'xmedia.video.muted'

export const VIDEO_SPEED_OPTIONS: readonly SelectOption[] = [
  { value: '0.75', label: '0.75x' },
  { value: '1', label: '1.0x' },
  { value: '1.25', label: '1.25x' },
  { value: '1.5', label: '1.5x' },
  { value: '2', label: '2.0x' },
]

export function loadStoredVideoVolume(): number {
  try {
    const raw = window.localStorage.getItem(VOLUME_STORAGE_KEY)
    if (raw === null) return 0.95
    const parsed = Number.parseFloat(raw)
    if (!Number.isFinite(parsed)) return 0.95
    return Math.max(0, Math.min(1, parsed))
  } catch {
    return 0.95
  }
}

export function loadStoredVideoMuted(): boolean {
  try {
    return window.localStorage.getItem(MUTED_STORAGE_KEY) === 'true'
  } catch {
    return false
  }
}

export function persistVideoAudioPrefs(vol: number, isMuted: boolean): void {
  try {
    window.localStorage.setItem(VOLUME_STORAGE_KEY, String(vol))
    window.localStorage.setItem(MUTED_STORAGE_KEY, String(isMuted))
  } catch {
    // ignore storage quota / privacy mode errors
  }
}

export function claimVideoAudioFocus(): void {
  claimMediaFocus('video')
}

function setMediaSessionAction(
  action: MediaSessionAction,
  handler: MediaSessionActionHandler | null,
): void {
  if (typeof navigator === 'undefined' || !('mediaSession' in navigator) || !navigator.mediaSession) {
    return
  }
  try {
    navigator.mediaSession.setActionHandler(action, handler)
  } catch {
    // ignore unsupported MediaSession actions
  }
}

export function setVideoMediaSessionState(state: MediaSessionPlaybackState): void {
  if (typeof navigator === 'undefined' || !('mediaSession' in navigator) || !navigator.mediaSession) {
    return
  }
  try {
    navigator.mediaSession.playbackState = state
  } catch {
    // ignore
  }
}

export interface VideoMediaSessionParams {
  title: string
  artist?: string
  album?: string
  posterUrl?: string | null
  onPlay: () => void
  onPause: () => void
  onSeekBy: (deltaSecs: number) => void
  onSeekTo: (targetSecs: number) => void
  onPrev?: (() => void) | null
  onNext?: (() => void) | null
}

export function updateVideoMediaSession(params: VideoMediaSessionParams): void {
  if (typeof navigator === 'undefined' || !('mediaSession' in navigator) || !navigator.mediaSession) {
    return
  }
  if (typeof MediaMetadata !== 'undefined') {
    const artwork: MediaImage[] = []
    if (params.posterUrl) {
      try {
        artwork.push({
          src: new URL(params.posterUrl, window.location.origin).href,
          sizes: '512x512',
        })
      } catch {
        // ignore invalid poster url
      }
    }
    try {
      navigator.mediaSession.metadata = new MediaMetadata({
        title: params.title,
        artist: params.artist,
        album: params.album,
        artwork,
      })
    } catch {
      // ignore invalid metadata errors
    }
  }

  setMediaSessionAction('play', params.onPlay)
  setMediaSessionAction('pause', params.onPause)
  setMediaSessionAction('seekbackward', (details) => {
    const offset = details?.seekOffset && details.seekOffset > 0 ? details.seekOffset : 10
    params.onSeekBy(-offset)
  })
  setMediaSessionAction('seekforward', (details) => {
    const offset = details?.seekOffset && details.seekOffset > 0 ? details.seekOffset : 10
    params.onSeekBy(offset)
  })
  setMediaSessionAction('seekto', (details) => {
    if (typeof details?.seekTime === 'number') {
      params.onSeekTo(details.seekTime)
    }
  })
  setMediaSessionAction('previoustrack', params.onPrev ?? null)
  setMediaSessionAction('nexttrack', params.onNext ?? null)
}

export function clearVideoMediaSession(): void {
  if (typeof navigator === 'undefined' || !('mediaSession' in navigator) || !navigator.mediaSession) {
    return
  }
  const actions: MediaSessionAction[] = [
    'play',
    'pause',
    'seekbackward',
    'seekforward',
    'seekto',
    'previoustrack',
    'nexttrack',
  ]
  for (const action of actions) {
    setMediaSessionAction(action, null)
  }
  try {
    navigator.mediaSession.metadata = null
  } catch {
    // ignore
  }
  setVideoMediaSessionState('none')
}

export interface VideoHlsLevelOption {
  index: number
  height: number
  width: number
  bitrate: number
  label: string
}

export interface AttachVideoStreamOptions {
  url: string
  isHls: boolean
  startSecs: number
  playbackRate: number
  isStale: () => boolean
  onSeekApplied?: (targetSecs: number) => void
  onManifestReady?: () => void
  onLevelsParsed?: (levels: VideoHlsLevelOption[]) => void
  onLevelSwitched?: (levelIndex: number) => void
  onPlayRejected?: () => void
  onFatalError: (message: string) => void
  unsupportedHlsMessage: string
  defaultErrorMessage: string
}

export interface VideoMediaController {
  hasHls: () => boolean
  setHlsLevel: (levelIndex: number) => void
  clearPendingSeek: () => void
  destroyHls: () => void
  stopAndClear: () => void
  attachDirectWithSeek: (
    url: string,
    opts: {
      startSecs: number
      playbackRate: number
      applySeekOnMetadata: boolean
      autoPlay: boolean
      onSeekApplied?: (targetSecs: number) => void
      onPlayRejected?: () => void
    },
  ) => void
  attachStream: (opts: AttachVideoStreamOptions) => Promise<void>
}

export function createVideoMediaController(
  videoEl: Ref<HTMLVideoElement | null>,
): VideoMediaController {
  let hlsInstance: Hls | null = null
  let pendingLoadedMetadataHandler: (() => void) | null = null

  function clearPendingSeek(): void {
    if (pendingLoadedMetadataHandler && videoEl.value) {
      videoEl.value.removeEventListener('loadedmetadata', pendingLoadedMetadataHandler)
    }
    pendingLoadedMetadataHandler = null
  }

  function destroyHls(): void {
    if (hlsInstance) {
      try {
        hlsInstance.destroy()
      } catch {
        // ignore destroy errors
      }
      hlsInstance = null
    }
  }

  function stopAndClear(): void {
    clearPendingSeek()
    const el = videoEl.value
    if (el) {
      try {
        el.pause()
        el.removeAttribute('src')
        el.load()
      } catch {
        // ignore cleanup errors
      }
    }
    destroyHls()
  }

  function attachSeekHandler(
    el: HTMLVideoElement,
    startSecs: number,
    playbackRate: number,
    applySeek: boolean,
    onSeekApplied?: (targetSecs: number) => void,
  ): void {
    clearPendingSeek()
    const handler = (): void => {
      clearPendingSeek()
      el.playbackRate = playbackRate
      if (applySeek && startSecs > 0) {
        const maxDur = Number.isFinite(el.duration) && el.duration > 0 ? el.duration : startSecs
        const target = Math.min(startSecs, Math.max(0, maxDur - 1))
        if (target > 0) {
          el.currentTime = target
          onSeekApplied?.(target)
        }
      }
    }
    pendingLoadedMetadataHandler = handler
    el.addEventListener('loadedmetadata', handler, { once: true })
  }

  function attachDirectWithSeek(
    url: string,
    opts: {
      startSecs: number
      playbackRate: number
      applySeekOnMetadata: boolean
      autoPlay: boolean
      onSeekApplied?: (targetSecs: number) => void
      onPlayRejected?: () => void
    },
  ): void {
    const el = videoEl.value
    if (!el) return
    clearPendingSeek()
    destroyHls()
    el.src = url
    el.load()
    attachSeekHandler(
      el,
      opts.startSecs,
      opts.playbackRate,
      opts.applySeekOnMetadata,
      opts.onSeekApplied,
    )
    el.playbackRate = opts.playbackRate
    if (opts.autoPlay) {
      void el.play().catch(() => {
        opts.onPlayRejected?.()
      })
    }
  }

  async function attachStream(opts: AttachVideoStreamOptions): Promise<void> {
    const el = videoEl.value
    if (!el) return

    clearPendingSeek()
    destroyHls()

    if (!opts.isHls) {
      attachSeekHandler(el, opts.startSecs, opts.playbackRate, true, opts.onSeekApplied)
      el.src = opts.url
      el.load()
      void el.play().catch(() => {
        opts.onPlayRejected?.()
      })
      return
    }

    const { default: HlsCtor } = await import('hls.js')
    if (opts.isStale() || videoEl.value !== el) return

    if (HlsCtor.isSupported()) {
      let networkRetries = 0
      let mediaRetries = 0
      const unrecoverableManifestErrors = new Set<string>([
        HlsCtor.ErrorDetails.MANIFEST_PARSING_ERROR,
        HlsCtor.ErrorDetails.MANIFEST_INCOMPATIBLE_CODECS_ERROR,
        HlsCtor.ErrorDetails.LEVEL_EMPTY_ERROR,
      ])
      const manifestLoadErrors = new Set<string>([
        HlsCtor.ErrorDetails.MANIFEST_LOAD_ERROR,
        HlsCtor.ErrorDetails.MANIFEST_LOAD_TIMEOUT,
      ])
      const hls = new HlsCtor({
        startPosition: opts.startSecs > 0 ? opts.startSecs : -1,
        xhrSetup: (xhr) => {
          xhr.withCredentials = true
        },
      })
      hlsInstance = hls
      hls.on(HlsCtor.Events.MANIFEST_PARSED, () => {
        if (opts.isStale()) return
        const byKey = new Map<string, VideoHlsLevelOption>()
        hls.levels.forEach((lvl, idx) => {
          const height = Number(lvl.height || 0)
          const width = Number(lvl.width || 0)
          const bitrate = Number(lvl.bitrate || 0)
          const label =
            height > 0
              ? `${height}p`
              : bitrate > 0
                ? `${Math.round(bitrate / 1000)}kbps`
                : `#${idx + 1}`
          const key = height > 0 ? `h:${height}` : `b:${bitrate}:${idx}`
          const existing = byKey.get(key)
          if (!existing || bitrate > existing.bitrate) {
            byKey.set(key, { index: idx, height, width, bitrate, label })
          }
        })
        const parsedLevels = Array.from(byKey.values()).sort(
          (a, b) => b.height - a.height || b.bitrate - a.bitrate,
        )
        opts.onLevelsParsed?.(parsedLevels)
        el.playbackRate = opts.playbackRate
        if (opts.startSecs > 0 && Math.abs((el.currentTime || 0) - opts.startSecs) > 1.5) {
          el.currentTime = opts.startSecs
        }
        opts.onManifestReady?.()
        void el.play().catch(() => {
          opts.onPlayRejected?.()
        })
      })
      hls.on(HlsCtor.Events.LEVEL_SWITCHED, (_event, data) => {
        if (opts.isStale()) return
        opts.onLevelSwitched?.(data.level)
      })
      hls.on(HlsCtor.Events.ERROR, (_event, data) => {
        if (opts.isStale() || !data.fatal) return
        if (!unrecoverableManifestErrors.has(data.details)) {
          if (data.type === HlsCtor.ErrorTypes.NETWORK_ERROR && networkRetries < 1) {
            networkRetries += 1
            if (manifestLoadErrors.has(data.details) || hls.levels.length === 0) {
              hls.loadSource(opts.url)
            } else {
              hls.startLoad()
            }
            return
          }
          if (data.type === HlsCtor.ErrorTypes.MEDIA_ERROR && mediaRetries < 1) {
            mediaRetries += 1
            hls.recoverMediaError()
            return
          }
        }
        stopAndClear()
        opts.onFatalError(data.reason || opts.defaultErrorMessage)
      })
      hls.loadSource(opts.url)
      hls.attachMedia(el)
    } else if (el.canPlayType('application/vnd.apple.mpegurl') !== '') {
      attachSeekHandler(el, opts.startSecs, opts.playbackRate, true, opts.onSeekApplied)
      el.src = opts.url
      el.load()
      void el.play().catch(() => {
        opts.onPlayRejected?.()
      })
    } else {
      opts.onFatalError(opts.unsupportedHlsMessage)
    }
  }

  function setHlsLevel(levelIndex: number): void {
    if (!hlsInstance) return
    hlsInstance.currentLevel = levelIndex
  }

  return {
    hasHls: () => Boolean(hlsInstance),
    setHlsLevel,
    clearPendingSeek,
    destroyHls,
    stopAndClear,
    attachDirectWithSeek,
    attachStream,
  }
}

export interface VideoSubtitleTrackSpec {
  src: string
  srclang?: string
  label?: string
}

export interface VideoElementBindings {
  bindElement: (el: HTMLVideoElement | null) => void
  onBufferingStart: () => void
  onBufferingEnd: () => void
  onPlay: () => void
  onPause: () => void
  onTimeUpdate: () => void
  onDurationChange: () => void
  onEnded: () => void
  onError: () => void
}

export interface UseVideoPlaybackCoreOptions {
  onAfterPause?: () => void
  onEnded?: () => void
  canReportError?: () => boolean
  getErrorMessage: () => string
}

export function useVideoPlaybackCore(options: UseVideoPlaybackCoreOptions) {
  const preferencesStore = usePreferencesStore()

  const videoEl = ref<HTMLVideoElement | null>(null)
  const isPlaying = ref(false)
  const isBuffering = ref(false)
  const loadError = ref<string | null>(null)
  const muted = ref(loadStoredVideoMuted())
  const volume = ref(loadStoredVideoVolume())
  const playbackRate = ref<number>(preferencesStore.video.playback_rate || 1.0)
  const streamOffsetSecs = ref(0)
  const currentTimeSecs = ref(0)
  const rawDurationSecs = ref(0)

  const mpvActive = ref(false)
  const mpvTracks = ref<MpvTrack[]>([])
  const mpvAid = ref<number | null>(null)
  const mpvSid = ref<number | null>(null)
  const hlsLevels = ref<VideoHlsLevelOption[]>([])
  const hlsSelectedLevel = ref<number>(-1)
  const hlsActiveLevel = ref<number>(-1)
  let mpvSurfaceCssHeld = false
  let activeMpvSeq = 0
  let mpvUnlisten: (() => void) | null = null
  let mpvListenerReady: Promise<void> | null = null
  let mpvDisposed = false
  let mpvEndedHandledSeq = 0

  const mediaController = createVideoMediaController(videoEl)

  function setMpvOverlayActive(active: boolean): void {
    mpvActive.value = active
    if (active && !mpvSurfaceCssHeld) {
      mpvSurfaceCssHeld = true
      setMpvVideoSurfaceCssActive(true)
    } else if (!active && mpvSurfaceCssHeld) {
      mpvSurfaceCssHeld = false
      setMpvVideoSurfaceCssActive(false)
    }
  }

  function handleMpvStateEvent(ev: MpvVideoStateEvent): void {
    if (mpvDisposed || !mpvActive.value || ev.seq !== activeMpvSeq) return

    if (Number.isFinite(ev.duration) && ev.duration > 0) {
      rawDurationSecs.value = ev.duration
    }
    if (Number.isFinite(ev.timePos) && ev.timePos >= 0) {
      currentTimeSecs.value = ev.timePos
    }
    mpvTracks.value = ev.tracks
    mpvAid.value = ev.aid
    mpvSid.value = ev.sid
    isBuffering.value = ev.buffering

    if (ev.event === 'error' && ev.error) {
      if (options.canReportError && !options.canReportError()) return
      isPlaying.value = false
      isBuffering.value = false
      releaseMediaFocus('video')
      setVideoMediaSessionState('paused')
      loadError.value = options.getErrorMessage()
      return
    }

    if (ev.event === 'eof' || (ev.eof && mpvEndedHandledSeq !== ev.seq)) {
      if (mpvEndedHandledSeq === ev.seq) return
      mpvEndedHandledSeq = ev.seq
      isPlaying.value = false
      isBuffering.value = false
      releaseMediaFocus('video')
      setVideoMediaSessionState('paused')
      options.onEnded?.()
      return
    }

    const wasPlaying = isPlaying.value
    const nowPlaying = !ev.paused && !ev.eof
    isPlaying.value = nowPlaying
    if (nowPlaying && !wasPlaying) {
      claimVideoAudioFocus()
      setVideoMediaSessionState('playing')
    } else if (!nowPlaying && wasPlaying) {
      releaseMediaFocus('video')
      setVideoMediaSessionState('paused')
      options.onAfterPause?.()
    }
  }

  async function ensureMpvVideoListener(): Promise<void> {
    if (mpvUnlisten || mpvDisposed) return
    if (mpvListenerReady) return mpvListenerReady
    mpvListenerReady = mpvBridge
      .listenVideoState(handleMpvStateEvent)
      .then((unlisten) => {
        if (mpvDisposed) {
          unlisten()
        } else {
          mpvUnlisten = unlisten
        }
      })
      .finally(() => {
        mpvListenerReady = null
      })
    return mpvListenerReady
  }

  async function loadMpvVideo(
    req: Omit<MpvLoadVideoRequest, 'volume' | 'muted' | 'speed'> & {
      isStale?: () => boolean
      errorMessage?: string
    },
  ): Promise<boolean> {
    const caps = await probeMpvCapabilities()
    if (!caps.videoAvailable || mpvDisposed || req.isStale?.()) return false
    mediaController.stopAndClear()
    await ensureMpvVideoListener()
    if (mpvDisposed || req.isStale?.()) return false

    claimVideoAudioFocus()
    loadError.value = null
    streamOffsetSecs.value = 0
    currentTimeSecs.value = req.startSecs ?? 0
    rawDurationSecs.value = 0
    isBuffering.value = true
    mpvTracks.value = []
    mpvAid.value = null
    mpvSid.value = null
    mpvEndedHandledSeq = 0
    setMpvOverlayActive(true)

    try {
      const seq = await mpvBridge.loadVideo({
        url: req.url,
        headers: req.headers,
        startSecs: req.startSecs ?? 0,
        autoPlay: req.autoPlay ?? true,
        speed: playbackRate.value,
        volume: volume.value,
        muted: muted.value,
        subtitles: req.subtitles,
        initialAudioFfIndex: req.initialAudioFfIndex ?? null,
        initialSubtitleFfIndex: req.initialSubtitleFfIndex ?? null,
        disableSubtitles: req.disableSubtitles ?? false,
      })
      if (mpvDisposed || req.isStale?.()) {
        void mpvBridge.stopVideo().catch(() => {})
        return false
      }
      activeMpvSeq = seq
      isPlaying.value = req.autoPlay ?? true
      if (req.autoPlay ?? true) {
        setVideoMediaSessionState('playing')
      }
      return true
    } catch {
      isPlaying.value = false
      isBuffering.value = false
      loadError.value = req.errorMessage || options.getErrorMessage()
      return false
    }
  }

  function pausePlayback(): void {
    if (mpvActive.value) {
      void mpvBridge.setVideoPaused(true).catch(() => {})
      return
    }
    const el = videoEl.value
    if (el && !el.paused) {
      el.pause()
    }
  }

  function seekPlayback(targetSecs: number): void {
    const clamped = Math.max(0, targetSecs)
    currentTimeSecs.value = clamped
    if (mpvActive.value) {
      void mpvBridge.seekVideo(clamped).catch(() => {})
      return
    }
    const el = videoEl.value
    if (el) {
      streamOffsetSecs.value = 0
      el.currentTime = clamped
    }
  }

  function selectMpvAudioTrack(trackId: number | null): void {
    if (!mpvActive.value) return
    mpvAid.value = trackId
    void mpvBridge.setVideoAudioTrack(trackId).catch(() => {})
  }

  function selectMpvSubtitleTrack(trackId: number | null): void {
    if (!mpvActive.value) return
    mpvSid.value = trackId
    void mpvBridge.setVideoSubtitleTrack(trackId).catch(() => {})
  }

  registerMediaFocus('video', () => {
    pausePlayback()
  })

  function syncAudioGainToElement(): void {
    if (mpvActive.value) {
      void mpvBridge.setVideoVolume(volume.value).catch(() => {})
      void mpvBridge.setVideoMute(muted.value).catch(() => {})
      void mpvBridge.setVideoSpeed(playbackRate.value).catch(() => {})
      return
    }
    const el = videoEl.value
    if (!el) return
    el.volume = volume.value
    el.muted = muted.value
    el.playbackRate = playbackRate.value
  }

  function bindElement(el: HTMLVideoElement | null): void {
    videoEl.value = el
    if (el) {
      syncAudioGainToElement()
    }
  }

  watch(
    () => preferencesStore.video.playback_rate,
    (next) => {
      const resolved = next || 1.0
      if (resolved === playbackRate.value) return
      playbackRate.value = resolved
      if (mpvActive.value) {
        void mpvBridge.setVideoSpeed(resolved).catch(() => {})
      } else if (videoEl.value) {
        videoEl.value.playbackRate = resolved
      }
    },
  )

  function resetHlsLevels(): void {
    hlsLevels.value = []
    hlsSelectedLevel.value = -1
    hlsActiveLevel.value = -1
  }

  function setHlsLevel(levelIndex: number): void {
    hlsSelectedLevel.value = levelIndex
    mediaController.setHlsLevel(levelIndex)
  }

  function stopAndClearVideoElement(): void {
    releaseMediaFocus('video')
    resetHlsLevels()
    if (mpvActive.value || mpvSurfaceCssHeld) {
      activeMpvSeq = 0
      mpvTracks.value = []
      mpvAid.value = null
      mpvSid.value = null
      setMpvOverlayActive(false)
      void mpvBridge.stopVideo().catch(() => {})
    }
    mediaController.stopAndClear()
  }

  function toggleElementPlay(canPlay: boolean): void {
    if (loadError.value || !canPlay) return
    if (mpvActive.value) {
      const nextPaused = isPlaying.value
      if (!nextPaused) {
        claimVideoAudioFocus()
      }
      void mpvBridge.setVideoPaused(nextPaused).catch(() => {})
      return
    }
    const el = videoEl.value
    if (!el) return
    if (el.paused) {
      claimVideoAudioFocus()
      void el.play().catch(() => {
        isPlaying.value = false
      })
    } else {
      el.pause()
    }
  }

  function resumeFromMediaSession(): void {
    if (mpvActive.value) {
      claimVideoAudioFocus()
      void mpvBridge.setVideoPaused(false).catch(() => {})
      return
    }
    const el = videoEl.value
    if (el && el.paused) {
      claimVideoAudioFocus()
      void el.play().catch(() => {
        isPlaying.value = false
      })
    }
  }

  function onPlaybackRateChange(rate: number): void {
    playbackRate.value = rate
    if (mpvActive.value) {
      void mpvBridge.setVideoSpeed(rate).catch(() => {})
    } else if (videoEl.value) {
      videoEl.value.playbackRate = rate
    }
    preferencesStore.updateVideoPreferences({ playback_rate: rate })
  }

  function setVolume(val: number): void {
    const clamped = Math.max(0, Math.min(1, Math.round(val * 100) / 100))
    volume.value = clamped
    muted.value = clamped === 0
    if (mpvActive.value) {
      void mpvBridge.setVideoVolume(clamped).catch(() => {})
      void mpvBridge.setVideoMute(muted.value).catch(() => {})
    } else if (videoEl.value) {
      videoEl.value.volume = clamped
      videoEl.value.muted = muted.value
    }
    persistVideoAudioPrefs(volume.value, muted.value)
  }

  function adjustVolume(delta: number): void {
    const base = muted.value && volume.value === 0 ? 0 : volume.value
    setVolume(base + delta)
  }

  function toggleMute(): void {
    if (muted.value && volume.value === 0) {
      volume.value = 0.5
      muted.value = false
    } else {
      muted.value = !muted.value
    }
    if (mpvActive.value) {
      void mpvBridge.setVideoVolume(volume.value).catch(() => {})
      void mpvBridge.setVideoMute(muted.value).catch(() => {})
    } else if (videoEl.value) {
      videoEl.value.volume = volume.value
      videoEl.value.muted = muted.value
    }
    persistVideoAudioPrefs(volume.value, muted.value)
  }

  async function attachResolvedOnlineStream(params: {
    streamType?: string | null
    streamUrl: string
    proxyStreamUrl?: string | null
    sourceId?: string | null
    startSecs: number
    subtitles?: MpvSubtitleInput[]
    isStale: () => boolean
    unsupportedHlsMessage: string
    defaultErrorMessage: string
  }): Promise<'hls' | 'mp4' | null> {
    const rawStream = params.streamUrl || ''
    const isHls = params.streamType === 'hls' || /\.m3u8(\?|$)/i.test(rawStream)
    const resolvedKind: 'hls' | 'mp4' = isHls ? 'hls' : 'mp4'
    const proxyHint = isHls
      ? params.streamType === 'hls' && params.proxyStreamUrl?.includes('hls-proxy')
        ? params.proxyStreamUrl
        : ''
      : params.proxyStreamUrl
    const playableUrl = resolveOnlineVideoStreamUrl(
      proxyHint,
      rawStream,
      resolvedKind,
      params.sourceId,
    )

    if (!playableUrl) {
      loadError.value = params.defaultErrorMessage
      return null
    }

    const caps = await probeMpvCapabilities()
    if (params.isStale()) return null
    if (caps.videoAvailable) {
      const ok = await loadMpvVideo({
        url: playableUrl,
        startSecs: params.startSecs,
        autoPlay: true,
        subtitles: params.subtitles,
        disableSubtitles: !params.subtitles?.some((s) => s.select),
        isStale: params.isStale,
        errorMessage: params.defaultErrorMessage,
      })
      return ok ? resolvedKind : null
    }

    const el = videoEl.value
    if (!el) return resolvedKind

    streamOffsetSecs.value = 0
    currentTimeSecs.value = params.startSecs
    resetHlsLevels()
    syncAudioGainToElement()
    isBuffering.value = true

    await mediaController.attachStream({
      url: playableUrl,
      isHls,
      startSecs: params.startSecs,
      playbackRate: playbackRate.value,
      isStale: params.isStale,
      onSeekApplied: (target) => {
        currentTimeSecs.value = target
      },
      onManifestReady: () => {
        isBuffering.value = false
      },
      onLevelsParsed: (levels) => {
        hlsLevels.value = levels
      },
      onLevelSwitched: (levelIndex) => {
        hlsActiveLevel.value = levelIndex
      },
      onPlayRejected: () => {
        isPlaying.value = false
        isBuffering.value = false
      },
      onFatalError: (msg) => {
        isPlaying.value = false
        isBuffering.value = false
        loadError.value = msg
      },
      unsupportedHlsMessage: params.unsupportedHlsMessage,
      defaultErrorMessage: params.defaultErrorMessage,
    })

    return resolvedKind
  }

  const videoBindings: VideoElementBindings = {
    bindElement,
    onBufferingStart: () => {
      isBuffering.value = true
    },
    onBufferingEnd: () => {
      isBuffering.value = false
    },
    onPlay: () => {
      isPlaying.value = true
      isBuffering.value = false
      claimVideoAudioFocus()
      setVideoMediaSessionState('playing')
    },
    onPause: () => {
      isPlaying.value = false
      releaseMediaFocus('video')
      setVideoMediaSessionState('paused')
      options.onAfterPause?.()
    },
    onTimeUpdate: () => {
      const el = videoEl.value
      if (!el) return
      currentTimeSecs.value = streamOffsetSecs.value + (el.currentTime || 0)
    },
    onDurationChange: () => {
      const el = videoEl.value
      if (!el) return
      rawDurationSecs.value = Number.isFinite(el.duration) ? el.duration : 0
    },
    onEnded: () => {
      isPlaying.value = false
      isBuffering.value = false
      releaseMediaFocus('video')
      setVideoMediaSessionState('paused')
      options.onEnded?.()
    },
    onError: () => {
      const el = videoEl.value
      if (options.canReportError && !options.canReportError()) return
      if (!el || (!el.getAttribute('src') && !mediaController.hasHls()) || !el.error) return
      stopAndClearVideoElement()
      isPlaying.value = false
      isBuffering.value = false
      loadError.value = options.getErrorMessage()
    },
  }

  onBeforeUnmount(() => {
    mpvDisposed = true
    mpvUnlisten?.()
    mpvUnlisten = null
    if (mpvActive.value || mpvSurfaceCssHeld) {
      setMpvOverlayActive(false)
      void mpvBridge.stopVideo().catch(() => {})
    }
  })

  return {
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
  }
}
