import {
  isMpvAudioAvailable,
  mpvBridge,
  probeMpvCapabilities,
  type MpvAudioStateEvent,
} from '@/lib/mpvBridge'
import { buildCoverUrl } from '../api'
import type { PlayerTrackDisplay } from './queueHelpers'

export interface MediaSessionActions {
  onPlay: () => void
  onPause: () => void
  onPrev: () => void
  onNext: () => void
  onSeekTo?: (seconds: number) => void
}

export interface PlayerAudioTimeRanges {
  readonly length: number
  start(index: number): number
  end(index: number): number
}

export interface PlayerAudioTarget {
  src: string
  currentTime: number
  readonly duration: number
  readonly paused: boolean
  readonly ended: boolean
  readonly error: { message?: string } | null
  playbackRate: number
  readonly readyState: number
  readonly buffered: PlayerAudioTimeRanges
  play(): Promise<void>
  pause(): void
  load(): void
  removeAttribute(qualifiedName: string): void
}

export interface PlayerAudioEngineCallbacks {
  onTimeUpdate: (audio: PlayerAudioTarget) => void
  onDurationChange: (duration: number) => void
  onPlay: () => void
  onPlaying?: () => void
  onPause: () => void
  shouldIgnorePause?: () => boolean
  onEnded: () => void
  onStalled?: (audio: PlayerAudioTarget) => void
  onError: (audio: PlayerAudioTarget) => void
}

export function createPlayerAudioEngine(callbacks: PlayerAudioEngineCallbacks) {
  const htmlAudio = new Audio()
  htmlAudio.preload = 'auto'
  htmlAudio.setAttribute('aria-hidden', 'true')
  htmlAudio.dataset.musicPlayerAudio = '1'
  // Keep visually offscreen without `display: none` so mobile WebViews do not
  // aggressively suspend the media element when backgrounded.
  htmlAudio.style.cssText =
    'position:fixed;width:1px;height:1px;opacity:0;pointer-events:none;left:-9999px;top:-9999px;'
  if (typeof document !== 'undefined' && document.body && !htmlAudio.parentElement) {
    document.body.appendChild(htmlAudio)
  }

  let mpvActive = false
  let mpvSeq = 0
  let mpvSrc = ''
  let mpvCurrentTime = 0
  let mpvDuration = 0
  let mpvCacheEnd = 0
  let mpvPaused = true
  let mpvEnded = false
  let mpvBuffering = false
  let mpvError: { message?: string } | null = null
  let mpvVolume = 1
  let mpvMuted = false
  let mpvSpeed = 1
  let mpvUnlisten: (() => void) | null = null
  let mpvListenerReady: Promise<void> | null = null
  let mpvEndedHandledSeq = 0
  let mpvLoadGen = 0
  let mpvLoading = false
  let mpvEarlyEvents: MpvAudioStateEvent[] = []
  let mpvPendingStop: Promise<void> | null = null
  let disposed = false

  const mpvBuffered: PlayerAudioTimeRanges = {
    get length() {
      return mpvCacheEnd > 0 ? 1 : 0
    },
    start(_index: number) {
      return 0
    },
    end(_index: number) {
      return mpvCacheEnd
    },
  }

  const audio: PlayerAudioTarget = {
    get src() {
      return mpvActive ? mpvSrc : htmlAudio.src
    },
    set src(val: string) {
      if (mpvActive) {
        mpvSrc = val
        mpvError = null
        mpvEnded = false
      } else {
        htmlAudio.src = val
      }
    },
    get currentTime() {
      return mpvActive ? mpvCurrentTime : htmlAudio.currentTime
    },
    set currentTime(val: number) {
      const clamped = Math.max(0, Number.isFinite(val) ? val : 0)
      if (mpvActive) {
        mpvCurrentTime = clamped
        void mpvBridge.seekAudio(clamped).catch(() => {})
      } else {
        htmlAudio.currentTime = clamped
      }
    },
    get duration() {
      return mpvActive ? mpvDuration : htmlAudio.duration
    },
    get paused() {
      return mpvActive ? mpvPaused : htmlAudio.paused
    },
    get ended() {
      return mpvActive ? mpvEnded : htmlAudio.ended
    },
    get error() {
      return mpvActive ? mpvError : htmlAudio.error
    },
    get playbackRate() {
      return mpvActive ? mpvSpeed : htmlAudio.playbackRate
    },
    set playbackRate(val: number) {
      const clamped = Math.max(0.25, Math.min(4, Number.isFinite(val) ? val : 1))
      mpvSpeed = clamped
      if (mpvActive) {
        void mpvBridge.setAudioSpeed(clamped).catch(() => {})
      } else {
        htmlAudio.playbackRate = clamped
      }
    },
    get readyState() {
      if (!mpvActive) return htmlAudio.readyState
      if (!mpvSrc) return 0
      return mpvBuffering ? 2 : 4
    },
    get buffered() {
      return mpvActive ? mpvBuffered : htmlAudio.buffered
    },
    async play() {
      if (!mpvActive) {
        await htmlAudio.play()
        return
      }
      if (!mpvSrc) return
      mpvEnded = false
      mpvError = null
      await mpvBridge.setAudioPaused(false)
    },
    pause() {
      if (!mpvActive) {
        htmlAudio.pause()
        return
      }
      void mpvBridge.setAudioPaused(true).catch(() => {})
    },
    load() {
      if (!mpvActive) {
        htmlAudio.load()
      }
    },
    removeAttribute(qualifiedName: string) {
      if (qualifiedName === 'src' && mpvActive) {
        stopMpvInternal()
        return
      }
      htmlAudio.removeAttribute(qualifiedName)
    },
  }

  function stopMpvInternal(): void {
    mpvLoadGen += 1
    mpvLoading = false
    mpvEarlyEvents = []
    mpvSrc = ''
    mpvSeq = 0
    mpvCurrentTime = 0
    mpvDuration = 0
    mpvCacheEnd = 0
    mpvPaused = true
    mpvEnded = false
    mpvBuffering = false
    mpvError = null
    mpvPendingStop = mpvBridge
      .stopAudio()
      .catch(() => {})
      .finally(() => {
        mpvPendingStop = null
      })
  }

  function handleMpvAudioEvent(ev: MpvAudioStateEvent): void {
    if (disposed || !mpvActive) return
    if (mpvLoading && mpvSeq === 0) {
      if (mpvEarlyEvents.length < 32) {
        mpvEarlyEvents.push(ev)
      }
      return
    }
    if (ev.seq !== mpvSeq) return

    if (Number.isFinite(ev.duration) && ev.duration > 0 && ev.duration !== mpvDuration) {
      mpvDuration = ev.duration
      callbacks.onDurationChange(mpvDuration)
    }
    if (Number.isFinite(ev.cacheEnd) && ev.cacheEnd >= 0) {
      mpvCacheEnd = ev.cacheEnd
    }
    if (Number.isFinite(ev.timePos) && ev.timePos >= 0) {
      mpvCurrentTime = ev.timePos
    }
    mpvBuffering = ev.buffering

    if (ev.event === 'error' && ev.error) {
      mpvPaused = true
      mpvError = { message: ev.error }
      setMediaSessionPlaybackState('paused')
      callbacks.onError(audio)
      return
    }

    if (ev.event === 'ended' || (ev.ended && mpvEndedHandledSeq !== ev.seq)) {
      if (mpvEndedHandledSeq === ev.seq) return
      mpvEndedHandledSeq = ev.seq
      mpvEnded = true
      mpvPaused = true
      callbacks.onEnded()
      return
    }

    if (ev.event === 'buffering' && ev.buffering && !mpvPaused) {
      callbacks.onStalled?.(audio)
    } else if ((ev.event === 'buffering' && !ev.buffering) || ev.event === 'playback-restart') {
      if (!ev.paused) {
        callbacks.onPlaying?.()
      }
    }

    if (ev.event === 'time') {
      callbacks.onTimeUpdate(audio)
      return
    }

    const wasPaused = mpvPaused
    mpvPaused = ev.paused
    if (!ev.paused && wasPaused) {
      setMediaSessionPlaybackState('playing')
      callbacks.onPlay()
    } else if (ev.paused && !wasPaused && !ev.ended) {
      if (callbacks.shouldIgnorePause?.()) return
      setMediaSessionPlaybackState('paused')
      callbacks.onPause()
    }
  }

  async function ensureMpvAudioListener(): Promise<void> {
    if (mpvUnlisten || disposed) return
    if (mpvListenerReady) return mpvListenerReady
    mpvListenerReady = mpvBridge
      .listenAudioState(handleMpvAudioEvent)
      .then((unlisten) => {
        if (disposed) {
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

  function isNativeMpv(): boolean {
    return isMpvAudioAvailable()
  }

  async function loadMpvSource(url: string, startAtSecs = 0, autoPlay = true): Promise<boolean> {
    const caps = await probeMpvCapabilities()
    if (!caps.audioAvailable || disposed) return false

    const gen = ++mpvLoadGen
    clearPendingSeek()
    htmlAudio.pause()
    htmlAudio.removeAttribute('src')
    mpvActive = true
    await ensureMpvAudioListener()
    if (mpvPendingStop) {
      await mpvPendingStop
    }
    if (disposed || gen !== mpvLoadGen) return false

    mpvSrc = url
    mpvSeq = 0
    mpvLoading = true
    mpvEarlyEvents = []
    mpvCurrentTime = Math.max(0, startAtSecs)
    mpvDuration = 0
    mpvCacheEnd = 0
    mpvPaused = !autoPlay
    mpvEnded = false
    mpvBuffering = true
    mpvError = null
    mpvEndedHandledSeq = 0

    let seq: number
    try {
      seq = await mpvBridge.loadAudio({
        url,
        startSecs: Math.max(0, startAtSecs),
        autoPlay,
        speed: mpvSpeed,
        volume: mpvVolume,
        muted: mpvMuted,
      })
    } catch (err) {
      if (gen === mpvLoadGen) {
        mpvLoading = false
        mpvEarlyEvents = []
      }
      throw err
    }
    if (disposed || gen !== mpvLoadGen) {
      void mpvBridge.stopAudio().catch(() => {})
      return false
    }
    mpvSeq = seq
    mpvLoading = false
    const bufferedEvents = mpvEarlyEvents
    mpvEarlyEvents = []
    if (autoPlay) {
      setMediaSessionPlaybackState('playing')
      callbacks.onPlay()
    }
    for (const ev of bufferedEvents) {
      if (disposed || gen !== mpvLoadGen) break
      if (ev.seq === seq) {
        handleMpvAudioEvent(ev)
      }
    }
    return true
  }

  let pendingSeekHandler: (() => void) | null = null
  let pendingSeekCancel: (() => void) | null = null

  function clearPendingSeek(): void {
    if (pendingSeekHandler) {
      htmlAudio.removeEventListener('loadedmetadata', pendingSeekHandler)
      pendingSeekHandler = null
    }
    if (pendingSeekCancel) {
      pendingSeekCancel()
      pendingSeekCancel = null
    }
  }

  function scheduleMetadataSeek(startAtSecs: number, shouldApply: () => boolean): void {
    clearPendingSeek()
    if (mpvActive || startAtSecs <= 0) return
    const handler = (): void => {
      clearPendingSeek()
      if (shouldApply()) {
        htmlAudio.currentTime = startAtSecs
      }
    }
    pendingSeekHandler = handler
    htmlAudio.addEventListener('loadedmetadata', handler, { once: true })
  }

  function waitForMetadataAndSeek(
    startAtSecs: number,
    shouldApply: () => boolean,
    timeoutMs = 3000,
  ): Promise<void> {
    clearPendingSeek()
    if (mpvActive || startAtSecs <= 0) return Promise.resolve()
    if (htmlAudio.readyState >= HTMLMediaElement.HAVE_METADATA) {
      if (shouldApply()) {
        htmlAudio.currentTime = startAtSecs
      }
      return Promise.resolve()
    }
    return new Promise<void>((resolve) => {
      let settled = false
      const finish = (applySeek: boolean): void => {
        if (settled) return
        settled = true
        clearTimeout(timer)
        htmlAudio.removeEventListener('loadedmetadata', onMeta)
        htmlAudio.removeEventListener('error', onErr)
        pendingSeekHandler = null
        pendingSeekCancel = null
        if (applySeek && shouldApply()) {
          try {
            htmlAudio.currentTime = startAtSecs
          } catch {
            // Ignore seek failure before seekable ranges are ready
          }
        }
        resolve()
      }
      const onMeta = (): void => finish(true)
      const onErr = (): void => finish(false)
      const timer = setTimeout(() => {
        // Fallback: if metadata hasn't arrived yet, keep listener scheduled and allow play()
        if (!settled) {
          finish(false)
          if (shouldApply()) {
            scheduleMetadataSeek(startAtSecs, shouldApply)
          }
        }
      }, timeoutMs)
      pendingSeekHandler = onMeta
      pendingSeekCancel = () => finish(false)
      htmlAudio.addEventListener('loadedmetadata', onMeta, { once: true })
      htmlAudio.addEventListener('error', onErr, { once: true })
    })
  }

  function attachAudioElement(host: HTMLElement | null): void {
    if (typeof document !== 'undefined' && document.body) {
      if (htmlAudio.parentElement !== document.body) {
        document.body.appendChild(htmlAudio)
      }
      return
    }
    if (!host) return
    if (htmlAudio.parentElement !== host) {
      host.appendChild(htmlAudio)
    }
  }

  function detachAudioElement(host?: HTMLElement | null): void {
    // Keep `<audio>` mounted on `document.body` across view/PlayerBar unmounts
    // so playback is never interrupted during route transitions.
    if (typeof document !== 'undefined' && htmlAudio.parentElement === document.body) {
      return
    }
    if (!htmlAudio.parentElement) return
    if (host && htmlAudio.parentElement !== host) return
    htmlAudio.parentElement.removeChild(htmlAudio)
  }

  function syncGain(volume: number, muted: boolean): void {
    const clamped = Math.max(0, Math.min(1, volume))
    mpvVolume = clamped
    mpvMuted = muted
    htmlAudio.volume = clamped
    htmlAudio.muted = muted
    if (mpvActive) {
      void mpvBridge.setAudioVolume(clamped).catch(() => {})
      void mpvBridge.setAudioMute(muted).catch(() => {})
    }
  }

  function setMediaSessionPlaybackState(state: MediaSessionPlaybackState): void {
    if (!('mediaSession' in navigator)) return
    try {
      navigator.mediaSession.playbackState = state
    } catch {
      // Ignore MediaSession errors on restricted contexts
    }
  }

  function setMediaSessionPositionState(
    positionSecs: number,
    durationSecs: number,
    playbackRate = 1,
  ): void {
    if (
      !('mediaSession' in navigator) ||
      typeof navigator.mediaSession.setPositionState !== 'function'
    ) {
      return
    }
    if (!Number.isFinite(durationSecs) || durationSecs <= 0) return
    const pos = Math.max(0, Math.min(durationSecs, Number.isFinite(positionSecs) ? positionSecs : 0))
    try {
      navigator.mediaSession.setPositionState({
        duration: durationSecs,
        playbackRate,
        position: pos,
      })
    } catch {
      // Ignore invalid position state errors on older browsers
    }
  }

  function resetSource(reload = false, options?: { keepMediaSession?: boolean }): void {
    clearPendingSeek()
    if (mpvActive) {
      stopMpvInternal()
    }
    htmlAudio.pause()
    htmlAudio.removeAttribute('src')
    if (!options?.keepMediaSession) {
      setMediaSessionPlaybackState('none')
    }
    if (reload && !mpvActive) {
      htmlAudio.load()
    }
  }

  function updateMediaSession(
    track: PlayerTrackDisplay | null,
    actions: MediaSessionActions,
  ): void {
    if (!('mediaSession' in navigator) || typeof MediaMetadata === 'undefined') return
    try {
      if (!track) {
        navigator.mediaSession.metadata = null
        navigator.mediaSession.playbackState = 'none'
        navigator.mediaSession.setActionHandler('play', null)
        navigator.mediaSession.setActionHandler('pause', null)
        navigator.mediaSession.setActionHandler('previoustrack', null)
        navigator.mediaSession.setActionHandler('nexttrack', null)
        navigator.mediaSession.setActionHandler('seekto', null)
        return
      }
      const relCover =
        track.kind === 'local'
          ? track.cover_key && track.cover_id
            ? buildCoverUrl(track.cover_id, 512)
            : null
          : track.cover_url
      const absCover = relCover
        ? relCover.startsWith('data:')
          ? relCover
          : new URL(relCover, window.location.origin).href
        : null
      navigator.mediaSession.metadata = new MediaMetadata({
        title: track.title,
        artist: track.artist_name,
        album: track.album_title || undefined,
        artwork: absCover ? [{ src: absCover, sizes: '512x512' }] : [],
      })
      navigator.mediaSession.setActionHandler('play', actions.onPlay)
      navigator.mediaSession.setActionHandler('pause', actions.onPause)
      navigator.mediaSession.setActionHandler('previoustrack', actions.onPrev)
      navigator.mediaSession.setActionHandler('nexttrack', actions.onNext)
      navigator.mediaSession.setActionHandler(
        'seekto',
        actions.onSeekTo
          ? (details) => {
              if (typeof details.seekTime === 'number' && Number.isFinite(details.seekTime)) {
                actions.onSeekTo?.(details.seekTime)
              }
            }
          : null,
      )
    } catch {
      // Ignore MediaSession errors on restricted/non-HTTPS contexts
    }
  }

  const handleAudioTimeUpdate = (): void => {
    if (mpvActive) return
    callbacks.onTimeUpdate(audio)
  }

  const handleAudioDurationChange = (): void => {
    if (mpvActive) return
    callbacks.onDurationChange(htmlAudio.duration || 0)
  }

  const handleAudioPlay = (): void => {
    if (mpvActive) return
    setMediaSessionPlaybackState('playing')
    callbacks.onPlay()
  }

  const handleAudioPlaying = (): void => {
    if (mpvActive) return
    setMediaSessionPlaybackState('playing')
    callbacks.onPlaying?.()
  }

  const handleAudioPause = (): void => {
    if (mpvActive) return
    if (callbacks.shouldIgnorePause?.()) return
    setMediaSessionPlaybackState('paused')
    callbacks.onPause()
  }

  const handleAudioEnded = (): void => {
    if (mpvActive) return
    callbacks.onEnded()
  }

  const handleAudioStalled = (): void => {
    if (mpvActive) return
    callbacks.onStalled?.(audio)
  }

  const handleAudioWaiting = (): void => {
    if (mpvActive) return
    callbacks.onStalled?.(audio)
  }

  const handleAudioError = (): void => {
    if (mpvActive) return
    setMediaSessionPlaybackState('paused')
    callbacks.onError(audio)
  }

  htmlAudio.addEventListener('timeupdate', handleAudioTimeUpdate)
  htmlAudio.addEventListener('durationchange', handleAudioDurationChange)
  htmlAudio.addEventListener('play', handleAudioPlay)
  htmlAudio.addEventListener('playing', handleAudioPlaying)
  htmlAudio.addEventListener('pause', handleAudioPause)
  htmlAudio.addEventListener('ended', handleAudioEnded)
  htmlAudio.addEventListener('stalled', handleAudioStalled)
  htmlAudio.addEventListener('waiting', handleAudioWaiting)
  htmlAudio.addEventListener('error', handleAudioError)

  function dispose(): void {
    disposed = true
    clearPendingSeek()
    mpvUnlisten?.()
    mpvUnlisten = null
    if (mpvActive) {
      mpvActive = false
      stopMpvInternal()
    }
    htmlAudio.removeEventListener('timeupdate', handleAudioTimeUpdate)
    htmlAudio.removeEventListener('durationchange', handleAudioDurationChange)
    htmlAudio.removeEventListener('play', handleAudioPlay)
    htmlAudio.removeEventListener('playing', handleAudioPlaying)
    htmlAudio.removeEventListener('pause', handleAudioPause)
    htmlAudio.removeEventListener('ended', handleAudioEnded)
    htmlAudio.removeEventListener('stalled', handleAudioStalled)
    htmlAudio.removeEventListener('waiting', handleAudioWaiting)
    htmlAudio.removeEventListener('error', handleAudioError)
    htmlAudio.pause()
    htmlAudio.removeAttribute('src')
    setMediaSessionPlaybackState('none')
    if (htmlAudio.parentElement) {
      htmlAudio.parentElement.removeChild(htmlAudio)
    }
  }

  return {
    audio,
    isNativeMpv,
    loadMpvSource,
    attachAudioElement,
    detachAudioElement,
    syncGain,
    clearPendingSeek,
    scheduleMetadataSeek,
    waitForMetadataAndSeek,
    resetSource,
    updateMediaSession,
    setMediaSessionPlaybackState,
    setMediaSessionPositionState,
    dispose,
  }
}
