import { buildCoverUrl } from '../api'
import type { PlayerTrackDisplay } from './queueHelpers'

export interface MediaSessionActions {
  onPlay: () => void
  onPause: () => void
  onPrev: () => void
  onNext: () => void
  onSeekTo?: (seconds: number) => void
}

export interface PlayerAudioEngineCallbacks {
  onTimeUpdate: (audio: HTMLAudioElement) => void
  onDurationChange: (duration: number) => void
  onPlay: () => void
  onPause: () => void
  onEnded: () => void
  onStalled?: (audio: HTMLAudioElement) => void
  onError: (audio: HTMLAudioElement) => void
}

export function createPlayerAudioEngine(callbacks: PlayerAudioEngineCallbacks) {
  const audio = new Audio()
  audio.preload = 'auto'
  audio.setAttribute('aria-hidden', 'true')
  audio.dataset.musicPlayerAudio = '1'
  // Keep visually offscreen without `display: none` so mobile WebViews do not
  // aggressively suspend the media element when backgrounded.
  audio.style.cssText =
    'position:fixed;width:1px;height:1px;opacity:0;pointer-events:none;left:-9999px;top:-9999px;'
  if (typeof document !== 'undefined' && document.body && !audio.parentElement) {
    document.body.appendChild(audio)
  }

  let pendingSeekHandler: (() => void) | null = null
  let pendingSeekCancel: (() => void) | null = null

  function clearPendingSeek(): void {
    if (pendingSeekHandler) {
      audio.removeEventListener('loadedmetadata', pendingSeekHandler)
      pendingSeekHandler = null
    }
    if (pendingSeekCancel) {
      pendingSeekCancel()
      pendingSeekCancel = null
    }
  }

  function scheduleMetadataSeek(startAtSecs: number, shouldApply: () => boolean): void {
    clearPendingSeek()
    if (startAtSecs <= 0) return
    const handler = (): void => {
      clearPendingSeek()
      if (shouldApply()) {
        audio.currentTime = startAtSecs
      }
    }
    pendingSeekHandler = handler
    audio.addEventListener('loadedmetadata', handler, { once: true })
  }

  function waitForMetadataAndSeek(
    startAtSecs: number,
    shouldApply: () => boolean,
    timeoutMs = 3000,
  ): Promise<void> {
    clearPendingSeek()
    if (startAtSecs <= 0) return Promise.resolve()
    if (audio.readyState >= HTMLMediaElement.HAVE_METADATA) {
      if (shouldApply()) {
        audio.currentTime = startAtSecs
      }
      return Promise.resolve()
    }
    return new Promise<void>((resolve) => {
      let settled = false
      const finish = (applySeek: boolean): void => {
        if (settled) return
        settled = true
        clearTimeout(timer)
        audio.removeEventListener('loadedmetadata', onMeta)
        audio.removeEventListener('error', onErr)
        pendingSeekHandler = null
        pendingSeekCancel = null
        if (applySeek && shouldApply()) {
          try {
            audio.currentTime = startAtSecs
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
      audio.addEventListener('loadedmetadata', onMeta, { once: true })
      audio.addEventListener('error', onErr, { once: true })
    })
  }

  function attachAudioElement(host: HTMLElement | null): void {
    if (typeof document !== 'undefined' && document.body) {
      if (audio.parentElement !== document.body) {
        document.body.appendChild(audio)
      }
      return
    }
    if (!host) return
    if (audio.parentElement !== host) {
      host.appendChild(audio)
    }
  }

  function detachAudioElement(host?: HTMLElement | null): void {
    // Keep `<audio>` mounted on `document.body` across view/PlayerBar unmounts
    // so playback is never interrupted during route transitions.
    if (typeof document !== 'undefined' && audio.parentElement === document.body) {
      return
    }
    if (!audio.parentElement) return
    if (host && audio.parentElement !== host) return
    audio.parentElement.removeChild(audio)
  }

  function syncGain(volume: number, muted: boolean): void {
    audio.volume = Math.max(0, Math.min(1, volume))
    audio.muted = muted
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

  function resetSource(reload = false): void {
    clearPendingSeek()
    audio.pause()
    audio.removeAttribute('src')
    setMediaSessionPlaybackState('none')
    if (reload) {
      audio.load()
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
    callbacks.onTimeUpdate(audio)
  }

  const handleAudioDurationChange = (): void => {
    callbacks.onDurationChange(audio.duration || 0)
  }

  const handleAudioPlay = (): void => {
    setMediaSessionPlaybackState('playing')
    callbacks.onPlay()
  }

  const handleAudioPause = (): void => {
    setMediaSessionPlaybackState('paused')
    callbacks.onPause()
  }

  const handleAudioEnded = (): void => {
    callbacks.onEnded()
  }

  const handleAudioStalled = (): void => {
    callbacks.onStalled?.(audio)
  }

  const handleAudioError = (): void => {
    setMediaSessionPlaybackState('paused')
    callbacks.onError(audio)
  }

  audio.addEventListener('timeupdate', handleAudioTimeUpdate)
  audio.addEventListener('durationchange', handleAudioDurationChange)
  audio.addEventListener('play', handleAudioPlay)
  audio.addEventListener('pause', handleAudioPause)
  audio.addEventListener('ended', handleAudioEnded)
  audio.addEventListener('stalled', handleAudioStalled)
  audio.addEventListener('error', handleAudioError)

  function dispose(): void {
    clearPendingSeek()
    audio.removeEventListener('timeupdate', handleAudioTimeUpdate)
    audio.removeEventListener('durationchange', handleAudioDurationChange)
    audio.removeEventListener('play', handleAudioPlay)
    audio.removeEventListener('pause', handleAudioPause)
    audio.removeEventListener('ended', handleAudioEnded)
    audio.removeEventListener('stalled', handleAudioStalled)
    audio.removeEventListener('error', handleAudioError)
    audio.pause()
    audio.removeAttribute('src')
    setMediaSessionPlaybackState('none')
    if (audio.parentElement) {
      audio.parentElement.removeChild(audio)
    }
  }

  return {
    audio,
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
